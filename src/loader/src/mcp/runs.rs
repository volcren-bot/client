use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use loader::backend::{Settings, Target};

use decode::run_loot::Report;

use crate::agent_runs::{Command, Commands, Entry, Record};
use crate::api::{AgentSession, Api, models::credits_label};
use crate::script::{Host, Launch, Process, Script, ScriptEvent, lock};
use crate::session::{self, Kept, Prepared};

const KEEP_LINES: usize = 5000;
const KEEP_RUNS: usize = 50;
const POLL: Duration = Duration::from_millis(50);
const STOP_GRACE: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq)]
pub enum Status {
    Running,
    Finished,
    Failed(String),
    Stopped,
}

impl Status {
    fn label(&self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Failed(_) => "failed",
            Self::Stopped => "stopped",
        }
    }
}

struct Log {
    first: usize,
    lines: VecDeque<String>,
    status: Status,
}

pub struct Run {
    pub id: u64,
    pub pid: u32,
    pub pinned: bool,
    process: Process,
    log: Mutex<Log>,
    record: Mutex<Record>,
    changed: Condvar,
}

pub struct Page {
    run: u64,
    pid: u32,
    since: usize,
    start: usize,
    next: usize,
    lines: Vec<(usize, String)>,
    numbered: bool,
    status: Status,
    record: Option<String>,
}

impl Page {
    pub fn text(&self) -> String {
        let mut text = format!(
            "run {} on client {}: {}\n",
            self.run,
            self.pid,
            self.status.label()
        );
        if let Status::Failed(error) = &self.status {
            text.push_str(&format!("error: {error}\n"));
        }
        text.push_str(&format!("next line: {}", self.next));
        if self.start > self.since {
            text.push_str(&format!(
                " ({} earlier lines were dropped)",
                self.start - self.since
            ));
        }
        text.push('\n');
        if let Some(record) = &self.record {
            text.push_str(&format!("full log: {record}\n"));
        }
        if !self.lines.is_empty() {
            text.push_str("---\n");
            let lines: Vec<String> = self
                .lines
                .iter()
                .map(|(at, line)| {
                    if self.numbered {
                        format!("{at}: {line}")
                    } else {
                        line.clone()
                    }
                })
                .collect();
            text.push_str(&lines.join("\n"));
        }
        text
    }
}

pub struct Filter(String);

impl Filter {
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        (!text.is_empty()).then_some(Self(text))
    }

    fn keeps(&self, line: &str) -> bool {
        line.to_lowercase().contains(&self.0)
    }
}

pub struct Read<'a> {
    pub since: usize,
    pub wait: Duration,
    pub until_finished: bool,
    pub most: usize,
    pub filter: Option<&'a Filter>,
}

impl Run {
    fn push(&self, line: String) {
        let mut log = lock(&self.log);
        if log.lines.len() == KEEP_LINES {
            log.lines.pop_front();
            log.first += 1;
        }
        lock(&self.record).write(&Entry::Line { text: line.clone() });
        log.lines.push_back(line);
        self.changed.notify_all();
    }

    fn record_loot(&self, report: Report) {
        lock(&self.record).write(&Entry::Loot { report });
    }

    fn record_counters(&self, counters: Vec<injector::form::Counter>) {
        lock(&self.record).write(&Entry::Counters { counters });
    }

    fn record_notify(&self, notification: injector::form::Notification) {
        lock(&self.record).write(&Entry::Notify { notification });
    }

    fn commands(&self) -> Commands {
        Commands::of(lock(&self.record).path.as_deref())
    }

