use std::collections::HashMap;
use std::time::Instant;

use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::{Entity, Point, Subscription};
use injector::form as spec_form;
use injector::manifest::Manifest;
use serde_json::Value;

use super::*;
use crate::api::models::ScriptManifest;
use crate::api::{Api, ApiError, Me, StoreScript};
use crate::queue::{
    self, Entry, FirstDue, Goal, OnChange, Outcome, Phase, Routine, Runner, Slot, WhenFinished,
};
use crate::queue_share::{self, Code, Part};
use crate::script::{Launch, Script};
use crate::session;
use crate::ui::fields::{self, NumberField, Range};
use crate::ui::{theme, widgets};

const LOGOUT_SOURCE: &str = "local Logout = require(\"@volcren/logout\")\nif not Logout.logout() then\n\terror(\"Couldn't log out\", 0)\nend\n";

pub(super) struct Check {
    me: Me,
    scripts: Vec<StoreScript>,
    manifests: HashMap<String, Result<ScriptManifest, String>>,
    quotes: HashMap<String, Result<crate::api::models::Quote, String>>,
    injectors: HashMap<String, Result<crate::injectors::Pinned, String>>,
    proxy_lost: Vec<String>,
}

fn check(
    api: &Api,
    bundled: &std::path::Path,
    ids: &[String],
    proxied: Option<&(Target, Settings)>,
) -> Result<Box<Check>, ApiError> {
    let me = api.me()?;
    let mut scripts = api.scripts(false)?;
    if me.is_tester_or_above() && ids.iter().any(|id| scripts.iter().all(|s| &s.id != id)) {
        scripts.extend(api.scripts(true)?);
    }
    let mut manifests = HashMap::new();
    let mut quotes = HashMap::new();
    for id in ids {
        if manifests.contains_key(id) {
            continue;
        }
        manifests.insert(id.clone(), api.manifest(id).map_err(|e| e.to_string()));
        quotes.insert(id.clone(), api.quote(id).map_err(|e| e.to_string()));
    }
    let injectors: HashMap<_, _> = quotes
        .iter()
        .filter_map(|(id, quote)| {
            let version = quote.as_ref().ok()?.injector.as_deref()?;
            Some((id.clone(), crate::injectors::pinned(api, bundled, version)))
        })
        .collect();
    let proxy_lost = injectors
        .iter()
        .filter(|(_, pinned)| quoted_proxy_lost(proxied, pinned.as_ref().ok()))
        .map(|(id, _)| id.clone())
        .collect();
    Ok(Box::new(Check {
        me,
        scripts,
        manifests,
        quotes,
        injectors,
        proxy_lost,
    }))
}

pub(super) struct Inspected {
    scripts: Vec<StoreScript>,
    manifests: HashMap<String, Result<ScriptManifest, String>>,
}

fn inspect(api: &Api, ids: &[String]) -> Result<Box<Inspected>, ApiError> {
    let me = api.me()?;
    let mut scripts = api.scripts(false)?;
    if me.is_tester_or_above() && ids.iter().any(|id| scripts.iter().all(|s| &s.id != id)) {
        scripts.extend(api.scripts(true)?);
    }
    let mut manifests = HashMap::new();
    for id in ids {
        if !manifests.contains_key(id) {
            manifests.insert(id.clone(), api.manifest(id).map_err(|e| e.to_string()));
        }
    }
    Ok(Box::new(Inspected { scripts, manifests }))
}

fn unset_fields(
    spec: &Value,
    given: &serde_json::Map<String, Value>,
    fitted: &serde_json::Map<String, Value>,
) -> Vec<String> {
    spec_form::fields(spec)
        .iter()
        .filter_map(|field| {
            let id = spec_form::id(field)?;
            let fits = given
                .get(id)
                .is_some_and(|value| match spec_form::kind(field) {
                    "check" | "choice" | "text" => fitted.get(id) == Some(value),
                    "number" => fitted.get(id).and_then(Value::as_f64) == value.as_f64(),
                    _ => true,
                });
            (!fits).then(|| {
                field
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_owned()
            })
        })
        .collect()
}

fn fit_entry(entry: &mut Entry, with_settings: bool, inspected: &Inspected) -> Vec<String> {
    let mut warnings = Vec::new();
    match inspected.scripts.iter().find(|s| s.id == entry.script_id) {
        None => warnings.push(format!("{} isn't available to your account.", entry.title)),
        Some(script) => {
            entry.title.clone_from(&script.title);
            if !script.can_access {
                warnings.push(format!("You can't run {} right now.", script.title));
            } else if !script.queueable {
                warnings.push(format!("{} can't run in a queue.", script.title));
            }
        }
    }
    let title = entry.title.clone();
    let manifest = match inspected.manifests.get(&entry.script_id) {
        Some(Ok(fetched)) => Manifest::parse(fetched.manifest.clone()),
        Some(Err(error)) => Err(error.clone()),
        None => return warnings,
    };
    let manifest = match manifest {
        Ok(manifest) => manifest,
        Err(error) => {
            warnings.push(format!("Couldn't check {title}'s settings: {error}"));
            return warnings;
        }
    };
    let spec = manifest
        .settings
        .clone()
        .unwrap_or_else(|| serde_json::json!({ "fields": [] }));
    let given = with_settings.then_some(&entry.settings);
    let fitted = crate::form::Form::new(spec.clone(), given).remembered();
    if with_settings {
        let unset = unset_fields(&spec, &entry.settings, &fitted);
        if !unset.is_empty() {
            warnings.push(format!(
                "{title}: check {} in its settings. The code didn't set them, or they no longer fit.",
                unset.join(", ")
            ));
        }
    }
    entry.settings = fitted;
    entry.spec_hash = spec_hash(&manifest);
    if let Some(goal) = &entry.goal
        && manifest.goals.iter().all(|g| g.id != goal.counter)
    {
        warnings.push(format!(
            "{title}'s goal {} no longer exists, so it was dropped.",
            goal.counter
        ));
        entry.goal = None;
    }
    warnings
}

fn append<T>(list: &mut Vec<T>, more: Vec<T>) -> bool {
    let room = queue::MAX_ENTRIES.saturating_sub(list.len());
    let cut = more.len() > room;
    list.extend(more.into_iter().take(room));
    cut
}

struct Paste {
    code: Code,
    warnings: Vec<String>,
}

pub fn spec_hash(manifest: &Manifest) -> Option<String> {
    manifest
        .settings
        .as_ref()
        .map(|spec| session::sha256_hex(spec.to_string().as_bytes()))
}

#[derive(Debug)]
struct Ready {
    script: StoreScript,
    manifest: Manifest,
    price: i64,
}

impl Check {
    fn ready(&self, entry: &Entry, confirmed: &crate::store::Confirmed) -> Result<Ready, String> {
        let title = &entry.title;
        let script = self
            .scripts
            .iter()
            .find(|s| s.id == entry.script_id)
            .ok_or_else(|| format!("{title} is no longer available to this account."))?;
        if !script.can_access {
            return Err(format!("You can't run {title} right now."));
        }
        if !script.queueable {
            return Err(format!("{title}'s live revision can't run in a queue."));
        }
        let fetched = match self.manifests.get(&entry.script_id) {
            Some(Ok(fetched)) => fetched,
            Some(Err(error)) => return Err(format!("{title}: {error}")),
            None => return Err(format!("{title} wasn't checked.")),
        };
        let manifest =
            Manifest::parse(fetched.manifest.clone()).map_err(|e| format!("{title}: {e}"))?;
        if !manifest.queueable {
            return Err(format!("{title}'s live revision can't run in a queue."));
        }
        if spec_hash(&manifest) != entry.spec_hash {
            return Err(format!(
                "{title}'s settings changed. Open its entry to check them."
            ));
        }
        if script.community && !confirmed.has(&script.id, fetched.revision) {
            return Err(format!(
                "{title} has a revision you haven't reviewed. Run it once from a client's scripts page."
            ));
        }
        let price = match self.quotes.get(&entry.script_id) {
            Some(Ok(quote)) => quote.price,
            Some(Err(error)) => return Err(format!("{title}: {error}")),
            None => return Err(format!("{title} wasn't quoted.")),
        };
        Ok(Ready {
            script: StoreScript {
                revision: Some(fetched.revision),
                ..script.clone()
            },
            manifest,
            price,
        })
    }
}

