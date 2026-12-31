use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use loader::backend::{self, Settings, Target};

use crate::accounts::Accounts;
use crate::api::Stats;
use crate::whitelist::Whitelist;

const STDERR_LINES: usize = 500;
const MAX_HTTP_IN_FLIGHT: usize = 32;

pub fn read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

pub fn write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
pub struct Host {
    pub wake: crate::wake::Wake,
    pub accounts: Accounts,
    pub whitelist: Arc<RwLock<Whitelist>>,
    pub prices_url: String,
}

impl Host {
    fn lookup(&self, line: &str) -> Option<(String, &'static str)> {
        if let Some(hash) = line.strip_prefix(injector::form::PIN_REQUEST_PREFIX) {
            let answer = self.accounts.pin_for(hash.trim());
            return Some((injector::form::pin_reply_line(&answer), "PIN request"));
        }
        let hash = line.strip_prefix(injector::form::LAMP_REQUEST_PREFIX)?;
        let answer = self.accounts.lamp_skill_for(hash.trim()).map(Some);
        Some((injector::form::lamp_reply_line(&answer), "lamp request"))
    }
}

fn older_release_lines(host: &Host, settings: &Settings) -> String {
    if !settings.pinned {
        return String::new();
    }
    let travel = injector::travel::current(loader::backend::travel_folder().as_deref());
    format!(
        "{}\n{}\n",
        host.accounts.settings_line(),
        injector::transports::line(&travel)
    )
}

fn reply(stdin: &Mutex<ChildStdin>, line: &str, what: &str) -> Result<(), String> {
    let mut stdin = lock(stdin);
    writeln!(stdin, "{line}")
        .and_then(|()| stdin.flush())
        .map_err(|e| format!("Couldn't answer the script's {what}: {e}"))
}

fn answer_http(stdin: Arc<Mutex<ChildStdin>>, payload: &str, whitelist: Whitelist) {
    static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
    if IN_FLIGHT.fetch_add(1, Ordering::AcqRel) >= MAX_HTTP_IN_FLIGHT {
        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
        let busy = Err("http_request: too many requests at once".to_owned());
        let _ = reply(&stdin, &injector::http::reply_line(&busy), "HTTP request");
        return;
    }
    let request = injector::http::parse_request(payload);
    thread::spawn(move || {
        let answer = request.and_then(|request| whitelist.perform(&request));
        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
        let _ = reply(&stdin, &injector::http::reply_line(&answer), "HTTP request");
    });
}

#[derive(Default)]
pub struct Launch {
    pub values: serde_json::Value,
    pub resume: Option<injector::form::BreakPlan>,
}

impl Launch {
    pub fn with(values: serde_json::Value) -> Self {
        Self {
            values,
            resume: None,
        }
    }

    fn header(&self) -> String {
        let values = if self.values.is_object() {
            self.values.clone()
        } else {
            serde_json::json!({})
        };
        let mut header = format!("{}\n", injector::form::settings_line(&values));
        if let Some(plan) = &self.resume {
            header.push_str(&injector::form::resume_line(plan));
            header.push('\n');
        }
        header
    }
}

pub enum ScriptEvent {
    Output(String),
    Warning(String),
    Exit(injector::form::Exit),
    Breaks(injector::form::BreakPlan),
    Counters(Vec<injector::form::Counter>),
    Loot(decode::run_loot::Report),
    Notify(injector::form::Notification),
    Finished {
        result: Result<(), String>,
        stopped: bool,
    },
}

#[derive(Clone)]
pub struct Process {
    child: Arc<Mutex<Child>>,
    stopped: Arc<AtomicBool>,
    stats: Arc<Mutex<Stats>>,
}

impl Process {
    fn new(child: Child) -> Self {
        Self {
            child: Arc::new(Mutex::new(child)),
            stopped: Arc::new(AtomicBool::new(false)),
            stats: Arc::new(Mutex::new(Stats::default())),
        }
    }

    fn child(&self) -> MutexGuard<'_, Child> {
        lock(&self.child)
    }

    fn status(&self) -> Option<ExitStatus> {
        self.child().try_wait().ok().flatten()
    }

    fn was_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = self.child().kill();
    }

    pub fn exited(&self) -> bool {
        self.status().is_some()
    }

    pub fn take_stats(&self) -> Stats {
        std::mem::take(&mut *lock(&self.stats))
    }
}