    fn obey(&self, script: &mut Script, command: Command) {
        match command {
            Command::Stop => {
                self.push("The loader window stopped the run.".into());
                script.stop();
            }
            Command::Pause { paused } => match script.set_paused(paused) {
                Ok(()) => {
                    lock(&self.record).write(&Entry::Paused { paused });
                    self.push(
                        if paused {
                            "The loader window paused the run."
                        } else {
                            "The loader window resumed the run."
                        }
                        .into(),
                    );
                }
                Err(error) => self.push(format!("warning: {error}")),
            },
            Command::Update { values } => match script.push_update(&values) {
                Ok(()) => self.push("The loader window updated the settings.".into()),
                Err(error) => self.push(format!("warning: {error}")),
            },
        }
    }

    fn finish(&self, status: Status) {
        lock(&self.record).write(&Entry::End {
            error: match &status {
                Status::Failed(error) => Some(error.clone()),
                _ => None,
            },
            stopped: status == Status::Stopped,
        });
        lock(&self.log).status = status;
        self.changed.notify_all();
    }

    pub fn next_line(&self) -> usize {
        let log = lock(&self.log);
        log.first + log.lines.len()
    }

    pub fn is_running(&self) -> bool {
        lock(&self.log).status == Status::Running
    }

    pub fn stop(&self) {
        self.process.stop();
    }

    pub fn read(&self, read: &Read<'_>) -> Page {
        let deadline = Instant::now() + read.wait;
        let mut log = lock(&self.log);
        loop {
            let fresh = log.fresh(read.since, read.filter);
            if log.status != Status::Running || (fresh && !read.until_finished) {
                break;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            log = self
                .changed
                .wait_timeout(log, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let (start, next, lines) = log.pick(read.since, read.most, read.filter);
        Page {
            run: self.id,
            pid: self.pid,
            since: read.since,
            start,
            next,
            lines,
            numbered: read.filter.is_some(),
            status: log.status.clone(),
            record: lock(&self.record)
                .path
                .as_ref()
                .map(|path| path.display().to_string()),
        }
    }
}

impl Log {
    fn from(&self, since: usize) -> impl Iterator<Item = (usize, &String)> {
        let start = since.max(self.first);
        self.lines
            .iter()
            .enumerate()
            .skip(start - self.first)
            .map(|(at, line)| (self.first + at, line))
    }

    fn fresh(&self, since: usize, filter: Option<&Filter>) -> bool {
        self.from(since)
            .any(|(_, line)| filter.is_none_or(|filter| filter.keeps(line)))
    }

    fn pick(
        &self,
        since: usize,
        most: usize,
        filter: Option<&Filter>,
    ) -> (usize, usize, Vec<(usize, String)>) {
        let mut lines = Vec::new();
        let mut next = self.first + self.lines.len();
        for (at, line) in self.from(since) {
            if filter.is_some_and(|filter| !filter.keeps(line)) {
                continue;
            }
            if lines.len() == most {
                next = at;
                break;
            }
            lines.push((at, line.clone()));
        }
        (since.max(self.first), next, lines)
    }
}

#[derive(Default)]
pub struct Runs {
    list: Mutex<Vec<Arc<Run>>>,
    next: AtomicU64,
}

pub struct Start<'a> {
    pub title: &'a str,
    pub api: &'a Api,
    pub host: &'a Host,
    pub source: &'a str,
    pub path: &'a Path,
    pub sdk: Option<&'a Path>,
    pub target: &'a Target,
    pub settings: &'a Settings,
    pub launch: &'a Launch,
    pub history: bool,
    pub form: Option<&'a serde_json::Value>,
}

type SwapBack = Box<dyn FnOnce() -> Result<(), String> + Send>;

struct Shown<'a> {
    title: &'a str,
    history: bool,
    form: Option<&'a serde_json::Value>,
    values: &'a serde_json::Value,
}

pub struct StoreStart<'a> {
    pub title: &'a str,
    pub api: &'a Api,
    pub host: &'a Host,
    pub prepared: Prepared,
    pub target: &'a Target,
    pub settings: &'a Settings,
    pub launch: &'a Launch,
    pub form: Option<&'a serde_json::Value>,
    pub swap_back: SwapBack,
}