pub(super) struct Prompt {
    pid: u32,
    queue: queue::Queue,
    rows: Vec<(String, i64, Option<i64>)>,
    approved: HashMap<String, i64>,
    proxy_lost: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Kind {
    #[default]
    Queued,
    Routine,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Queued,
    Routines,
    Task(Slot),
    NewTask(Kind),
}

impl View {
    fn slot(self) -> Option<Slot> {
        match self {
            Self::Task(slot) => Some(slot),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Page {
    view: View,
    form: Option<(Slot, String, crate::form::Form)>,
    save_name: String,
    checking: Option<u32>,
    pasting: bool,
    paste: Option<Paste>,
    fetching: std::collections::HashSet<String>,
    prompt: Option<Prompt>,
    ui: Ui,
}

impl LoaderApp {
    pub(super) fn sync_queue_form(&mut self) {
        let Some((slot, script_id, form)) = &self.queue_page.form else {
            return;
        };
        let hash = self
            .manifests
            .get(script_id)
            .and_then(|(_, m)| spec_hash(m));
        if let Some(entry) = self
            .queues
            .current
            .entry_mut(*slot)
            .filter(|e| &e.script_id == script_id)
        {
            entry.settings = form.remembered();
            entry.spec_hash = hash;
        }
    }

    fn show_queue_view(&mut self, view: View) {
        self.sync_queue_form();
        self.queue_page.form = None;
        self.queue_page.view = view;
        self.queue_sidebar_open = false;
    }

    fn drop_entry(&mut self, from: usize, to: usize) {
        let entries = &mut self.queues.current.entries;
        if from == to || from >= entries.len() || to >= entries.len() {
            return;
        }
        self.sync_queue_form();
        self.queue_page.form = None;
        let entries = &mut self.queues.current.entries;
        let entry = entries.remove(from);
        entries.insert(to, entry);
        if let View::Task(Slot::Queued(index)) = self.queue_page.view {
            self.queue_page.view = View::Task(Slot::Queued(moved(index, from, to)));
        }
    }

    fn entry_form(&mut self) {
        let Some(slot) = self.queue_page.view.slot() else {
            return;
        };
        let Some(entry) = self.queues.current.entry(slot) else {
            self.queue_page.view = View::default();
            return;
        };
        if self
            .queue_page
            .form
            .as_ref()
            .is_some_and(|(shown, id, _)| *shown == slot && id == &entry.script_id)
        {
            return;
        }
        let script_id = entry.script_id.clone();
        match self.manifests.get(&script_id) {
            Some((_, manifest)) => {
                let spec = manifest
                    .settings
                    .clone()
                    .unwrap_or_else(|| serde_json::json!({ "fields": [] }));
                let mut form = crate::form::Form::new(spec, Some(&entry.settings));
                form.title = entry.title.clone();
                self.queue_page.form = Some((slot, script_id, form));
                self.sync_queue_form();
            }
            None if !self.queue_page.fetching.contains(&script_id) => {
                self.queue_page.fetching.insert(script_id.clone());
                self.api_job(move |api| Event::QueueManifest {
                    result: api.manifest(&script_id),
                    script_id,
                });
            }
            None => {}
        }
    }

    pub(super) fn queue_manifest(
        &mut self,
        script_id: String,
        result: Result<ScriptManifest, ApiError>,
    ) {
        self.queue_page.fetching.remove(&script_id);
        match result.map_err(|e| e.to_string()).and_then(|fetched| {
            Manifest::parse(fetched.manifest).map(|manifest| (fetched.revision, manifest))
        }) {
            Ok(cached) => {
                self.manifests.insert(script_id, cached);
            }
            Err(error) => {
                self.script_error(format!("Couldn't load the script's settings: {error}"))
            }
        }
    }

    fn queueable_scripts(&self) -> Vec<StoreScript> {
        let mut scripts: Vec<StoreScript> = self
            .store
            .scripts
            .iter()
            .filter(|s| s.queueable && s.can_access)
            .cloned()
            .collect();
        scripts.sort_by(|a, b| a.title.cmp(&b.title));
        scripts
    }

    fn check_queue(&mut self, pid: u32) {
        self.sync_queue_form();
        self.queue_page.checking = Some(pid);
        let ids: Vec<String> = self
            .queues
            .current
            .all_entries()
            .map(|e| e.script_id.clone())
            .collect();
        let helper = self.settings.helper.clone();
        let proxied = self.proxied_target(self.target_of(pid));
        self.api_job(move |api| Event::QueueChecked {
            pid,
            entry: false,
            result: check(&api, std::path::Path::new(&helper), &ids, proxied.as_ref()),
        });
    }

    pub(super) fn queue_checked(
        &mut self,
        pid: u32,
        entry: bool,
        result: Result<Box<Check>, ApiError>,
    ) {
        let check = match result {
            Ok(check) => check,
            Err(ApiError::SignedOut(why)) => return self.sign_out(Some(why)),
            Err(error) => {
                self.queue_page.checking = None;
                return if entry {
                    self.end_queue(pid, format!("Queue stopped: {error}"))
                } else {
                    self.script_error(format!("Couldn't check the queue: {error}"))
                };
            }
        };
        self.refresh_me(check.me.clone());
        for (id, fetched) in &check.manifests {
            if let Ok(fetched) = fetched
                && let Ok(manifest) = Manifest::parse(fetched.manifest.clone())
            {
                self.manifests
                    .insert(id.clone(), (fetched.revision, manifest));
            }
        }
        if entry {
            self.start_checked_entry(pid, &check);
        } else {
            self.queue_page.checking = None;
            self.prompt_queue(pid, &check);
        }
    }

    fn prompt_queue(&mut self, pid: u32, check: &Check) {
        let queue = self.queues.current.clone();
        let mut rows = Vec::new();
        let mut approved = HashMap::new();
        let mut problems = Vec::new();
        let every = queue
            .entries
            .iter()
            .map(|_| None)
            .chain(queue.routines.iter().map(|r| Some(r.every_minutes)));
        for (entry, every) in queue.all_entries().zip(every) {
            match check.ready(entry, &self.confirmed) {
                Ok(ready) => {
                    rows.push((
                        every.map_or_else(
                            || entry.title.clone(),
                            |minutes| format!("{}, every {minutes} min", entry.title),
                        ),
                        ready.price,
                        entry.most_cost(ready.price),
                    ));
                    approved.insert(entry.script_id.clone(), ready.price);
                }
                Err(problem) => problems.push(problem),
            }
        }
        if !problems.is_empty() {
            return self.script_error(format!("Couldn't start the queue: {}", problems.join(" ")));
        }
        let mut proxy_lost: Vec<String> = Vec::new();
        for entry in queue.all_entries() {
            if check.proxy_lost.contains(&entry.script_id) && !proxy_lost.contains(&entry.title) {
                proxy_lost.push(entry.title.clone());
            }
        }
        self.queue_page.prompt = Some(Prompt {
            pid,
            proxy_lost,
            queue,
            rows,
            approved,
        });
    }

    fn start_queue_entry(&mut self, pid: u32) {
        let Some(runner) = self.queue_runners.iter_mut().find(|r| r.pid == pid) else {
            return;
        };
        runner.phase = Phase::Starting;
        let Some(entry) = runner.entry() else {
            return;
        };
        let ids = vec![entry.script_id.clone()];
        let helper = self.settings.helper.clone();
        self.api_job(move |api| Event::QueueChecked {
            pid,
            entry: true,
            result: check(&api, std::path::Path::new(&helper), &ids, None),
        });
    }

    fn start_checked_entry(&mut self, pid: u32, check: &Check) {
        let Some(runner) = self
            .queue_runners
            .iter()
            .find(|r| r.pid == pid && r.phase == Phase::Starting)
        else {
            return;
        };
        let Some(entry) = runner.entry().cloned() else {
            return;
        };
        let approved = runner.approved.get(&entry.script_id).copied();
        let on_change = runner.queue.on_change;
        let resume = runner
            .resume
            .as_ref()
            .map(|(plan, at)| queue::resumed(plan, *at, Instant::now()));
        let ready = check
            .ready(&entry, &self.confirmed)
            .and_then(|ready| match approved {
                Some(price) if price == ready.price => Ok(ready),
                _ => Err(format!(
                    "{}'s price changed since the queue started.",
                    entry.title
                )),
            });
        let ready = match ready {
            Ok(ready) => ready,
            Err(change) => {
                return match on_change {
                    OnChange::Skip => {
                        self.script_info(format!("Skipping it: {change}"));
                        self.next_queue_entry(pid);
                    }
                    OnChange::Stop => self.end_queue(pid, format!("Queue stopped: {change}")),
                };
            }
        };
        let quote = match check.quotes.get(&entry.script_id) {
            Some(Ok(quote)) => quote.clone(),
            _ => return self.end_queue(pid, "Queue stopped: no quote.".into()),
        };
        if let Some(why) = session::start_block(&ready.script, &quote, check.me.microcredits) {
            return self.end_queue(pid, format!("Queue stopped: {why}"));
        }
        let injector = match check.injectors.get(&entry.script_id) {
            Some(Ok(injector)) => injector.clone(),
            Some(Err(error)) => return self.end_queue(pid, format!("Queue stopped: {error}")),
            None => return self.end_queue(pid, format!("Queue stopped: {}", session::UNSUPPORTED)),
        };
        let Some(target) = self
            .targets
            .iter()
            .find(|t| t.client.pid == pid && t.client.loaded.is_some())
            .cloned()
        else {
            return self.end_queue(pid, "Queue stopped: its client is gone.".into());
        };
        let spec = ready
            .manifest
            .settings
            .clone()
            .unwrap_or_else(|| serde_json::json!({ "fields": [] }));
        let form = crate::form::Form::new(spec, Some(&entry.settings));
        let values = match form.submitted(&self.layouts, &self.known_items) {
            crate::form::Outcome::Submitted(values) => values,
            _ => Value::Object(Default::default()),
        };
        self.start_store_script(PendingStart {
            script: ready.script,
            target,
            run: None,
            launch: Launch { values, resume },
            injector,
            proxy_lost: false,
        });
    }

    pub(super) fn queue_entry_started(&mut self, pid: u32, run: Option<u64>) {
        let Some(runner) = self
            .queue_runners
            .iter_mut()
            .find(|r| r.pid == pid && r.phase == Phase::Starting)
        else {
            return;
        };
        match run {
            Some(id) => {
                runner.phase = Phase::Running {
                    run: id,
                    finish_sent: None,
                };
                let progress = runner.progress();
                if let Some(run) = self.run_by_id_mut(id) {
                    run.info(format!("Queue {progress}."));
                }
            }
            None => self.end_queue(pid, "Queue stopped: the script didn't start.".into()),
        }
    }

    fn next_queue_entry(&mut self, pid: u32) {
        let Some(runner) = self.queue_runners.iter_mut().find(|r| r.pid == pid) else {
            return;
        };
        if !runner.finishing && runner.advance(Instant::now(), |n| rand::random_range(0..n)) {
            self.start_queue_entry(pid);
        } else {
            self.finish_queue(pid, "Queue finished.".into());
        }
    }

    fn finish_queue(&mut self, pid: u32, message: String) {
        let Some(runner) = self.queue_runners.iter().find(|r| r.pid == pid) else {
            return;
        };
        if runner.queue.when_finished == WhenFinished::StayLoggedIn {
            return self.end_queue_info(pid, message);
        }
        match self.start_logout(pid) {
            Ok(run) => {
                self.script_info(format!("{message} Logging out."));
                if let Some(runner) = self.queue_runners.iter_mut().find(|r| r.pid == pid) {
                    runner.phase = Phase::LoggingOut { run };
                }
            }
            Err(error) => self.end_queue(pid, format!("{message} Couldn't log out: {error}")),
        }
    }

    fn start_logout(&mut self, pid: u32) -> Result<u64, String> {
        let target = self
            .targets
            .iter()
            .find(|t| t.client.pid == pid && t.client.loaded.is_some())
            .cloned()
            .ok_or("its client is gone")?;
        let root = session::cache_root().ok_or("no cache folder")?;
        let injector = self
            .runs
            .iter()
            .rev()
            .find(|run| run.pid() == Some(pid))
            .and_then(|run| run.injector.clone());
        let settings = match &injector {
            Some(pinned) => self.settings.with_helper(&pinned.path),
            None => self.settings.clone(),
        };
        let script = Script::start(
            &self.script_host(),
            LOGOUT_SOURCE,
            Some(&root.join("queue-logout.luau")),
            None,
            &target,
            &settings,
            &Launch::default(),
        )?;
        let id = self.next_run_id();
        let mut run = Run::new(
            id,
            "Log out".into(),
            Some(script),
            Some(target),
            None,
            &self.settings,
        );
        run.info("The queue is logging the account out.");
        run.injector = injector;
        run.notify = false;
        self.runs.push(run);
        Ok(id)
    }

    fn end_queue_info(&mut self, pid: u32, message: String) {
        self.queue_runners.retain(|r| r.pid != pid);
        self.script_info(message);
        self.load_current_agent_back(pid);
    }

    pub(super) fn end_queue(&mut self, pid: u32, message: String) {
        self.queue_runners.retain(|r| r.pid != pid);
        self.script_error(message);
        self.load_current_agent_back(pid);
    }

    pub(super) fn drive_queues(&mut self) {
        if self.queue_runners.is_empty() {
            return;
        }
        self.wake.wake_after(std::time::Duration::from_secs(1));
        let pids: Vec<u32> = self.queue_runners.iter().map(|r| r.pid).collect();
        for pid in pids {
            self.drive_queue(pid);
        }
    }

    fn drive_queue(&mut self, pid: u32) {
        let Some(runner) = self.queue_runners.iter().find(|r| r.pid == pid) else {
            return;
        };
        match runner.phase.clone() {
            Phase::Starting => {}
            Phase::LoggingOut { run } => {
                if self.run_by_id(run).is_none_or(|r| !r.is_running()) {
                    self.end_queue_info(pid, "Queue finished.".into());
                }
            }
            Phase::Running { run, finish_sent } => {
                let Some(current) = self.run_by_id(run) else {
                    return self.end_queue(pid, "Queue stopped: its run was closed.".into());
                };
                if let Some((result, stopped)) = current.finished.clone() {
                    let session_open = current.store.as_ref().is_some_and(|store| {
                        !matches!(
                            store.closed.try_recv(),
                            Err(std::sync::mpsc::TryRecvError::Disconnected)
                        )
                    });
                    if session_open {
                        return;
                    }
                    let killed = runner.killed;
                    let title = current.title.clone();
                    let outcome = queue::outcome(&result, current.exit.as_ref(), killed, stopped);
                    let breaks = current.last_breaks.clone();
                    if let Some(runner) = self.queue_runners.iter_mut().find(|r| r.pid == pid) {
                        runner.resume = breaks.or(runner.resume.take());
                    }
                    return match outcome {
                        Outcome::Done => self.next_queue_entry(pid),
                        Outcome::Blocked => {
                            self.script_info(format!(
                                "{title} couldn't go on, so the queue moves on."
                            ));
                            self.next_queue_entry(pid);
                        }
                        Outcome::Failed => {
                            self.finish_queue(pid, format!("Queue stopped: {title} failed."))
                        }
                        Outcome::Stopped => {
                            self.end_queue(pid, format!("Queue stopped: {title} was stopped."))
                        }
                    };
                }
                let Some(entry) = runner.entry() else {
                    return;
                };
                match finish_sent {
                    None => {
                        let counter = entry
                            .goal
                            .as_ref()
                            .and_then(|g| current.counters.value(&g.counter));
                        if runner.finishing || entry.should_finish(current.run_time(), counter) {
                            let sent = current.send(Script::finish);
                            if let Some(run) = self.run_by_id_mut(run) {
                                run.report(sent, "The queue asked the script to wrap up.");
                            }
                            if let Some(runner) =
                                self.queue_runners.iter_mut().find(|r| r.pid == pid)
                            {
                                runner.phase = Phase::Running {
                                    run,
                                    finish_sent: Some(Instant::now()),
                                };
                            }
                        }
                    }
                    Some(_) => {
                        let grace = self.manifests.get(&entry.script_id).map_or(
                            injector::manifest::DEFAULT_FINISH_GRACE_MINUTES,
                            |(_, m)| m.finish_grace_minutes,
                        );
                        let late = runner.grace(grace).is_some_and(|left| left.is_zero());
                        if late && !runner.killed {
                            if let Some(runner) =
                                self.queue_runners.iter_mut().find(|r| r.pid == pid)
                            {
                                runner.killed = true;
                            }
                            if let Some(run) = self.run_by_id_mut(run) {
                                run.error(format!(
                                    "The script didn't wrap up within {grace} minutes, so it was stopped."
                                ));
                                run.stop();
                            }
                        }
                    }
                }
            }
        }
    }

    pub(super) fn queue_banner(&self, run: u64) -> Option<String> {
        self.queue_runners
            .iter()
            .find(|r| r.run_id() == Some(run))
            .map(Runner::progress)
    }
}

fn limits_text(entry: &Entry) -> String {
    let mut parts = Vec::new();
    if let Some(goal) = &entry.goal {
        parts.push(format!(
            "goal {} {}",
            crate::counters::number(goal.target),
            goal.counter
        ));
    }
    if let Some(min) = entry.min_minutes {
        parts.push(format!("at least {min} min"));
    }
    if let Some(max) = entry.max_minutes {
        parts.push(format!("at most {max} min"));
    }
    if parts.is_empty() {
        "until it ends".into()
    } else {
        parts.join(", ")
    }
}

const SAVE_NAME_WIDTH: Pixels = px(160.0);
const NUMBER_WIDTH: Pixels = px(110.0);
const PROMPT_WIDTH: Pixels = px(480.0);
const SECTION_GAP: Pixels = px(16.0);

struct SaveName {
    input: Entity<InputState>,
    hint: String,
    _subscription: Subscription,
}

struct Limits {
    slot: Slot,
    every: NumberField,
    goal: NumberField,
    min: NumberField,
    max: NumberField,
}

#[derive(Default)]
struct Ui {
    save_name: Option<SaveName>,
    limits: Option<Limits>,
    form: Option<((Slot, String), crate::form::FormUi)>,
}

#[derive(Clone, Copy)]
enum EntryAction {
    Duplicate,
    Remove,
}

fn act_on<T: Clone>(list: &mut Vec<T>, i: usize, action: EntryAction) -> Option<usize> {
    if i >= list.len() {
        return None;
    }
    match action {
        EntryAction::Remove => {
            list.remove(i);
            None
        }
        EntryAction::Duplicate if list.len() < queue::MAX_ENTRIES => {
            list.insert(i + 1, list[i].clone());
            Some(i + 1)
        }
        EntryAction::Duplicate => Some(i),
    }
}

fn moved(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

#[derive(Clone)]
struct DraggedEntry {
    index: usize,
    label: String,
}

struct EntryGhost {
    label: String,
    offset: Point<Pixels>,
}

impl Render for EntryGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .left(self.offset.x)
            .top(self.offset.y - px(12.0))
            .px(px(8.0))
            .py(px(4.0))
            .bg(theme::BG_HL)
            .border_1()
            .border_color(theme::BORDER)
            .rounded(px(2.0))
            .font_family(theme::MONO)
            .text_size(theme::sidebar_text())
            .text_color(theme::FG)
            .child(self.label.clone())
    }
}

#[derive(Clone, Copy)]
enum Bound {
    AtLeast,
    AtMost,
}

impl Bound {
    fn label(self) -> &'static str {
        match self {
            Self::AtLeast => "At least",
            Self::AtMost => "At most",
        }
    }

    fn of(self, entry: &mut Entry) -> &mut Option<u32> {
        match self {
            Self::AtLeast => &mut entry.min_minutes,
            Self::AtMost => &mut entry.max_minutes,
        }
    }

    fn field(self, limits: &Limits) -> &NumberField {
        match self {
            Self::AtLeast => &limits.min,
            Self::AtMost => &limits.max,
        }
    }
}

fn pick_goal(entry: &mut Entry, pick: Option<String>) {
    match pick {
        None => entry.goal = None,
        Some(counter) => {
            let target = entry.goal.as_ref().map_or(1.0, |g| g.target);
            entry.goal = Some(Goal { counter, target });
        }
    }
}

fn edit_entry(
    cx: &mut Context<LoaderApp>,
    slot: Slot,
    change: impl Fn(&mut Entry) + 'static,
) -> impl Fn(&mut App) + 'static {
    let app = cx.entity().downgrade();
    move |cx| {
        app.update(cx, |app, cx| {
            if let Some(entry) = app.queues.current.entry_mut(slot) {
                change(entry);
            }
            cx.notify();
        })
        .ok();
    }
}

impl Limits {
    fn new(slot: Slot, window: &mut Window, cx: &mut Context<LoaderApp>) -> Self {
        let app = cx.entity().downgrade();
        let number = |change: fn(&mut Entry, f64)| {
            let app = app.clone();
            move |value: f64, _: bool, cx: &mut App| {
                app.update(cx, |app, cx| {
                    if let Some(entry) = app.queues.current.entry_mut(slot) {
                        change(entry, value);
                    }
                    cx.notify();
                })
                .ok();
            }
        };
        let minutes = Range::new(1.0..=f64::from(queue::MAX_MINUTES)).integer();
        let every = {
            let app = app.clone();
            move |value: f64, _: bool, cx: &mut App| {
                app.update(cx, |app, cx| {
                    if let Slot::Routine(i) = slot
                        && let Some(routine) = app.queues.current.routines.get_mut(i)
                    {
                        routine.every_minutes = value as u32;
                    }
                    cx.notify();
                })
                .ok();
            }
        };
        Self {
            slot,
            every: NumberField::new(minutes, every, window, cx),
            goal: NumberField::new(
                Range::new(1.0..=1e9),
                number(|entry, value| {
                    if let Some(goal) = entry.goal.as_mut() {
                        goal.target = value;
                    }
                }),
                window,
                cx,
            ),
            min: NumberField::new(
                minutes,
                number(|entry, value| {
                    if entry.min_minutes.is_some() {
                        entry.min_minutes = Some(value as u32);
                    }
                }),
                window,
                cx,
            ),
            max: NumberField::new(
                minutes,
                number(|entry, value| {
                    if entry.max_minutes.is_some() {
                        entry.max_minutes = Some(value as u32);
                    }
                }),
                window,
                cx,
            ),
        }
    }
}

fn row() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(theme::ITEM_GAP)
        .gap_y(theme::LINE_GAP)
}