fn client_lock(target: &Target) -> Result<std::path::PathBuf, String> {
    let dir = crate::paths::project_dirs()
        .ok_or("Can't find a data folder on this system.")?
        .data_dir()
        .join("clients");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let name = crate::session::sha256_hex(target.key().as_bytes());
    Ok(dir.join(format!("{}.lock", &name[..16])))
}

pub fn client_held(target: &Target) -> bool {
    let Some(file) = client_lock(target)
        .ok()
        .and_then(|path| std::fs::File::open(path).ok())
    else {
        return false;
    };
    matches!(
        file.try_lock_shared(),
        Err(std::fs::TryLockError::WouldBlock)
    )
}

fn hold_client(target: &Target) -> Result<std::fs::File, String> {
    let path = client_lock(target)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(
            "Another script is running on this client, from the loader or an agent. Stop it first."
                .into(),
        ),
        Err(std::fs::TryLockError::Error(error)) => {
            Err(format!("Couldn't lock {}: {error}", path.display()))
        }
    }
}

pub struct Script {
    process: Process,
    client: Option<std::fs::File>,
    stdin: Arc<Mutex<ChildStdin>>,
    output: Receiver<String>,
    stderr: Arc<Mutex<Vec<String>>>,
    finished: bool,
    paused: bool,
    pausable: Arc<AtomicBool>,
    stop_requested: Option<Instant>,
    stop_ignored_reported: bool,
}