impl Runs {
    pub fn start(&self, start: Start<'_>) -> Result<Arc<Run>, String> {
        let session = start
            .api
            .start_agent_session()
            .map_err(|e| format!("Couldn't start the agent session: {e}"))?;
        let script = match Script::start(
            start.host,
            start.source,
            Some(start.path),
            start.sdk,
            start.target,
            start.settings,
            start.launch,
        ) {
            Ok(script) => script,
            Err(error) => {
                end_session(start.api, &session);
                return Err(error);
            }
        };
        let run = self.add(
            &script,
            start.target,
            Shown {
                title: start.title,
                history: start.history,
                form: start.form,
                values: &start.launch.values,
            },
            false,
        );
        let (meter, pumped) = (Metered::new(start.api, session), run.clone());
        thread::spawn(move || pump(script, &pumped, meter));
        Ok(run)
    }

    pub fn start_store(&self, start: StoreStart<'_>) -> Result<Arc<Run>, String> {
        let Prepared {
            session,
            entry,
            source,
            modules,
            injector,
        } = start.prepared;
        let script = match Script::start_with(
            start.host,
            &source,
            &modules,
            Some(&entry),
            None,
            start.target,
            &start.settings.with_helper(&injector.path),
            start.launch,
        ) {
            Ok(script) => script,
            Err(error) => {
                if let Err(ending) = start.api.end_session(&session.session_id) {
                    eprintln!("Couldn't end session {}: {ending}", session.session_id);
                }
                return Err(error);
            }
        };
        let pinned = !injector.is_bundled();
        let run = self.add(
            &script,
            start.target,
            Shown {
                title: start.title,
                history: true,
                form: start.form,
                values: &start.launch.values,
            },
            pinned,
        );
        let billed = Billed::keep(
            start.api.clone(),
            session.session_id,
            Duration::from_secs(session.heartbeat_seconds.clamp(10, 120)),
            &run,
            pinned.then_some(start.swap_back),
        );
        let pumped = run.clone();
        thread::spawn(move || pump(script, &pumped, billed));
        Ok(run)
    }

    fn add(&self, script: &Script, target: &Target, shown: Shown<'_>, pinned: bool) -> Arc<Run> {
        let (id, pid) = (
            self.next.fetch_add(1, Ordering::Relaxed) + 1,
            target.client.pid,
        );
        let run = Arc::new(Run {
            id,
            pid,
            pinned,
            process: script.process(),
            log: Mutex::new(Log {
                first: 0,
                lines: VecDeque::new(),
                status: Status::Running,
            }),
            record: Mutex::new(Record::create(
                id,
                &Entry::Start {
                    pid,
                    title: shown.title.to_owned(),
                    history: shown.history,
                    settings: shown.form.cloned(),
                    values: Some(shown.values.clone()),
                },
            )),
            changed: Condvar::new(),
        });
        let mut list = lock(&self.list);
        while list.len() >= KEEP_RUNS {
            match list.iter().position(|r| !r.is_running()) {
                Some(index) => drop(list.remove(index)),
                None => break,
            }
        }
        list.push(run.clone());
        run
    }

    pub fn get(&self, id: u64) -> Option<Arc<Run>> {
        lock(&self.list).iter().find(|r| r.id == id).cloned()
    }

    pub fn running_on(&self, pid: u32) -> Option<Arc<Run>> {
        lock(&self.list)
            .iter()
            .find(|r| r.pid == pid && r.is_running())
            .cloned()
    }

    pub fn stop_all(&self) {
        let running: Vec<Arc<Run>> = lock(&self.list)
            .iter()
            .filter(|r| r.is_running())
            .cloned()
            .collect();
        for run in &running {
            run.stop();
        }
        for run in &running {
            run.read(&Read {
                since: usize::MAX,
                wait: STOP_GRACE,
                until_finished: true,
                most: 0,
                filter: None,
            });
        }
    }
}