fn slot_key(slot: Slot) -> usize {
    match slot {
        Slot::Queued(i) => i * 2,
        Slot::Routine(i) => i * 2 + 1,
    }
}

fn section_view(title: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::LINE_GAP)
        .child(widgets::strong(title).mb(px(8.0)))
}

fn section_separator() -> Div {
    widgets::separator().mt(SECTION_GAP).mb(SECTION_GAP)
}

fn vertical_separator() -> Div {
    div()
        .flex_none()
        .w(px(1.0))
        .h(theme::interact_height())
        .bg(theme::BORDER)
}

fn selectable(
    id: impl Into<ElementId>,
    label: String,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(theme::interact_height())
        .px(theme::BUTTON_PADDING)
        .cursor_pointer()
        .when(selected, |this| this.bg(theme::SEL).text_color(theme::BLUE))
        .hover(|style| style.bg(theme::SEL))
        .on_click(on_click)
        .child(label)
}

fn minutes_suffix() -> Div {
    div().text_color(theme::COMMENT).child("min")
}

impl LoaderApp {
    fn ask_queue_to_finish(&mut self, pid: u32) {
        if let Some(runner) = self.queue_runners.iter_mut().find(|r| r.pid == pid) {
            runner.finishing = true;
        }
    }

    fn stop_queue(&mut self, pid: u32) {
        self.end_queue(pid, "Queue stopped.".into());
        if let Some(run) = self
            .runs
            .iter_mut()
            .find(|r| r.target.as_ref().is_some_and(|t| t.client.pid == pid) && r.is_running())
        {
            run.stop();
        }
    }