impl Script {
    pub fn start(
        host: &Host,
        source: &str,
        path: Option<&Path>,
        sdk: Option<&Path>,
        target: &Target,
        settings: &Settings,
        launch: &Launch,
    ) -> Result<Self, String> {
        Self::start_with(host, source, &[], path, sdk, target, settings, launch)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_with(
        host: &Host,
        source: &str,
        modules: &[(String, String)],
        path: Option<&Path>,
        sdk: Option<&Path>,
        target: &Target,
        settings: &Settings,
        launch: &Launch,
    ) -> Result<Self, String> {
        let client = hold_client(target)?;
        let command = backend::script_command(target, settings, path, sdk)?;
        Self::spawn(
            command,
            Some(client),
            host,
            source,
            modules,
            settings,
            launch,
        )
    }

    fn spawn(
        mut command: Command,
        client: Option<std::fs::File>,
        host: &Host,
        source: &str,
        modules: &[(String, String)],
        settings: &Settings,
        launch: &Launch,
    ) -> Result<Self, String> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!(
                    "Couldn't run {}: {e}",
                    command.get_program().to_string_lossy()
                )
            })?;

        let mut stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let mut stderr_pipe = child.stderr.take().expect("piped");
        let pins = format!(
            "{}\n{}\n{}\n{}\n{}\n",
            injector::form::PINS_PREFIX,
            injector::http::CAPABILITY_PREFIX,
            injector::prices::line(&host.prices_url),
            injector::antiban::line(&settings.antiban),
            injector::form::debug_line(settings.script_debugging)
        ) + &older_release_lines(host, settings)
            + &launch.header();
        let header = format!("{}{}\n", injector::form::SCRIPT_PREFIX, source.len());
        let files = if modules.is_empty() {
            String::new()
        } else {
            let json = serde_json::to_string(
                &modules
                    .iter()
                    .map(|(name, source)| (name.as_str(), source.as_str()))
                    .collect::<std::collections::HashMap<&str, &str>>(),
            )
            .expect("strings serialize");
            format!("{}{}\n{json}", injector::form::MODULES_PREFIX, json.len())
        };
        if let Err(error) = stdin
            .write_all(pins.as_bytes())
            .and_then(|()| stdin.write_all(files.as_bytes()))
            .and_then(|()| stdin.write_all(header.as_bytes()))
            .and_then(|()| stdin.write_all(source.as_bytes()))
            .and_then(|()| stdin.flush())
        {
            drop(stdin);
            let _ = child.wait();
            let mut said = String::new();
            let _ = std::io::Read::read_to_string(&mut stderr_pipe, &mut said);
            let said = said.trim();
            return Err(if said.is_empty() {
                format!("Couldn't send the script: {error}")
            } else {
                format!("The injector stopped before it got the script: {said}")
            });
        }

        let process = Process::new(child);
        let stdin = Arc::new(Mutex::new(stdin));
        let (tx, output) = channel();
        let wake = host.wake.clone();
        let stats = process.stats.clone();
        let pausable = Arc::new(AtomicBool::new(false));
        let announced = pausable.clone();
        let (host, requests) = (host.clone(), stdin.clone());
        thread::spawn(move || {
            let mut stdout = BufReader::new(stdout);
            let mut entry = Vec::new();
            while stdout
                .read_until(injector::form::ENTRY_END as u8, &mut entry)
                .is_ok_and(|read| read > 0)
            {
                if entry.last() == Some(&(injector::form::ENTRY_END as u8)) {
                    entry.pop();
                }
                let line = String::from_utf8_lossy(&entry).into_owned();
                entry.clear();
                if let Some((experience, gold, custom)) = line
                    .strip_prefix(injector::form::STATS_PREFIX)
                    .and_then(injector::form::parse_stats)
                {
                    lock(&stats).add(experience, gold, &custom);
                    continue;
                }
                if line == injector::form::PAUSABLE_PREFIX {
                    announced.store(true, Ordering::SeqCst);
                    continue;
                }
                if let Some(payload) = line.strip_prefix(injector::http::REQUEST_PREFIX) {
                    answer_http(requests.clone(), payload, read(&host.whitelist).clone());
                    continue;
                }
                if let Some((answer, what)) = host.lookup(&line) {
                    if let Err(error) = reply(&requests, &answer, what) {
                        let _ = tx.send(format!("{}{error}", injector::form::WARN_PREFIX));
                        wake.wake();
                    }
                    continue;
                }
                if tx.send(line).is_err() {
                    break;
                }
                wake.wake();
            }
            wake.wake();
        });

        let stderr = Arc::new(Mutex::new(Vec::new()));
        let stderr_writer = stderr.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr_pipe).lines().map_while(Result::ok) {
                let mut lines = lock(&stderr_writer);
                if lines.len() >= 2 * STDERR_LINES {
                    lines.drain(..STDERR_LINES);
                }
                lines.push(line);
            }
        });

        Ok(Self {
            process,
            client,
            stdin,
            output,
            stderr,
            finished: false,
            paused: false,
            pausable,
            stop_requested: None,
            stop_ignored_reported: false,
        })
    }

    pub fn process(&self) -> Process {
        self.process.clone()
    }

    fn reply(&self, line: &str, what: &str) -> Result<(), String> {
        reply(&self.stdin, line, what)
    }

    pub fn finish(&self) -> Result<(), String> {
        self.reply(injector::form::FINISH_PREFIX, "finish request")
    }

    pub fn push_update(&self, values: &serde_json::Value) -> Result<(), String> {
        self.reply(&injector::form::update_line(values), "settings update")
    }

    pub fn push_antiban(&self, config: &injector::antiban::Config) -> Result<(), String> {
        self.reply(&injector::antiban::line(config), "breaks update")
    }

    pub fn skip_next(&self, kind: &str, index: u32) -> Result<(), String> {
        self.reply(&injector::antiban::skip_line(kind, index), "skip")
    }

    #[cfg(test)]
    pub fn stand_in(paused: bool, stopping: bool, finished: bool) -> Self {
        let mut child = std::process::Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("cat runs");
        let stdin = child.stdin.take().expect("piped");
        Self {
            process: Process::new(child),
            client: None,
            stdin: Arc::new(Mutex::new(stdin)),
            output: channel().1,
            stderr: Arc::default(),
            finished,
            paused,
            pausable: Arc::new(AtomicBool::new(true)),
            stop_requested: stopping.then(Instant::now),
            stop_ignored_reported: false,
        }
    }

    pub fn is_running(&self) -> bool {
        !self.finished
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<(), String> {
        if self.finished || self.paused == paused {
            return Ok(());
        }
        if !self.pausable.load(Ordering::SeqCst) {
            return Err("This script's release can't be paused. Stop it instead.".into());
        }
        self.reply(&injector::form::pause_line(paused), "pause")?;
        self.paused = paused;
        Ok(())
    }

    pub fn stop(&mut self) {
        if self.finished {
            return;
        }
        self.stop_requested.get_or_insert_with(Instant::now);
        self.process.stop();
    }

    pub fn stop_requested(&self) -> bool {
        self.stop_requested.is_some()
    }

    pub fn stop_ignored(&mut self, after: Duration) -> bool {
        let ignored = !self.finished
            && !self.stop_ignored_reported
            && self.stop_requested.is_some_and(|at| at.elapsed() > after);
        self.stop_ignored_reported |= ignored;
        ignored
    }

    pub fn poll(&mut self) -> Vec<ScriptEvent> {
        let mut events: Vec<ScriptEvent> = self
            .output
            .try_iter()
            .map(|line| {
                if let Some(payload) = line.strip_prefix(injector::form::STATS_PREFIX) {
                    return ScriptEvent::Output(format!("Bad stats from the script: {payload}"));
                }
                if let Some(text) = line.strip_prefix(injector::form::WARN_PREFIX) {
                    return ScriptEvent::Warning(text.to_owned());
                }
                if let Some(payload) = line.strip_prefix(injector::form::BREAKS_PREFIX) {
                    return match injector::form::parse_breaks(payload) {
                        Some(plan) => ScriptEvent::Breaks(plan),
                        None => {
                            ScriptEvent::Output(format!("Bad breaks from the script: {payload}"))
                        }
                    };
                }
                if let Some(payload) = line.strip_prefix(injector::form::COUNTERS_PREFIX) {
                    return match injector::form::parse_counters(payload) {
                        Some(counters) => ScriptEvent::Counters(counters),
                        None => {
                            ScriptEvent::Output(format!("Bad counters from the script: {payload}"))
                        }
                    };
                }
                if let Some(payload) = line.strip_prefix(injector::ledger::PREFIX) {
                    return match injector::ledger::parse(payload) {
                        Some(report) => ScriptEvent::Loot(report),
                        None => ScriptEvent::Output(format!("Bad loot from the script: {payload}")),
                    };
                }
                if let Some(payload) = line.strip_prefix(injector::form::NOTIFY_PREFIX) {
                    return match injector::form::parse_notification(payload) {
                        Some(notification) => ScriptEvent::Notify(notification),
                        None => ScriptEvent::Output(format!(
                            "Bad notification from the script: {payload}"
                        )),
                    };
                }
                match line.strip_prefix(injector::form::EXIT_PREFIX) {
                    Some(payload) => match injector::form::parse_exit(payload) {
                        Some(exit) => ScriptEvent::Exit(exit),
                        None => ScriptEvent::Output(format!("Bad exit from the script: {payload}")),
                    },
                    None => ScriptEvent::Output(line),
                }
            })
            .collect();
        if !self.finished
            && let Some(status) = self.process.status()
        {
            self.finished = true;
            self.client = None;
            let result = if status.success() {
                Ok(())
            } else {
                Err(failure(&lock(&self.stderr), status))
            };
            events.push(ScriptEvent::Finished {
                result,
                stopped: self.process.was_stopped(),
            });
        }
        events
    }
}