fn end_session(api: &Api, session: &AgentSession) {
    if let Err(error) = api.end_agent_session(&session.id) {
        eprintln!("Couldn't end agent session {}: {error}", session.id);
    }
}

trait Meter: Send + 'static {
    fn beat(&mut self) {}
    fn end(self, run: &Run);
}

struct Metered {
    api: Api,
    session: AgentSession,
    every: Duration,
    beaten: Instant,
}

impl Metered {
    fn new(api: &Api, session: AgentSession) -> Self {
        Self {
            api: api.clone(),
            every: Duration::from_secs(session.heartbeat_seconds.clamp(10, 120)),
            session,
            beaten: Instant::now(),
        }
    }
}

impl Meter for Metered {
    fn beat(&mut self) {
        if self.beaten.elapsed() < self.every {
            return;
        }
        self.beaten = Instant::now();
        match self.api.agent_heartbeat(&self.session.id) {
            Ok(beat) if beat.ended => match self.api.start_agent_session() {
                Ok(new) => {
                    self.every = Duration::from_secs(new.heartbeat_seconds.clamp(10, 120));
                    self.session = new;
                }
                Err(error) => eprintln!("Couldn't restart the agent session: {error}"),
            },
            Ok(_) => {}
            Err(error) => eprintln!("Agent session heartbeat failed: {error}"),
        }
    }

    fn end(self, _: &Run) {
        end_session(&self.api, &self.session);
    }
}

struct Billed {
    keeper: thread::JoinHandle<()>,
    swap_back: Option<SwapBack>,
}

impl Billed {
    fn keep(
        api: Api,
        session_id: String,
        every: Duration,
        run: &Arc<Run>,
        swap_back: Option<SwapBack>,
    ) -> Self {
        let run = run.clone();
        let keeper = thread::spawn(move || {
            session::keep(
                &api,
                &session_id,
                &run.process,
                every,
                |event| match event {
                    Kept::Beat(_) => {}
                    Kept::Stop { reason, .. } => run.push(format!("warning: {reason}")),
                    Kept::Ended(Ok(ended)) => run.push(format!(
                        "Session ended, {} charged for the last minutes.",
                        credits_label(ended.charged as f64)
                    )),
                    Kept::Ended(Err(error)) => {
                        run.push(format!("warning: Couldn't end the session: {error}"));
                    }
                },
            );
        });
        Self { keeper, swap_back }
    }
}

impl Meter for Billed {
    fn end(self, run: &Run) {
        if self.keeper.join().is_err() {
            run.push("warning: The session's heartbeat crashed, so the server ends it.".into());
        }
        if let Some(Err(error)) = self.swap_back.map(|swap_back| swap_back()) {
            run.push(format!(
                "warning: Couldn't load the current agent back, so call load_agent: {error}"
            ));
        }
    }
}