    fn load_saved_queue(&mut self, name: String) {
        self.show_queue_view(View::default());
        self.queues.load(&name);
        self.queue_page.save_name = name;
    }

    fn save_queue(&mut self) {
        self.sync_queue_form();
        let name = if self.queue_page.save_name.trim().is_empty() {
            self.queues.current.name.clone()
        } else {
            self.queue_page.save_name.clone()
        };
        match self.queues.save_as(&name) {
            Ok(()) => self.info(format!("Saved the queue {}.", name.trim())),
            Err(error) => self.error(error),
        }
    }

    fn delete_saved_queue(&mut self) {
        let name = self.queues.current.name.clone();
        self.queues.delete(&name);
        self.info(format!("Deleted the saved queue {name}."));
    }

    fn add_queue_entry(&mut self, kind: Kind, script: &StoreScript) {
        self.sync_queue_form();
        let entry = Entry::new(script.id.clone(), script.title.clone());
        let queue = &mut self.queues.current;
        let slot = match kind {
            Kind::Queued => {
                queue.entries.push(entry);
                Slot::Queued(queue.entries.len() - 1)
            }
            Kind::Routine => {
                queue.routines.push(Routine::new(entry));
                Slot::Routine(queue.routines.len() - 1)
            }
        };
        self.show_queue_view(View::Task(slot));
    }

    fn copy_queue_code(&mut self, part: Part, settings: bool) {
        self.sync_queue_form();
        let code = Code::of(&self.queues.current, part, settings, &self.layouts);
        match queue_share::encode(&code) {
            Ok(text) => {
                self.copy = Some(text);
                self.info(format!("Copied a queue code with {}.", code.summary()));
            }
            Err(error) => self.error(format!("Couldn't make a queue code: {error}")),
        }
    }

    fn paste_queue_code(&mut self, text: Option<String>) {
        let code = match text
            .ok_or_else(|| "The clipboard holds no text to paste.".to_owned())
            .and_then(|text| queue_share::decode(&text))
        {
            Ok(code) => code,
            Err(error) => return self.error(error),
        };
        let mut ids: Vec<String> = code.entries().map(|e| e.script_id.clone()).collect();
        ids.sort();
        ids.dedup();
        self.queue_page.pasting = true;
        self.api_job(move |api| Event::QueuePasted {
            result: inspect(&api, &ids),
            code: Box::new(code),
        });
    }

    pub(super) fn queue_pasted(
        &mut self,
        mut code: Code,
        result: Result<Box<Inspected>, ApiError>,
    ) {
        self.queue_page.pasting = false;
        let inspected = match result {
            Ok(inspected) => inspected,
            Err(ApiError::SignedOut(why)) => return self.sign_out(Some(why)),
            Err(error) => return self.error(format!("Couldn't check the queue code: {error}")),
        };
        let with_settings = code.settings;
        let warnings = code
            .entries_mut()
            .flat_map(|entry| fit_entry(entry, with_settings, &inspected))
            .collect();
        for (id, fetched) in &inspected.manifests {
            if let Ok(fetched) = fetched
                && let Ok(manifest) = Manifest::parse(fetched.manifest.clone())
            {
                self.manifests
                    .insert(id.clone(), (fetched.revision, manifest));
            }
        }
        self.queue_page.paste = Some(Paste { code, warnings });
    }

    fn answer_paste(&mut self, replace: Option<bool>) {
        let Some(Paste { mut code, .. }) = self.queue_page.paste.take() else {
            return;
        };
        let Some(replace) = replace else {
            return;
        };
        self.sync_queue_form();
        self.queue_page.form = None;
        let renamed = crate::layouts::import(&mut self.layouts, &code.layouts);
        for entry in code.entries_mut() {
            crate::layouts::follow_renames(&mut entry.settings, &renamed);
        }
        let summary = code.summary();
        let queue = &mut self.queues.current;
        let mut cut = false;
        if let Some(queued) = code.queued {
            if replace {
                queue.entries = queued.entries;
                queue.repeat = queued.repeat;
            } else {
                cut |= append(&mut queue.entries, queued.entries);
            }
        }
        if let Some(routines) = code.routines {
            if replace {
                queue.routines = routines.routines;
                queue.first_due = routines.first_due;
                queue.routines_at_end = routines.at_end;
            } else {
                cut |= append(&mut queue.routines, routines.routines);
            }
        }
        if replace && let Some(finish) = code.finish {
            queue.when_finished = finish.when_finished;
            queue.on_change = finish.on_change;
        }
        self.queue_page.view = View::default();
        self.info(format!("Pasted {summary}."));
        if cut {
            self.error(format!(
                "A queue holds at most {} tasks of each kind, so the rest were left out.",
                queue::MAX_ENTRIES
            ));
        }
    }

    fn render_copy_buttons(&self, part: Part, cx: &mut Context<Self>) -> Div {
        let (id, plain, with) = match part {
            Part::Queued => ("queue-copy-queued", "Copy", "Copy with settings"),
            Part::Routines => ("queue-copy-routines", "Copy", "Copy with settings"),
            Part::All => ("queue-copy-all", "Copy queue", "Copy with settings"),
        };
        row()
            .child(
                widgets::button(
                    id,
                    plain,
                    true,
                    cx.listener(move |app, _: &ClickEvent, _, cx| {
                        app.copy_queue_code(part, false);
                        cx.notify();
                    }),
                )
                .tooltip(widgets::tooltip(
                    "Copies a code with the tasks, their goals, times and intervals, and the options, for someone to paste in their loader.",
                )),
            )
            .child(
                widgets::button(
                    gpui_kit::SharedString::from(format!("{id}-settings")),
                    with,
                    true,
                    cx.listener(move |app, _: &ClickEvent, _, cx| {
                        app.copy_queue_code(part, true);
                        cx.notify();
                    }),
                )
                .tooltip(widgets::tooltip(
                    "Also copies each task's settings, text fields included, and the layouts they pick.",
                )),
            )
            .child(
                widgets::button(
                    gpui_kit::SharedString::from(format!("{id}-paste")),
                    if self.queue_page.pasting {
                        "Checking the code…"
                    } else {
                        "Paste code"
                    },
                    !self.queue_page.pasting,
                    cx.listener(|app, _: &ClickEvent, _, cx| {
                        let text = cx.read_from_clipboard().and_then(|item| item.text());
                        app.paste_queue_code(text);
                        cx.notify();
                    }),
                )
                .tooltip(widgets::tooltip(
                    "Loads a queue code someone copied: their queued tasks, routine tasks or both. You choose to add them to your queue or replace yours.",
                )),
            )
    }

    fn act_on_entry(&mut self, slot: Slot, action: EntryAction) {
        self.sync_queue_form();
        self.queue_page.form = None;
        let queue = &mut self.queues.current;
        let view = match slot {
            Slot::Queued(i) => act_on(&mut queue.entries, i, action).map(Slot::Queued),
            Slot::Routine(i) => act_on(&mut queue.routines, i, action).map(Slot::Routine),
        };
        self.queue_page.view = view.map_or(View::default(), View::Task);
    }