fn failure(stderr: &[String], status: ExitStatus) -> String {
    if let Some(error) = stderr
        .iter()
        .rposition(|line| line.starts_with(injector::form::FAILED_PREFIX))
        .and_then(|at| {
            stderr[at..]
                .join("\n")
                .strip_prefix(injector::form::FAILED_PREFIX)
                .map(str::to_owned)
        })
    {
        return error;
    }
    let lines = &stderr[stderr.len().saturating_sub(STDERR_LINES)..];
    if let Some(line) = lines.iter().find(|line| is_out_of_memory(line)) {
        return format!("the computer ran out of memory ({line}).");
    }
    if lines.is_empty() {
        format!("Script failed ({status}).")
    } else {
        lines.join("\n")
    }
}

fn is_out_of_memory(line: &str) -> bool {
    line.strip_prefix("memory allocation of ")
        .and_then(|rest| rest.strip_suffix(" bytes failed"))
        .is_some_and(|bytes| bytes.parse::<u64>().is_ok())
}

#[cfg(test)]
impl Script {
    pub fn idle(paused: bool) -> Self {
        let mut child = std::process::Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("`cat` runs");
        let stdin = child.stdin.take().expect("piped");
        Self {
            process: Process::new(child),
            client: None,
            stdin: Arc::new(Mutex::new(stdin)),
            output: channel().1,
            stderr: Arc::new(Mutex::new(Vec::new())),
            finished: false,
            paused,
            pausable: Arc::new(AtomicBool::new(true)),
            stop_requested: None,
            stop_ignored_reported: false,
        }
    }