fn pump(mut script: Script, run: &Run, mut meter: impl Meter) {
    let mut commands = run.commands();
    loop {
        for command in commands.take() {
            run.obey(&mut script, command);
        }
        for event in script.poll() {
            match event {
                ScriptEvent::Output(line) => run.push(line),
                ScriptEvent::Warning(text) => run.push(format!("warning: {text}")),
                ScriptEvent::Exit(exit) => run.push(match (exit.status, exit.reason) {
                    (injector::form::ExitStatus::Done, Some(reason)) => {
                        format!("exit: done, {reason}")
                    }
                    (injector::form::ExitStatus::Done, None) => "exit: done".into(),
                    (injector::form::ExitStatus::Blocked, Some(reason)) => {
                        format!("exit: blocked, {reason}")
                    }
                    (injector::form::ExitStatus::Blocked, None) => "exit: blocked".into(),
                }),
                ScriptEvent::Breaks(_) => {}
                ScriptEvent::Counters(counters) => run.record_counters(counters),
                ScriptEvent::Notify(notification) => run.record_notify(notification),
                ScriptEvent::Loot(report) => run.record_loot(report),
                ScriptEvent::Finished { result, stopped } => {
                    meter.end(run);
                    run.finish(match (stopped, result) {
                        (true, _) => Status::Stopped,
                        (false, Ok(())) => Status::Finished,
                        (false, Err(error)) => Status::Failed(error),
                    });
                    return;
                }
            }
        }
        meter.beat();
        thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(lines: &[&str]) -> Log {
        Log {
            first: 2,
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            status: Status::Finished,
        }
    }

    fn page(log: &Log, since: usize, most: usize, filter: Option<&Filter>) -> Page {
        let (start, next, lines) = log.pick(since, most, filter);
        Page {
            run: 1,
            pid: 7,
            since,
            start,
            next,
            lines,
            numbered: filter.is_some(),
            status: Status::Finished,
            record: Some("runs/1.jsonl".into()),
        }
    }

    #[test]
    fn a_filter_keeps_matching_lines_with_their_numbers() {
        let log = log(&["walk", "Bank open", "deposit", "bank closed"]);
        let bank = Filter::new(" BANK ");
        let found = page(&log, 0, 10, bank.as_ref());
        assert_eq!(
            found.lines,
            vec![(3, "Bank open".to_owned()), (5, "bank closed".to_owned())]
        );
        assert_eq!(found.next, 6);
        let text = found.text();
        assert!(text.contains("3: Bank open\n5: bank closed"), "{text}");
        assert!(text.contains("(2 earlier lines were dropped)"), "{text}");
        assert!(text.contains("full log: runs/1.jsonl"), "{text}");
        assert!(!log.fresh(6, bank.as_ref()));
        assert!(!log.fresh(0, Filter::new("teleport").as_ref()));
        assert!(Filter::new("  ").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_store_run_is_over_only_once_its_session_ended_and_the_agent_is_back() {
        use crate::fake_api::{FakeServer, Reply};
        let fake =
            FakeServer::start(|_, _| Reply::json(200, serde_json::json!({ "charged": 6_000 })));
        let config = crate::api::Config {
            api_url: fake.url.clone(),
            supabase_url: fake.url.clone(),
            anon_key: "anon".into(),
            site_url: String::new(),
            prices_url: String::new(),
        };
        let script = Script::stand_in(false, false, false);
        let run = Arc::new(Run {
            id: 1,
            pid: 7,
            pinned: true,
            process: script.process(),
            log: Mutex::new(Log {
                first: 0,
                lines: VecDeque::new(),
                status: Status::Running,
            }),
            record: Mutex::new(Record::unkept()),
            changed: Condvar::new(),
        });
        let billed = Billed::keep(
            Api::signed_in(config, "token"),
            "s1".into(),
            Duration::from_secs(60),
            &run,
            Some(Box::new(|| Err("the client is gone".into()))),
        );
        let pumped = run.clone();
        thread::spawn(move || pump(script, &pumped, billed));
        run.stop();
        let text = run
            .read(&Read {
                since: 0,
                wait: Duration::from_secs(10),
                until_finished: true,
                most: 10,
                filter: None,
            })
            .text();
        assert!(text.starts_with("run 1 on client 7: stopped"), "{text}");
        assert!(text.contains("Session ended, 0.006"), "{text}");
        assert!(
            text.contains("call load_agent: the client is gone"),
            "{text}"
        );
        assert_eq!(fake.count("POST", "/launcher/sessions/s1/end"), 1);
    }

    #[test]
    fn a_full_page_resumes_at_the_first_line_it_left_out() {
        let log = log(&["a1", "b", "a2", "a3"]);
        let first = page(&log, 0, 2, Filter::new("a").as_ref());
        assert_eq!(first.next, 5);
        let plain = page(&log, 3, 2, None);
        assert_eq!(plain.lines, vec![(3, "b".to_owned()), (4, "a2".to_owned())]);
        assert_eq!(plain.next, 5);
        assert!(!plain.text().contains("3: b"));
    }
}