    fn answer_queue_prompt(&mut self, start: bool) {
        if !start {
            self.queue_page.prompt = None;
            return;
        }
        if let Some(prompt) = self.queue_page.prompt.take() {
            if self.free_client(prompt.pid).is_none() {
                return self.script_error("The queue's client is gone or busy.");
            }
            let pid = prompt.pid;
            self.queue_runners
                .push(Runner::new(prompt.queue, pid, prompt.approved));
            self.script_info("Queue started.");
            self.start_queue_entry(pid);
        }
    }

    pub(super) fn render_queue(
        &mut self,
        pid: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(theme::LINE_GAP)
            .child(widgets::heading(format!("Client {pid}: queue")));
        if self.auth.me().is_none() {
            return page
                .child("Sign in to queue store scripts.")
                .into_any_element();
        }
        if !self.store.loaded && !self.store.loading && self.store.error.is_none() {
            self.fetch_scripts();
        }
        if let Some(running) = self.render_running_queue(pid, cx) {
            return page
                .child(running.mt(px(8.0)))
                .child(section_separator())
                .children(self.render_running_entry(pid))
                .into_any_element();
        }
        let saved = self.render_saved_queues(pid, window, cx);
        let options = self.render_queue_options(cx);
        self.entry_form();
        let body = match self.queue_page.view {
            View::Queued => self.render_queued_view(cx),
            View::Routines => self.render_routines_view(cx),
            View::NewTask(kind) => self.render_new_task(kind, cx),
            View::Task(_) => match self.render_entry_editor(window, cx) {
                Some(editor) => editor,
                None => self.render_queued_view(cx),
            },
        };
        let prompt = self
            .queue_page
            .prompt
            .as_ref()
            .is_some_and(|prompt| prompt.pid == pid)
            .then(|| self.render_queue_prompt(window, cx))
            .flatten();
        let paste = self.render_paste_prompt(window, cx);
        page.child(saved.mt(px(8.0)))
            .child(options.mt(px(8.0)))
            .child(section_separator())
            .child(
                div()
                    .id("queue")
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .overflow_y_scrollbar(),
            )
            .children(prompt)
            .children(paste)
            .into_any_element()
    }