    pub fn finish_now(&mut self) {
        self.finished = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offline_run(host: &Host, source: &str, launch: &Launch) -> Script {
        static BUILT: std::sync::Once = std::sync::Once::new();
        BUILT.call_once(|| {
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
            let status = Command::new(cargo)
                .args(["build", "-p", "injector", "--bin", "injector"])
                .current_dir(env!("CARGO_MANIFEST_DIR"))
                .status();
            assert!(
                status.is_ok_and(|s| s.success()),
                "couldn't build injector for tests"
            );
        });
        let test_exe = std::env::current_exe().unwrap();
        let profile_dir = test_exe
            .ancestors()
            .skip_while(|dir| !dir.ends_with("build"))
            .nth(1)
            .expect("tests run from <profile>/build/loader/<hash>/out");
        let mut command =
            Command::new(profile_dir.join(format!("injector{}", std::env::consts::EXE_SUFFIX)));
        command.arg("run");
        Script::spawn(
            command,
            None,
            host,
            source,
            &[],
            &Settings::default(),
            launch,
        )
        .unwrap()
    }

    type Run = (Vec<String>, Option<(Result<(), String>, bool)>);

    fn wait(script: &mut Script, timeout: Duration) -> Run {
        let (mut lines, start) = (Vec::new(), Instant::now());
        while start.elapsed() < timeout {
            for event in script.poll() {
                match event {
                    ScriptEvent::Output(line) => lines.push(line),
                    ScriptEvent::Warning(line) => lines.push(format!("warning {line}")),
                    ScriptEvent::Exit(exit) => lines.push(format!("exit {:?}", exit.status)),
                    ScriptEvent::Breaks(plan) => {
                        lines.push(format!("breaks {}", plan.breaks.len()))
                    }
                    ScriptEvent::Counters(counters) => {
                        lines.push(format!("counters {}", counters.len()))
                    }
                    ScriptEvent::Loot(report) => lines.push(format!("loot {}", report.items.len())),
                    ScriptEvent::Notify(notification) => {
                        lines.push(format!("notify {notification:?}"))
                    }
                    ScriptEvent::Finished { result, stopped } => {
                        return (lines, Some((result, stopped)));
                    }
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        (lines, None)
    }

    fn host(whitelist: Vec<String>, accounts: Accounts) -> Host {
        Host {
            wake: crate::wake::Wake::default(),
            accounts,
            whitelist: Arc::new(RwLock::new(Whitelist::new(
                whitelist,
                &crate::api::Config::default(),
            ))),
            prices_url: String::new(),
        }
    }

    fn no_accounts() -> Accounts {
        crate::accounts::tests::accounts("none", Vec::new())
    }

    fn start_on(host: &Host, source: &str) -> Script {
        offline_run(host, source, &Launch::default())
    }

    fn start(source: &str) -> Script {
        start_on(&host(Vec::new(), no_accounts()), source)
    }

    #[test]
    fn saved_pins_and_lamp_skills_answer_the_scripts_lookups() {
        let entry = injector::accounts::Entry {
            lamp_skill: "Slayer".into(),
            ..Default::default()
        };
        let hash = injector::bank_pin::hash_name("main");
        let nobody = injector::bank_pin::hash_name("nobody");
        let saved = vec![(hash.clone(), "1234", entry)];
        let host = host(
            Vec::new(),
            crate::accounts::tests::accounts("lookups", saved),
        );
        let lookup = |line: String| host.lookup(&line).unwrap();
        let pin = lookup(injector::form::pin_request_line(&hash));
        assert_eq!(
            injector::form::parse_pin_reply(&pin.0),
            Ok(Some("1234".into()))
        );
        assert_eq!(
            injector::form::parse_pin_reply(&lookup(injector::form::pin_request_line(&nobody)).0),
            Ok(None)
        );
        let lamp = lookup(format!("{}{hash}", injector::form::LAMP_REQUEST_PREFIX));
        assert_eq!(lamp.0, r#"{"skill":"Slayer"}"#);
        assert_eq!(host.lookup("just a printed line"), None);
    }

    #[test]
    fn a_print_with_newlines_is_one_entry() {
        let mut script = start("print('a\\nb') print('c')");
        let (lines, _) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(lines, ["a\nb", "c"]);
    }

    #[test]
    fn prints_and_finishes() {
        let mut script = start("print('a', 1, nil, true) print(2 + 3)");
        let (lines, end) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(lines, ["a\t1\tnil\ttrue", "5"]);
        assert_eq!(end, Some((Ok(()), false)));
        assert!(!script.is_running());
    }

    #[test]
    fn report_notification_arrives_as_a_notification_not_output() {
        let mut script =
            start("report_notification({ kind = 'message', text = 'Got a pet' })\nprint('after')");
        let (lines, _) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(
            lines,
            [
                "notify Message { text: \"Got a pet\" }".to_owned(),
                "after".to_owned()
            ]
        );
    }

    #[test]
    fn report_warning_arrives_as_a_warning_not_output() {
        let mut script = start("report_warning('Escape is off')\nprint('after')");
        let (lines, _) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(lines, ["warning Escape is off", "after"]);
    }

    #[test]
    fn settings_resume_and_finish_reach_the_script_and_exits_come_back() {
        let launch = Launch {
            values: serde_json::json!({ "spot": "Cage", "hours": 3 }),
            resume: Some(injector::form::BreakPlan {
                breaks: vec![injector::form::PlannedBreak {
                    remaining: 900.0,
                    length: 60_000.0,
                    at: None,
                    index: 0,
                }],
                ..Default::default()
            }),
        };
        let mut script = offline_run(
            &host(Vec::new(), no_accounts()),
            "local s = settings() print(s.spot, s.hours)\n\
             print(antiban_resume().breaks[1].remaining)\n\
             while not finish_requested() do sleep(10) end\n\
             report_exit('blocked', 'out of bait')",
            &launch,
        );
        let start = Instant::now();
        let mut lines = Vec::new();
        while lines.len() < 2 && start.elapsed() < Duration::from_secs(5) {
            lines.extend(script.poll().into_iter().filter_map(|e| match e {
                ScriptEvent::Output(line) => Some(line),
                _ => None,
            }));
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(lines, ["Cage\t3", "900"]);
        script.finish().unwrap();
        let (rest, end) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(rest, ["exit Blocked"]);
        assert_eq!(end, Some((Ok(()), false)));
    }

    #[test]
    fn without_settings_a_script_gets_an_empty_table() {
        let mut script = start("local n = 0 for _ in settings() do n += 1 end print(n)");
        let (lines, end) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(lines, ["0"]);
        assert_eq!(end, Some((Ok(()), false)));
    }

    #[test]
    fn report_stats_adds_up_on_the_process_and_is_not_output() {
        let mut script = start("report_stats(10, 5, { 1 }) report_stats(20, -5) print('done')");
        let (lines, end) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(lines, ["done"]);
        assert_eq!(end, Some((Ok(()), false)));
        let stats = script.process().take_stats();
        assert_eq!(
            (stats.experience, stats.gold, stats.custom),
            (30, 0, vec![1])
        );
        assert!(script.process().take_stats().is_empty());
    }

    fn session_server(alive: bool) -> crate::fake_api::FakeServer {
        crate::fake_api::FakeServer::start(move |_, request| {
            if request.path.ends_with("/end") {
                crate::fake_api::Reply::json(200, serde_json::json!({ "charged": 6_000 }))
            } else {
                crate::fake_api::Reply::json(
                    200,
                    serde_json::json!({ "alive": alive, "reason": "timeout", "microcredits": 1_000 }),
                )
            }
        })
    }

    fn keep_on_a_thread(
        fake: &crate::fake_api::FakeServer,
        script: &Script,
    ) -> (
        thread::JoinHandle<()>,
        std::sync::mpsc::Receiver<crate::session::Kept>,
    ) {
        let api = crate::api::Api::signed_in(
            crate::api::Config {
                api_url: fake.url.clone(),
                supabase_url: fake.url.clone(),
                anon_key: "anon".into(),
                site_url: String::new(),
                prices_url: String::new(),
            },
            "token",
        );
        let process = script.process();
        let (tx, kept) = channel();
        let keeper = thread::spawn(move || {
            crate::session::keep(
                &api,
                "s1",
                &process,
                Duration::from_millis(50),
                move |event| {
                    let _ = tx.send(event);
                },
            );
        });
        (keeper, kept)
    }

    fn join_within(keeper: thread::JoinHandle<()>, limit: Duration) {
        let start = Instant::now();
        while !keeper.is_finished() {
            assert!(start.elapsed() < limit, "the keeper is still running");
            thread::sleep(Duration::from_millis(10));
        }
        keeper.join().unwrap();
    }

    #[test]
    fn a_session_gets_heartbeats_and_stats_without_a_poll() {
        let fake = session_server(true);
        let script = start("report_stats(10, 5)\nwhile true do sleep(1000) end");
        let (keeper, _kept) = keep_on_a_thread(&fake, &script);
        let start = Instant::now();
        let reported = |r: &crate::fake_api::Request| r.json()["stats"]["experience"] == 10;
        while !fake.requests().iter().any(reported) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{:?}",
                fake.requests()
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 0);
        script.process().stop();
        join_within(keeper, Duration::from_secs(5));
        assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
    }

    #[test]
    fn a_script_that_finishes_ends_its_session_without_a_poll() {
        let fake = session_server(true);
        let script = start("print('done')");
        let (keeper, kept) = keep_on_a_thread(&fake, &script);
        join_within(keeper, Duration::from_secs(10));
        assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
        assert!(matches!(
            kept.try_iter().last(),
            Some(crate::session::Kept::Ended(Ok(_)))
        ));
    }

    #[test]
    fn a_session_the_server_ended_kills_the_script_without_a_poll() {
        let fake = session_server(false);
        let mut script = start("while true do sleep(1000) end");
        let (keeper, kept) = keep_on_a_thread(&fake, &script);
        join_within(keeper, Duration::from_secs(10));
        assert!(kept.try_iter().any(|event| matches!(
            event,
            crate::session::Kept::Stop { reason, sign_out: false } if reason.contains("timed out")
        )));
        let (_, end) = wait(&mut script, Duration::from_secs(2));
        assert_eq!(end.map(|(_, stopped)| stopped), Some(true));
    }

    #[test]
    fn errors_name_the_script_and_line() {
        let mut script = start("print('ok')\nerror('boom')");
        let (_, end) = wait(&mut script, Duration::from_secs(5));
        let (result, stopped) = end.unwrap();
        let error = result.unwrap_err();
        assert!(error.contains("script.luau:2: boom"), "{error}");
        assert!(!error.contains(injector::form::FAILED_PREFIX), "{error}");
        assert!(!stopped);
    }

    #[test]
    fn running_out_of_memory_is_named_over_the_last_lines() {
        let status = Command::new("false").status().expect("`false` runs");
        let lines = |text: &[&str]| text.iter().map(|&l| l.to_owned()).collect::<Vec<_>>();
        assert_eq!(
            failure(
                &lines(&[
                    "59675 landmasses found in 0.3 s",
                    "memory allocation of 6422528 bytes failed",
                    "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
                ]),
                status
            ),
            "the computer ran out of memory (memory allocation of 6422528 bytes failed)."
        );
        assert_eq!(
            failure(
                &lines(&["script.luau:2: memory allocation of a table failed"]),
                status
            ),
            "script.luau:2: memory allocation of a table failed"
        );
    }

    #[test]
    fn a_script_error_is_shown_without_the_lines_before_it() {
        let status = Command::new("false").status().expect("`false` runs");
        let stderr = [
            "59675 landmasses found in 0.2 s".to_owned(),
            format!(
                "{}runtime error: pitfall.luau:245: attempt to index nil",
                injector::form::FAILED_PREFIX
            ),
            "stack traceback:".to_owned(),
        ];
        assert_eq!(
            failure(&stderr, status),
            "runtime error: pitfall.luau:245: attempt to index nil\nstack traceback:"
        );
    }

    #[test]
    fn stop_kills_a_sleeping_script() {
        let mut script = start("while true do sleep(1000) end");
        thread::sleep(Duration::from_millis(100));
        script.stop();
        let (_, end) = wait(&mut script, Duration::from_secs(2));
        assert_eq!(end.map(|(_, stopped)| stopped), Some(true));
    }

    #[test]
    fn stop_kills_a_jit_compiled_busy_loop() {
        let mut script = start("local x = 0 while true do x = x + 1 end");
        thread::sleep(Duration::from_millis(300));
        script.stop();
        let (_, end) = wait(&mut script, Duration::from_secs(3));
        assert_eq!(
            end.map(|(_, stopped)| stopped),
            Some(true),
            "JIT-compiled busy loop didn't stop"
        );
    }

    fn printed_times(script: &mut Script) -> Vec<f64> {
        script
            .poll()
            .into_iter()
            .filter_map(|event| match event {
                ScriptEvent::Output(line) => line.parse().ok(),
                _ => None,
            })
            .collect()
    }

    fn next_time(script: &mut Script) -> f64 {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Some(time) = printed_times(script).last() {
                return *time;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("the script printed nothing");
    }

    #[test]
    fn pause_holds_a_jit_compiled_busy_loop_and_freezes_its_clock() {
        let mut script = start(
            "local x = 0 while true do x += 1 if x % 1000000 == 0 then print(time()) end end",
        );
        let first = next_time(&mut script);
        script.set_paused(true).unwrap();
        thread::sleep(Duration::from_millis(100));
        let last = printed_times(&mut script).last().copied().unwrap_or(first);
        thread::sleep(Duration::from_millis(600));
        assert!(printed_times(&mut script).is_empty(), "ran while paused");
        script.set_paused(false).unwrap();
        let next = next_time(&mut script);
        assert!(
            next - last < 300.0,
            "clock ran while paused: {last} -> {next}"
        );
        script.stop();
        let (_, end) = wait(&mut script, Duration::from_secs(3));
        assert_eq!(end.map(|(_, stopped)| stopped), Some(true));
    }

    fn serve() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let mut stream = stream;
                let mut buf = [0u8; 2048];
                let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                let reply = if head.starts_with("GET /hop") {
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://localhost:{port}/hi\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                } else {
                    format!(
                        "HTTP/1.1 404 Not Found\r\nX-Seen: {}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
                        head.contains("x-token: abc") || head.contains("X-Token: abc")
                    )
                };
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        port
    }

    #[test]
    fn http_requests_only_reach_whitelisted_hosts() {
        let port = serve();
        let host = host(vec!["127.0.0.1".into()], no_accounts());
        let mut script = start_on(
            &host,
            &format!(
                "local r, e = http_request({{ url = 'http://127.0.0.1:{port}/hi', headers = {{ ['X-Token'] = 'abc' }} }})\n\
             print(r.ok, r.status, r.body, r.headers['x-seen'])\n\
             print(http_request({{ url = 'http://localhost:{port}/hi' }}))\n\
             print(http_request({{ url = 'http://127.0.0.1:{port}/hop' }}))\n\
             print(http_request({{ url = 'ftp://127.0.0.1/' }}))\n\
             print(http_request({{ url = 'http://127.0.0.1:{port}/', headers = {{ Host = 'evil.com' }} }}))"
            ),
        );
        let start = Instant::now();
        while !script.process().exited() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the script is waiting for an answer"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let (lines, end) = wait(&mut script, Duration::from_secs(5));
        assert_eq!(end, Some((Ok(()), false)), "{lines:?}");
        assert_eq!(lines[0], "false\t404\thello\ttrue");
        assert!(
            lines[1].starts_with("nil\tlocalhost isn't on the HTTP whitelist"),
            "{}",
            lines[1]
        );
        assert!(
            lines[2].starts_with("nil\tlocalhost isn't on the HTTP whitelist"),
            "a redirect off the list is refused: {}",
            lines[2]
        );
        assert!(
            lines[3].starts_with("nil\t") && lines[3].contains("http or https"),
            "{}",
            lines[3]
        );
        assert!(lines[4].contains("header can't be set"), "{}", lines[4]);
    }

    fn live_client() -> Option<(Target, Settings)> {
        let mut settings = Settings::default();
        if settings.helper.is_empty() {
            let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/x86_64-pc-windows-gnu/release/injector.exe");
            if helper.is_file() {
                settings.helper = helper.display().to_string();
            }
        }
        let scan = backend::scan(&settings);
        let Some(target) = scan.targets.into_iter().find(|t| t.client.loaded.is_some()) else {
            eprintln!(
                "skipped, no client with agent loaded was found: {:?}",
                scan.errors
            );
            return None;
        };
        Some((target, settings))
    }

    fn run_live(client: &(Target, Settings), source: &str) -> Run {
        let mut script = Script::start(
            &host(Vec::new(), no_accounts()),
            source,
            None,
            None,
            &client.0,
            &client.1,
            &Launch::default(),
        )
        .unwrap();
        let (lines, end) = wait(&mut script, Duration::from_secs(30));
        for line in &lines {
            println!("{line}");
        }
        (lines, end)
    }

    #[test]
    #[ignore = "runs a script on a running client that has the agent loaded"]
    fn game_state_and_connection_read_a_real_client() {
        let Some(client) = live_client() else { return };
        let (lines, end) = run_live(
            &client,
            "local state, err = game_state()\n\
             assert(state ~= nil, err)\n\
             print('game_state', state.game_state)\n\
             local conn, err2 = connection()\n\
             assert(conn ~= nil, err2)\n\
             print('width', conn.width, 'height', conn.height)\n\
             assert(conn.width > 0 and conn.height > 0)",
        );
        assert_eq!(end, Some((Ok(()), false)), "{lines:?}");
    }
}