    pub(super) fn render_queue_sidebar(&mut self, pid: u32, cx: &mut Context<Self>) -> Div {
        let running = self.queue_on(pid).is_some();
        let (routines, queued) = match self.queue_on(pid) {
            Some(runner) => (
                Self::running_rows(runner, Kind::Routine),
                Self::running_rows(runner, Kind::Queued),
            ),
            None => (
                self.task_rows(Kind::Routine, cx),
                self.task_rows(Kind::Queued, cx),
            ),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::BG_DARK)
            .child(
                sidebar_frame()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar_heading("QUEUE"))
                    .child(self.section_row(
                        "queue-routines",
                        format!("{ICON_CLOCK} routine tasks/"),
                        View::Routines,
                        running,
                        cx,
                    ))
                    .children(routines)
                    .child(
                        self.section_row(
                            "queue-queued",
                            format!("{ICON_QUEUE} queued tasks/"),
                            View::Queued,
                            running,
                            cx,
                        )
                        .mt(px(8.0)),
                    )
                    .children(queued)
                    .overflow_y_scrollbar()
                    .id("queue-sidebar"),
            )
    }

    fn section_row(
        &self,
        id: &'static str,
        label: String,
        view: View,
        running: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = sidebar_root(id, label)
            .flex()
            .items_center()
            .h(theme::interact_height());
        if running {
            return row;
        }
        row.cursor_pointer()
            .when(self.queue_page.view == view, |this| this.bg(theme::BG_HL))
            .hover(|style| style.bg(theme::BG_HL))
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                app.show_queue_view(view);
                cx.notify();
            }))
    }

    fn running_rows(runner: &Runner, kind: Kind) -> Vec<Stateful<Div>> {
        let current = runner.slot();
        let titles: Vec<&str> = match kind {
            Kind::Queued => runner
                .queue
                .entries
                .iter()
                .map(|e| e.title.as_str())
                .collect(),
            Kind::Routine => runner
                .queue
                .routines
                .iter()
                .map(|r| r.entry.title.as_str())
                .collect(),
        };
        let last = titles.len().saturating_sub(1);
        titles
            .into_iter()
            .enumerate()
            .map(|(i, title)| {
                let (slot, done, id) = match kind {
                    Kind::Queued => (
                        Slot::Queued(i),
                        i < runner.index || runner.routine.is_some() && i == runner.index,
                        "queue-running-entry",
                    ),
                    Kind::Routine => (Slot::Routine(i), false, "queue-running-routine"),
                };
                sidebar_row(
                    (id, i),
                    false,
                    done,
                    (if i == last { "└╴" } else { "├╴" }).into(),
                    (title.to_owned(), (slot == current).then_some(theme::GREEN)),
                )
                .cursor_default()
            })
            .collect()
    }

    fn task_rows(&self, kind: Kind, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let queue = &self.queues.current;
        let titles: Vec<String> = match kind {
            Kind::Queued => queue.entries.iter().map(|e| e.title.clone()).collect(),
            Kind::Routine => queue
                .routines
                .iter()
                .map(|r| r.entry.title.clone())
                .collect(),
        };
        let ids = match kind {
            Kind::Queued => ["queue-entry", "queue-new-task"],
            Kind::Routine => ["queue-routine", "queue-new-routine"],
        };
        let slot = move |i| match kind {
            Kind::Queued => Slot::Queued(i),
            Kind::Routine => Slot::Routine(i),
        };
        let last = titles.len().saturating_sub(1);
        let full = titles.len() >= queue::MAX_ENTRIES;
        let view = self.queue_page.view;
        let draggable = kind == Kind::Queued;
        let rows = titles.into_iter().enumerate().map(|(i, title)| {
            let row = sidebar_row(
                (ids[0], i),
                view == View::Task(slot(i)),
                false,
                "├╴".into(),
                (title.clone(), None),
            )
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                app.show_queue_view(View::Task(slot(i)));
                cx.notify();
            }));
            if !draggable {
                return row;
            }
            row.on_drag(
                DraggedEntry {
                    index: i,
                    label: title,
                },
                |dragged, offset, _, cx| {
                    let label = dragged.label.clone();
                    cx.new(|_| EntryGhost { label, offset })
                },
            )
            .drag_over::<DraggedEntry>(|style, _, _, _| style.bg(theme::SEL))
            .on_drop(cx.listener(move |app, dragged: &DraggedEntry, _, cx| {
                app.drop_entry(dragged.index, i);
                cx.notify();
            }))
        });
        let new_task = sidebar_row(
            ids[1],
            view == View::NewTask(kind),
            full,
            "└╴".into(),
            ("+ new task".into(), None),
        )
        .when(draggable, |this| {
            this.drag_over::<DraggedEntry>(|style, _, _, _| style.bg(theme::SEL))
                .on_drop(cx.listener(move |app, dragged: &DraggedEntry, _, cx| {
                    app.drop_entry(dragged.index, last);
                    cx.notify();
                }))
        });
        let new_task = if full {
            new_task
                .cursor_default()
                .tooltip(widgets::tooltip("This list is full."))
        } else {
            new_task.on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                app.show_queue_view(View::NewTask(kind));
                cx.notify();
            }))
        };
        rows.chain(std::iter::once(new_task)).collect()
    }

    fn render_running_entry(&self, pid: u32) -> Option<Div> {
        let runner = self.queue_on(pid)?;
        let entry = runner.entry()?;
        let every = runner
            .routine
            .and_then(|i| runner.queue.routines.get(i))
            .map(|r| format!("Routine task, every {} min", r.every_minutes));
        Some(
            div()
                .flex()
                .flex_col()
                .gap(theme::LINE_GAP)
                .child(widgets::strong(entry.title.clone()))
                .children(every.map(widgets::weak))
                .child(widgets::weak(limits_text(entry))),
        )
    }

    fn render_queued_view(&self, cx: &mut Context<Self>) -> Div {
        let app = cx.entity().downgrade();
        let repeat = fields::checkbox(
            "queue-repeat",
            "Repeat",
            self.queues.current.repeat,
            true,
            move |on, cx| {
                app.update(cx, |app, cx| {
                    app.queues.current.repeat = on;
                    cx.notify();
                })
                .ok();
            },
        )
        .tooltip("Starts over from the first queued task after the last one.");
        let hint = if self.queues.current.entries.is_empty() {
            "Add tasks with + new task. Each task keeps its own settings."
        } else {
            "Pick a task to change its settings, or drag it to change the order."
        };
        section_view("Queued tasks")
            .child(widgets::weak(
                "Queued tasks run in order, one after another.",
            ))
            .child(row().child(repeat).mt(px(8.0)))
            .child(widgets::weak(hint).mt(px(8.0)))
            .child(self.render_copy_buttons(Part::Queued, cx).mt(SECTION_GAP))
    }

    fn render_routines_view(&self, cx: &mut Context<Self>) -> Div {
        let queue = &self.queues.current;
        let app = cx.entity().downgrade();
        let first = |label: &'static str, due: FirstDue| {
            let app = app.clone();
            widgets::Choice::new(label, queue.first_due == due, move |_, cx| {
                app.update(cx, |app, cx| {
                    app.queues.current.first_due = due;
                    cx.notify();
                })
                .ok();
            })
        };
        let first_due = widgets::combo(
            "queue_first_due",
            match queue.first_due {
                FirstDue::AfterInterval => "after one interval",
                FirstDue::AtStart => "after the first queued task",
            },
            vec![
                first("after one interval", FirstDue::AfterInterval),
                first("after the first queued task", FirstDue::AtStart),
            ],
        );
        let at_end = {
            let app = app.clone();
            fields::checkbox(
                "queue-routines-at-end",
                "Run due routines before the queue ends",
                queue.routines_at_end,
                true,
                move |on, cx| {
                    app.update(cx, |app, cx| {
                        app.queues.current.routines_at_end = on;
                        cx.notify();
                    })
                    .ok();
                },
            )
            .tooltip("When the last queued task ends, each routine that is due runs once before the queue finishes.")
        };
        section_view("Routine tasks")
            .child(widgets::weak(
                "Routine tasks run between queued tasks. Whenever a task ends, each routine whose interval has passed since it last ended runs, in random order, before the next queued task.",
            ))
            .child(row().child("First run:").child(first_due).mt(px(8.0)))
            .child(row().child(at_end))
            .child(self.render_copy_buttons(Part::Routines, cx).mt(SECTION_GAP))
    }

    fn render_new_task(&self, kind: Kind, cx: &mut Context<Self>) -> Div {
        let scripts = self.queueable_scripts();
        let none = scripts.is_empty() && self.store.loaded;
        let loading = scripts.is_empty() && self.store.loading;
        let (title, hint) = match kind {
            Kind::Queued => ("New queued task", "Pick a script to add to the queue."),
            Kind::Routine => (
                "New routine task",
                "Pick a script to run routinely between queued tasks.",
            ),
        };
        section_view(title)
            .child(widgets::weak(hint))
            .children(scripts.into_iter().enumerate().map(|(i, script)| {
                selectable(
                    ("queue-new-script", i),
                    script.title.clone(),
                    false,
                    cx.listener(move |app, _: &ClickEvent, _, cx| {
                        app.add_queue_entry(kind, &script);
                        cx.notify();
                    }),
                )
            }))
            .when(none, |this| {
                this.child(widgets::weak(
                    "None of your scripts can run in a queue yet.",
                ))
            })
            .when(loading, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::ITEM_GAP)
                        .child(Spinner::new())
                        .child("Loading your scripts…"),
                )
            })
    }

    fn render_running_queue(&self, pid: u32, cx: &mut Context<Self>) -> Option<Div> {
        self.queue_on(pid).map(|runner| {
            row()
                .child(widgets::status_dot(theme::GREEN))
                .child(runner.progress())
                .child(widgets::weak(crate::xp::duration(runner.started.elapsed())))
                .child(
                    widgets::button(
                        ("queue-finish", pid as usize),
                        "Finish",
                        true,
                        cx.listener(move |app, _: &ClickEvent, _, cx| {
                            app.ask_queue_to_finish(pid);
                            cx.notify();
                        }),
                    )
                    .tooltip(widgets::tooltip(
                        "Lets the current script wrap up, then ends the queue.",
                    )),
                )
                .child(
                    widgets::button(
                        ("queue-stop", pid as usize),
                        "Stop",
                        true,
                        cx.listener(move |app, _: &ClickEvent, _, cx| {
                            app.stop_queue(pid);
                            cx.notify();
                        }),
                    )
                    .tooltip(widgets::tooltip(
                        "Stops the current script now and ends the queue.",
                    )),
                )
        })
    }

    fn save_name_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let hint = &self.queues.current.name;
        let save = self.queue_page.ui.save_name.get_or_insert_with(|| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint.clone()));
            let subscription =
                cx.subscribe_in(&input, window, |app, input, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        app.queue_page.save_name = input.read(cx).value().to_string();
                        cx.notify();
                    }
                });
            SaveName {
                input,
                hint: hint.clone(),
                _subscription: subscription,
            }
        });
        if &save.hint != hint {
            save.hint.clone_from(hint);
            let hint = hint.clone();
            save.input
                .update(cx, |input, cx| input.set_placeholder(hint, window, cx));
        }
        let name = &self.queue_page.save_name;
        if save.input.read(cx).value().as_ref() != name.as_str() {
            let name = name.clone();
            save.input
                .update(cx, |input, cx| input.set_value(name, window, cx));
        }
        save.input.clone()
    }

    fn render_saved_queues(
        &mut self,
        pid: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let input = self.save_name_input(window, cx);
        let app = cx.entity().downgrade();
        let choices = self
            .queues
            .saved
            .iter()
            .map(|saved| {
                let (app, name) = (app.clone(), saved.name.clone());
                widgets::Choice::new(saved.name.clone(), false, move |_, cx| {
                    let name = name.clone();
                    app.update(cx, |app, cx| {
                        app.load_saved_queue(name);
                        cx.notify();
                    })
                    .ok();
                })
            })
            .collect();
        let saved = self
            .queues
            .saved
            .iter()
            .any(|q| q.name == self.queues.current.name);
        row()
            .child(self.render_queue_start(pid, cx))
            .child(vertical_separator())
            .child(widgets::combo(
                "saved_queues",
                "Load a saved queue",
                choices,
            ))
            .child(Input::new(&input).small().w(SAVE_NAME_WIDTH))
            .child(widgets::button(
                "queue-save",
                "Save",
                true,
                cx.listener(|app, _: &ClickEvent, _, cx| {
                    app.save_queue();
                    cx.notify();
                }),
            ))
            .when(saved, |this| {
                this.child(widgets::button(
                    "queue-delete-saved",
                    "Delete saved",
                    true,
                    cx.listener(|app, _: &ClickEvent, _, cx| {
                        app.delete_saved_queue();
                        cx.notify();
                    }),
                ))
            })
    }

    fn render_queue_options(&self, cx: &mut Context<Self>) -> Div {
        let queue = &self.queues.current;
        let app = cx.entity().downgrade();
        let set = |label: &'static str, selected: bool, apply: fn(&mut queue::Queue)| {
            let app = app.clone();
            widgets::Choice::new(label, selected, move |_, cx| {
                app.update(cx, |app, cx| {
                    apply(&mut app.queues.current);
                    cx.notify();
                })
                .ok();
            })
        };
        let when_finished = widgets::combo(
            "queue_when_finished",
            match queue.when_finished {
                WhenFinished::LogOut => "log out",
                WhenFinished::StayLoggedIn => "stay logged in",
            },
            vec![
                set(
                    "log out",
                    queue.when_finished == WhenFinished::LogOut,
                    |q| q.when_finished = WhenFinished::LogOut,
                ),
                set(
                    "stay logged in",
                    queue.when_finished == WhenFinished::StayLoggedIn,
                    |q| q.when_finished = WhenFinished::StayLoggedIn,
                ),
            ],
        );
        let on_change = widgets::combo(
            "queue_on_change",
            match queue.on_change {
                OnChange::Stop => "stop the queue",
                OnChange::Skip => "skip it",
            },
            vec![
                set("stop the queue", queue.on_change == OnChange::Stop, |q| {
                    q.on_change = OnChange::Stop
                }),
                set("skip it", queue.on_change == OnChange::Skip, |q| {
                    q.on_change = OnChange::Skip
                }),
            ],
        );
        let options = row()
            .child("When finished:")
            .child(when_finished)
            .child(
                div()
                    .id("queue-on-change-label")
                    .child("If a script changed:")
                    .tooltip(widgets::tooltip(
                        "Its price, its settings or a new community revision since the queue started.",
                    )),
            )
            .child(on_change);
        let share = self.render_copy_buttons(Part::All, cx);
        div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .child(options)
            .child(share)
    }

    fn render_queue_start(&self, pid: u32, cx: &mut Context<Self>) -> Stateful<Div> {
        let target = self.free_client(pid).cloned();
        let problem = self
            .queues
            .current
            .problem()
            .or_else(|| self.run_block(target.as_ref()))
            .or_else(|| {
                self.queue_page
                    .checking
                    .map(|_| "Checking the queue…".into())
            });
        widgets::button(
            "queue-start",
            "Start queue",
            problem.is_none(),
            cx.listener(move |app, _: &ClickEvent, _, cx| {
                app.check_queue(pid);
                cx.notify();
            }),
        )
        .when_some(problem, |this, why| this.tooltip(widgets::tooltip(why)))
    }

    fn render_minutes(
        &mut self,
        slot: Slot,
        bound: Bound,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(entry) = self.queues.current.entry_mut(slot) else {
            return div();
        };
        let value = *bound.of(entry);
        let label = bound.label();
        let toggle = edit_entry(cx, slot, move |entry| {
            let value = bound.of(entry);
            *value = if value.is_some() { None } else { Some(60) };
        });
        let field = self
            .queue_page
            .ui
            .limits
            .as_ref()
            .map(|limits| bound.field(limits));
        let input = value.zip(field).map(|(value, field)| {
            field.sync(f64::from(value), window, cx);
            field.input(true).w(NUMBER_WIDTH).suffix(minutes_suffix())
        });
        div()
            .flex()
            .items_center()
            .gap(theme::ITEM_GAP)
            .child(fields::checkbox(
                (label, slot_key(slot)),
                label,
                value.is_some(),
                true,
                move |_, cx| toggle(cx),
            ))
            .children(input)
    }

    fn render_entry_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let slot = self.queue_page.view.slot()?;
        let entry = self.queues.current.entry(slot)?;
        let goals = self
            .manifests
            .get(&entry.script_id)
            .map(|(_, m)| m.goals.clone())
            .unwrap_or_default();
        if self
            .queue_page
            .ui
            .limits
            .as_ref()
            .is_none_or(|limits| limits.slot != slot)
        {
            self.queue_page.ui.limits = Some(Limits::new(slot, window, cx));
        }
        let queue = &self.queues.current;
        let entry = queue.entry(slot)?;
        let title = entry.title.clone();
        let (room, every) = match slot {
            Slot::Queued(_) => (queue.entries.len() < queue::MAX_ENTRIES, None),
            Slot::Routine(i) => (
                queue.routines.len() < queue::MAX_ENTRIES,
                queue.routines.get(i).map(|r| r.every_minutes),
            ),
        };
        let current = entry
            .goal
            .as_ref()
            .and_then(|g| goals.iter().find(|goal| goal.id == g.counter))
            .map_or("none".to_owned(), |g| g.label.clone());
        let target = entry.goal.as_ref().map(|g| g.target);
        let mut pick = |label: String, selected: bool, counter: Option<String>| {
            let change = edit_entry(cx, slot, move |entry| pick_goal(entry, counter.clone()));
            widgets::Choice::new(label, selected, move |_, cx| change(cx))
        };
        let choices = std::iter::once(pick("none".into(), target.is_none(), None))
            .chain(
                goals
                    .iter()
                    .map(|goal| pick(goal.label.clone(), false, Some(goal.id.clone()))),
            )
            .collect();
        let goal_input = target.and_then(|target| {
            let field = &self.queue_page.ui.limits.as_ref()?.goal;
            field.sync(target, window, cx);
            Some(field.input(true).w(NUMBER_WIDTH))
        });
        let goal = row()
            .child("Goal:")
            .child(widgets::combo(
                ("queue_goal", slot_key(slot)),
                current,
                choices,
            ))
            .children(goal_input)
            .when(goals.is_empty(), |this| {
                this.child(widgets::weak("(this script names no goals)"))
            });
        let every = every.and_then(|every| {
            let field = &self.queue_page.ui.limits.as_ref()?.every;
            field.sync(f64::from(every), window, cx);
            Some(
                row()
                    .child(
                        div()
                            .id("queue-every-label")
                            .child("Every")
                            .tooltip(widgets::tooltip(
                                "Runs again once this long has passed since it last ended, the next time a task ends.",
                            )),
                    )
                    .child(field.input(true).w(NUMBER_WIDTH).suffix(minutes_suffix())),
            )
        });
        let at_least = self.render_minutes(slot, Bound::AtLeast, window, cx);
        let at_most = self.render_minutes(slot, Bound::AtMost, window, cx);
        let settings = self.render_entry_form(slot, window, cx);
        let action = |what: EntryAction, label: &'static str, enabled: bool| {
            fields::small_button(
                (label, slot_key(slot)),
                label,
                enabled,
                cx.listener(move |app, _: &ClickEvent, _, cx| {
                    app.act_on_entry(slot, what);
                    cx.notify();
                }),
            )
        };
        Some(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(theme::LINE_GAP)
                .child(
                    row()
                        .child(widgets::strong(title))
                        .child(action(EntryAction::Duplicate, "Duplicate", room))
                        .child(action(EntryAction::Remove, "Remove", true))
                        .mb(px(8.0)),
                )
                .children(every)
                .child(goal)
                .child(at_least)
                .child(at_most)
                .child(div().mt(SECTION_GAP).child(settings)),
        )
    }

    fn render_entry_form(
        &mut self,
        slot: Slot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let app = cx.entity().downgrade();
        let Page { form, ui, .. } = &mut self.queue_page;
        let Some((_, script_id, form)) = form.as_mut().filter(|(shown, _, _)| *shown == slot)
        else {
            return div()
                .flex()
                .items_center()
                .gap(theme::ITEM_GAP)
                .child(Spinner::new())
                .child("Loading the script's settings…")
                .into_any_element();
        };
        let key = (slot, script_id.clone());
        if ui.form.as_ref().is_none_or(|(shown, _)| shown != &key) {
            let wanted = key.clone();
            let form_ui = crate::form::FormUi::new(move |cx, change| {
                app.update(cx, |app, cx| {
                    if let Some((shown, id, form)) = app.queue_page.form.as_mut()
                        && (*shown, id.as_str()) == (wanted.0, wanted.1.as_str())
                    {
                        change(form);
                    }
                    cx.notify();
                })
                .ok();
            });
            ui.form = Some((key, form_ui));
        }
        let Some((_, form_ui)) = ui.form.as_mut() else {
            return div().into_any_element();
        };
        let shown = form.render(form_ui, &self.layouts, &mut self.icons, window, cx);
        self.wake_for_icons();
        shown
    }

    fn render_queue_prompt(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.queue_page.prompt.as_ref()?;
        use crate::api::models::{credits_label, rate_label};
        let rows: Vec<[String; 3]> = prompt
            .rows
            .iter()
            .map(|(title, price, most)| {
                [
                    title.clone(),
                    rate_label(*price as f64),
                    most.map_or_else(|| "no limit".to_owned(), |m| credits_label(m as f64)),
                ]
            })
            .collect();
        let heads = ["Script", "Per hour", "At most"];
        let cell = |content: Div, stripe: bool| {
            div()
                .px(px(6.0))
                .py(px(2.0))
                .when(stripe, |this| this.bg(theme::BG_HL))
                .child(content)
        };
        let grid = rows.iter().enumerate().fold(
            heads.iter().fold(
                div().mt(theme::LINE_GAP).grid().grid_cols_max_content(3),
                |grid, head| grid.child(cell(widgets::strong(*head), false)),
            ),
            |grid, (i, row)| {
                row.iter().fold(grid, |grid, text| {
                    grid.child(cell(div().child(text.clone()), i % 2 == 1))
                })
            },
        );
        let unlimited =
            prompt.queue.repeat || prompt.rows.iter().any(|(_, p, m)| *p > 0 && m.is_none());
        let buttons = div()
            .flex()
            .gap(theme::ITEM_GAP)
            .child(widgets::button(
                "queue-prompt-start",
                "Start",
                true,
                cx.listener(|app, _: &ClickEvent, _, cx| {
                    app.answer_queue_prompt(true);
                    cx.notify();
                }),
            ))
            .child(widgets::button(
                "queue-prompt-cancel",
                "Cancel",
                true,
                cx.listener(|app, _: &ClickEvent, _, cx| {
                    app.answer_queue_prompt(false);
                    cx.notify();
                }),
            ));
        let body = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(theme::LINE_GAP)
            .p(px(8.0))
            .child(format!(
                "{} on client {}{}",
                prompt.queue.name,
                prompt.pid,
                if prompt.queue.repeat { ", repeating" } else { "" }
            ))
            .child(grid)
            .when(!prompt.proxy_lost.is_empty(), |this| {
                this.child(widgets::error(format!(
                    "{} run on an older client release that can't use proxies, so client {}'s connections skip its proxy and go out on your own IP while they run.",
                    prompt.proxy_lost.join(", "),
                    prompt.pid
                )))
            })
            .when(unlimited, |this| {
                this.child(widgets::weak(
                    "Tasks without a maximum time are billed for as long as they run.",
                ))
            })
            .when(!prompt.queue.routines.is_empty(), |this| {
                this.child(widgets::weak(
                    "A routine's At most is for one run, and it runs each time it is due.",
                ))
            })
            .child(widgets::weak("If a script's price or settings change, or a community script gets a new revision, the queue follows the option you picked."))
            .child(div().w_full().child(widgets::separator()))
            .child(buttons);
        Some(overlay("queue-prompt", "Start the queue?", body, window))
    }

    fn render_paste_prompt(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let paste = self.queue_page.paste.as_ref()?;
        let code = &paste.code;
        let mut parts = Vec::new();
        if code.queued.is_some() {
            parts.push("queued tasks");
        }
        if code.routines.is_some() {
            parts.push("routine tasks");
        }
        let answer = |id: &'static str, label: &'static str, replace: Option<bool>| {
            widgets::button(
                id,
                label,
                true,
                cx.listener(move |app, _: &ClickEvent, _, cx| {
                    app.answer_paste(replace);
                    cx.notify();
                }),
            )
        };
        let body = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(theme::LINE_GAP)
            .p(px(8.0))
            .child(format!("The code holds {}.", code.summary()))
            .children(paste.warnings.iter().map(|w| widgets::warning(w.clone())))
            .child(widgets::weak(format!(
                "Add puts its tasks after yours and keeps your options. Replace swaps your {} and their options for the code's.",
                parts.join(" and ")
            )))
            .when(!code.layouts.equipment.is_empty() || !code.layouts.inventory.is_empty() || !code.layouts.prayer.is_empty(), |this| {
                this.child(widgets::weak(
                    "Its layouts are added to yours; one whose name you already use for something else is added as <name> (shared).",
                ))
            })
            .child(div().w_full().child(widgets::separator()))
            .child(
                div()
                    .flex()
                    .gap(theme::ITEM_GAP)
                    .child(answer("queue-paste-add", "Add to the queue", Some(false)))
                    .child(answer("queue-paste-replace", "Replace", Some(true)))
                    .child(answer("queue-paste-cancel", "Cancel", None)),
            );
        Some(overlay(
            "queue-paste-prompt",
            "Paste the queue code?",
            body,
            window,
        ))
    }
}

fn overlay(id: &'static str, title: &'static str, body: Div, window: &Window) -> AnyElement {
    let width = PROMPT_WIDTH
        .min(window.viewport_size().width - px(32.0))
        .max(px(0.0));
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::alpha(gpui_kit::rgb(0x000000), 130.0 / 255.0))
        .occlude()
        .child(
            div()
                .flex()
                .flex_col()
                .max_w(width)
                .bg(theme::BG_FLOAT)
                .border_1()
                .border_color(theme::BORDER)
                .child(
                    div()
                        .px(px(8.0))
                        .py(theme::LINE_GAP)
                        .text_size(theme::heading())
                        .child(title),
                )
                .child(divider())
                .child(body),
        )
        .into_any_element()
}

#[cfg(test)]
fn queueable(title: &str, price: i64) -> StoreScript {
    StoreScript {
        queueable: true,
        ..super::store_page::fake_script(title, price)
    }
}

#[cfg(test)]
fn fake_manifest() -> Manifest {
    Manifest::parse(fake_manifest_value()).expect("a manifest")
}

#[cfg(test)]
fn fake_manifest_value() -> Value {
    serde_json::json!({
        "queueable": true,
        "goals": [
            { "id": "kills", "label": "Kills" },
            { "id": "trips", "label": "Trips" }
        ],
        "settings": {
            "title": "Bosses",
            "fields": [
                { "kind": "label", "text": "Fight", "heading": 2 },
                { "kind": "choice", "id": "boss", "label": "Boss", "options": ["Giant mole", "Kalphite queen"], "default": "Giant mole" },
                { "kind": "number", "id": "eat_at", "label": "Eat at % health", "min": 0, "max": 100, "integer": true, "default": 45 },
                { "kind": "check", "id": "hop", "label": "Hop worlds when a player is near", "default": true },
                { "kind": "text", "id": "note", "label": "Note", "default": "bank at the castle" }
            ]
        }
    })
}

#[cfg(test)]
fn fake_queue() -> queue::Queue {
    let manifest = fake_manifest();
    let entry = |id: &str, title: &str| Entry {
        spec_hash: spec_hash(&manifest),
        ..Entry::new(id.into(), title.into())
    };
    queue::Queue {
        name: "Evening".into(),
        entries: vec![
            Entry {
                goal: Some(Goal {
                    counter: "kills".into(),
                    target: 150.0,
                }),
                min_minutes: Some(30),
                max_minutes: Some(120),
                ..entry("bosses", "Bosses")
            },
            Entry {
                max_minutes: Some(90),
                ..entry("miner", "Miner")
            },
            entry("tempoross", "Tempoross"),
        ],
        routines: vec![Routine {
            entry: Entry {
                max_minutes: Some(10),
                ..entry("birdhouses", "Birdhouses")
            },
            every_minutes: 50,
        }],
        first_due: FirstDue::AfterInterval,
        routines_at_end: false,
        repeat: true,
        when_finished: WhenFinished::StayLoggedIn,
        on_change: OnChange::Skip,
    }
}

#[cfg(test)]
fn queue_page(app: &mut LoaderApp) {
    app.page = super::Page::Queue(4242);
    app.store.loaded = true;
    app.store.scripts = vec![
        queueable("Bosses", 400_000),
        queueable("Miner", 180_000),
        queueable("Tempoross", 0),
        queueable("Birdhouses", 60_000),
        super::store_page::fake_script("Not queueable", 0),
    ];
    app.targets = vec![super::store_page::fake_target(4242)];
    for id in ["bosses", "miner", "tempoross", "birdhouses"] {
        app.manifests.insert(id.into(), (4, fake_manifest()));
    }
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![
        ("queue-empty", |app| {
            queue_page(app);
            app.store.scripts.retain(|s| !s.queueable);
        }),
        ("queue-entries", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            app.queues.saved = vec![fake_queue()];
            app.queue_page.view = View::Task(Slot::Queued(0));
        }),
        ("queue-queued", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
        }),
        ("queue-routines", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            app.queue_page.view = View::Routines;
        }),
        ("queue-routine", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            app.queue_page.view = View::Task(Slot::Routine(0));
        }),
        ("queue-new-task", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            app.queue_page.view = View::NewTask(Kind::Routine);
        }),
        ("queue-drawer", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            app.queue_page.view = View::Task(Slot::Queued(1));
            app.queue_sidebar_open = true;
        }),
        ("queue-running", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            let mut runner = Runner::new(fake_queue(), 4242, HashMap::new());
            runner.index = 1;
            runner.pass = 2;
            runner.started = Instant::now() - std::time::Duration::from_secs(47 * 60);
            app.queue_runners.push(runner);
        }),
        ("queue-running-routine", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            let mut runner = Runner::new(fake_queue(), 4242, HashMap::new());
            runner.index = 1;
            runner.routine = Some(0);
            app.queue_runners.push(runner);
        }),
        ("queue-paste", |app| {
            queue_page(app);
            app.queues.current = fake_queue();
            let code = Code::of(&fake_queue(), Part::All, true, &Default::default());
            app.queue_page.paste = Some(Paste {
                code,
                warnings: vec![
                    "Bosses: check Note in its settings. The code didn't set them, or they no longer fit.".into(),
                    "You can't run Miner right now.".into(),
                ],
            });
        }),
        ("queue-prompt", |app| {
            queue_page(app);
            let queue = fake_queue();
            app.queues.current = queue.clone();
            app.queue_page.prompt = Some(Prompt {
                pid: 4242,
                proxy_lost: Vec::new(),
                rows: vec![
                    (
                        "Bosses".into(),
                        400_000,
                        queue.entries[0].most_cost(400_000),
                    ),
                    ("Miner".into(), 180_000, queue.entries[1].most_cost(180_000)),
                    ("Tempoross".into(), 0, None),
                    (
                        "Birdhouses, every 50 min".into(),
                        60_000,
                        queue.routines[0].entry.most_cost(60_000),
                    ),
                ],
                approved: HashMap::new(),
                queue,
            });
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(queueable: bool, community: bool) -> StoreScript {
        serde_json::from_value(serde_json::json!({
            "id": "s1", "url": "s1", "title": "Bosses", "revision": 3,
            "can_access": true, "queueable": queueable, "community": community
        }))
        .unwrap()
    }

    fn check(script: StoreScript, manifest: Value, price: i64) -> Check {
        Check {
            me: serde_json::from_value(serde_json::json!({
                "username": "u", "microcredits": 1_000_000, "min_balance_minutes": 10, "api_version": 3
            }))
            .unwrap(),
            scripts: vec![script],
            manifests: HashMap::from([(
                "s1".to_owned(),
                Ok(ScriptManifest { revision: 4, manifest }),
            )]),
            quotes: HashMap::from([(
                "s1".to_owned(),
                Ok(crate::api::models::Quote { price, rank: 0, fee: 0, required: 0, injector: Some(crate::update::VERSION.into()) }),
            )]),
            injectors: HashMap::new(),
            proxy_lost: Vec::new(),
        }
    }

    fn entry(manifest: &Value) -> Entry {
        let mut entry = Entry::new("s1".into(), "Bosses".into());
        entry.spec_hash = spec_hash(&Manifest::parse(manifest.clone()).unwrap());
        entry
    }

    #[test]
    fn a_queueable_script_with_unchanged_settings_is_ready_at_its_live_revision() {
        let manifest = serde_json::json!({ "queueable": true, "settings": { "fields": [{ "id": "a", "kind": "check" }] } });
        let ready = check(script(true, false), manifest.clone(), 500)
            .ready(&entry(&manifest), &Default::default())
            .unwrap();
        assert_eq!(ready.price, 500);
        assert_eq!(ready.script.revision, Some(4));
    }

    #[test]
    fn changes_since_the_entry_was_set_up_are_refused() {
        let manifest = serde_json::json!({ "queueable": true, "settings": { "fields": [{ "id": "a", "kind": "check" }] } });
        let old = entry(&serde_json::json!({ "queueable": true }));
        assert!(
            check(script(true, false), manifest.clone(), 0)
                .ready(&old, &Default::default())
                .unwrap_err()
                .contains("settings changed")
        );
        let not_queueable =
            serde_json::json!({ "settings": { "fields": [{ "id": "a", "kind": "check" }] } });
        assert!(
            check(script(true, false), not_queueable, 0)
                .ready(&entry(&manifest), &Default::default())
                .is_err()
        );
        assert!(
            check(script(false, false), manifest.clone(), 0)
                .ready(&entry(&manifest), &Default::default())
                .is_err()
        );
    }

    #[test]
    fn a_community_revision_runs_only_once_reviewed() {
        let manifest = serde_json::json!({ "queueable": true });
        let check = check(script(true, true), manifest.clone(), 0);
        let mut confirmed = crate::store::Confirmed::default();
        assert!(
            check
                .ready(&entry(&manifest), &confirmed)
                .unwrap_err()
                .contains("reviewed")
        );
        confirmed.confirm("s1", 4);
        assert!(check.ready(&entry(&manifest), &confirmed).is_ok());
    }

    #[test]
    fn a_dragged_entry_keeps_the_selection_on_the_same_entry() {
        assert_eq!(moved(0, 0, 2), 2);
        assert_eq!(moved(1, 0, 2), 0);
        assert_eq!(moved(2, 0, 2), 1);
        assert_eq!(moved(3, 0, 2), 3);
        assert_eq!(moved(0, 2, 0), 1);
        assert_eq!(moved(2, 2, 0), 0);
    }

    fn inspected() -> Inspected {
        Inspected {
            scripts: vec![script(true, false)],
            manifests: HashMap::from([(
                "s1".to_owned(),
                Ok(ScriptManifest {
                    revision: 4,
                    manifest: fake_manifest_value(),
                }),
            )]),
        }
    }

    #[test]
    fn pasted_settings_fit_the_current_script_and_say_what_to_check() {
        let mut entry = Entry::new("s1".into(), "Old title".into());
        entry
            .settings
            .insert("boss".into(), serde_json::json!("Zulrah"));
        entry
            .settings
            .insert("eat_at".into(), serde_json::json!(50));
        entry.settings.insert("gone".into(), serde_json::json!(1));
        entry.goal = Some(Goal {
            counter: "deaths".into(),
            target: 3.0,
        });
        let warnings = fit_entry(&mut entry, true, &inspected());
        assert_eq!(entry.title, "Bosses");
        assert_eq!(entry.settings["boss"], "Giant mole");
        assert_eq!(entry.settings["eat_at"], 50);
        assert!(!entry.settings.contains_key("gone"));
        assert_eq!(entry.spec_hash, spec_hash(&fake_manifest()));
        assert!(entry.goal.is_none());
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("Boss, Hop worlds when a player is near, Note"));
        assert!(warnings[1].contains("deaths"));
    }

    #[test]
    fn a_pasted_structure_takes_the_defaults_without_warnings() {
        let mut entry = Entry::new("s1".into(), "Bosses".into());
        assert!(fit_entry(&mut entry, false, &inspected()).is_empty());
        assert_eq!(entry.settings["eat_at"], 45);
        let mut missing = Entry::new("s2".into(), "Gone".into());
        let warnings = fit_entry(&mut missing, false, &inspected());
        assert!(warnings[0].contains("isn't available"));
    }

    #[test]
    fn a_script_gone_from_the_list_is_refused() {
        let manifest = serde_json::json!({ "queueable": true });
        let mut check = check(script(true, false), manifest.clone(), 0);
        check.scripts.clear();
        assert!(
            check
                .ready(&entry(&manifest), &Default::default())
                .unwrap_err()
                .contains("no longer available")
        );
    }
}
