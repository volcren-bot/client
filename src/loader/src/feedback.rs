use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};

use gpui_kit::component::Sizable;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::{
    App, AppContext, ClickEvent, Div, Entity, InteractiveElement, ParentElement, Pixels,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use injector::{GameState, Item};
use loader::backend::{self, Settings, Target};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::models::{RecentSession, Report, ReportKind, ReportTarget};
use crate::layouts::{EQUIPMENT_CONTAINER as EQUIPMENT, INVENTORY_CONTAINER as INVENTORY};
use crate::ui::{theme, widgets};

pub const KEEP: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_LOG_BYTES: usize = 256 * 1024;
const MAX_SETTINGS_BYTES: usize = 12 * 1024;
pub const MAX_DESCRIPTION_CHARS: usize = 2000;
pub const REFRESH_EVERY: Duration = Duration::from_secs(60);
const SCORABLE_AFTER: Duration = Duration::from_secs(59 * 60);
const REDACTED: &str = "[account]";
pub const CLIENT: &str = "client";

pub struct Versions {
    pub agent: Option<String>,
    pub gpu: Option<String>,
}

pub fn diagnostics(versions: &Versions, system: bool) -> Value {
    let mut map = Map::new();
    map.insert("loader".into(), json!(crate::update::VERSION));
    map.insert("protocol".into(), json!(injector::PROTOCOL_VERSION));
    map.insert("agent".into(), json!(versions.agent));
    map.insert(
        "platform".into(),
        json!(if cfg!(windows) { "native" } else { "wine" }),
    );
    if system {
        map.extend(system_info());
        map.insert("gpu".into(), json!(versions.gpu));
    }
    Value::Object(map)
}

pub fn system_info() -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("os".into(), json!(os_name()));
    map.insert("arch".into(), json!(std::env::consts::ARCH));
    if let Ok(cpus) = std::thread::available_parallelism() {
        map.insert("cpus".into(), json!(cpus.get()));
    }
    if let Some(cpu) = cpu_model() {
        map.insert("cpu".into(), json!(cpu));
    }
    if let Some(memory) = memory_gb() {
        map.insert("memory_gb".into(), json!(memory));
    }
    if let Some(wine) = wine_version() {
        map.insert("wine".into(), json!(wine));
    }
    map
}

fn os_name() -> String {
    if cfg!(target_os = "linux") {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let pretty = release
            .lines()
            .find_map(|line| line.strip_prefix("PRETTY_NAME="))
            .map(|name| name.trim_matches('"').to_owned());
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|k| k.trim().to_owned())
            .unwrap_or_default();
        return match pretty {
            Some(name) if !kernel.is_empty() => format!("{name} ({kernel})"),
            Some(name) => name,
            None if !kernel.is_empty() => format!("Linux {kernel}"),
            None => "Linux".to_owned(),
        };
    }
    if cfg!(windows)
        && let Some(version) = command_output("cmd", &["/c", "ver"])
    {
        return version;
    }
    std::env::consts::OS.to_owned()
}

fn cpu_model() -> Option<String> {
    if cfg!(target_os = "linux") {
        let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        return info
            .lines()
            .find(|line| line.starts_with("model name"))
            .and_then(|line| line.split_once(':'))
            .map(|(_, model)| model.trim().to_owned());
    }
    std::env::var("PROCESSOR_IDENTIFIER").ok()
}

fn memory_gb() -> Option<f64> {
    if cfg!(target_os = "linux") {
        let info = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb: f64 = info
            .lines()
            .find(|line| line.starts_with("MemTotal:"))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()?;
        return Some((kb / 1024.0 / 1024.0 * 10.0).round() / 10.0);
    }
    None
}

fn wine_version() -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    command_output("wine", &["--version"])
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

pub fn names_of(state: &GameState) -> Vec<String> {
    [&state.account_name, &state.player_name]
        .into_iter()
        .flatten()
        .map(|name| name.trim().to_owned())
        .filter(|name| name.len() >= 2)
        .collect()
}

pub fn scrub(text: &str, names: &[String]) -> String {
    let mut keys: Vec<Vec<char>> = names
        .iter()
        .map(|name| normal(name))
        .filter(|key| key.len() >= 2)
        .collect();
    keys.sort();
    keys.dedup();
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    if keys.is_empty() {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        match keys.iter().find_map(|key| matches_at(&chars, i, key)) {
            Some(len) => {
                out.push_str(REDACTED);
                i += len;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

fn normal(name: &str) -> Vec<char> {
    let mut key = Vec::new();
    for c in name.trim().chars() {
        if is_separator(c) {
            if key.last() != Some(&' ') {
                key.push(' ');
            }
        } else {
            key.extend(c.to_lowercase());
        }
    }
    key
}

fn is_separator(c: char) -> bool {
    c == ' ' || c == '_' || c == '-' || c == '\u{a0}'
}

fn matches_at(text: &[char], at: usize, key: &[char]) -> Option<usize> {
    let mut i = at;
    for &k in key {
        if k == ' ' {
            let start = i;
            while i < text.len() && is_separator(text[i]) {
                i += 1;
            }
            if i == start {
                return None;
            }
        } else {
            let c = *text.get(i)?;
            if !c.to_lowercase().eq(std::iter::once(k)) {
                return None;
            }
            i += 1;
        }
    }
    Some(i - at)
}

pub fn snapshot(
    state: &GameState,
    containers: &[(i32, Vec<Item>)],
    item_names: &HashMap<i32, String>,
) -> Value {
    let mut state = state.clone();
    state.account_name = None;
    state.player_name = None;
    let mut map = match serde_json::to_value(&state) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    if let Some(skills) = map.get_mut("skills").and_then(Value::as_array_mut) {
        for skill in skills.iter_mut().filter_map(Value::as_object_mut) {
            skill.remove("xp");
        }
    }
    let items = |id: i32| {
        containers
            .iter()
            .find(|(container, _)| *container == id)
            .map(|(_, items)| {
                items
                    .iter()
                    .filter(|item| item.id >= 0)
                    .map(|item| {
                        json!({
                            "slot": item.slot,
                            "id": item.id,
                            "name": item_names.get(&item.id),
                            "quantity": item.quantity,
                        })
                    })
                    .collect::<Vec<_>>()
            })
    };
    map.insert("inventory".into(), json!(items(INVENTORY)));
    map.insert("equipment".into(), json!(items(EQUIPMENT)));
    map.insert("taken_at".into(), json!(injector::files::unix_secs()));
    Value::Object(map)
}

pub fn read_snapshot(
    target: &Target,
    settings: &Settings,
    names: &mut Vec<String>,
) -> Option<Value> {
    let state = backend::state(target, settings).ok()?;
    names.extend(names_of(&state));
    let containers = backend::item_containers(target, settings).unwrap_or_default();
    let item_names = carried_item_names(target, settings, &containers);
    Some(snapshot(&state, &containers, &item_names))
}

fn carried_item_names(
    target: &Target,
    settings: &Settings,
    containers: &[(i32, Vec<Item>)],
) -> HashMap<i32, String> {
    let ids: Vec<i32> = containers
        .iter()
        .filter(|(container, _)| [INVENTORY, EQUIPMENT].contains(container))
        .flat_map(|(_, items)| items)
        .map(|item| item.id)
        .filter(|&id| id >= 0)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if ids.is_empty() {
        return HashMap::new();
    }
    let names = backend::item_names(target, settings, &ids).unwrap_or_default();
    ids.into_iter()
        .zip(names)
        .filter_map(|(id, name)| Some((id, name?)))
        .collect()
}

pub fn read_agent_log(targets: &[Target], settings: &Settings, names: &[String]) -> Option<String> {
    let mut lines = Vec::new();
    for target in targets {
        let Ok(page) = backend::agent_log(target, settings, 0) else {
            continue;
        };
        if targets.len() > 1 {
            lines.push(format!("Client {}:", target.client.pid));
        }
        lines.extend(page.lines);
    }
    Some(scrubbed_log(&lines, names)).filter(|log| !log.is_empty())
}

pub fn scrubbed_log(log: &[String], names: &[String]) -> String {
    scrub(&tail(log, MAX_LOG_BYTES), names)
}

fn tail(lines: &[String], max_bytes: usize) -> String {
    let mut kept = Vec::new();
    let mut size = 0;
    for line in lines.iter().rev() {
        let add = line.len() + usize::from(!kept.is_empty());
        if size + add > max_bytes {
            break;
        }
        size += add;
        kept.push(line.as_str());
    }
    kept.reverse();
    kept.join("\n")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub session_id: String,
    pub title: String,
    pub log: String,
    #[serde(default)]
    pub agent_log: Option<String>,
    pub snapshot: Option<Value>,
    #[serde(default)]
    pub settings: Option<Value>,
    pub ended_at: u64,
}

fn runs_dir() -> Option<PathBuf> {
    crate::paths::project_dirs().map(|dirs| dirs.data_dir().join("runs"))
}

fn record_path(dir: &Path, session_id: &str) -> Option<PathBuf> {
    crate::session::safe_id(session_id).map(|id| dir.join(format!("{id}.bin")))
}

pub fn store_record(record: &Record) -> Result<(), String> {
    let dir = runs_dir().ok_or("no data folder on this system")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    prune_in(&dir);
    let path = record_path(&dir, &record.session_id).ok_or("malformed session id")?;
    let key = crate::accounts::create_key()?;
    let plain = serde_json::to_vec(record).map_err(|e| e.to_string())?;
    let sealed = crate::accounts::seal(&key, &plain)?;
    injector::files::write_atomic(&path, &sealed)
}

pub fn load_record(session_id: &str) -> Option<Record> {
    let path = record_path(&runs_dir()?, session_id)?;
    let sealed = std::fs::read(path).ok()?;
    let key = crate::accounts::existing_key().ok()??;
    let plain = crate::accounts::open(&key, &sealed)?;
    serde_json::from_slice(&plain).ok()
}

pub fn prune() {
    if let Some(dir) = runs_dir() {
        prune_in(&dir);
    }
}

fn prune_in(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > KEEP);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[derive(Default)]
pub struct Draft {
    pub target: ReportTarget,
    pub description: String,
    pub sending: bool,
    pub message: Option<Result<String, String>>,
}

#[derive(Default)]
pub struct Rating {
    pub pending: Option<u8>,
    pub message: Option<Result<String, String>>,
}

#[derive(Default)]
pub struct Page {
    pub sessions: Vec<RecentSession>,
    pub loading: bool,
    pub error: Option<String>,
    pub fetched_at: Option<Instant>,
    pub drafts: HashMap<(ReportKind, String), Draft>,
    pub ratings: HashMap<String, Rating>,
}

pub enum Action {
    Refresh,
    Score {
        session_id: String,
        score: u8,
    },
    Report {
        session_id: String,
        kind: ReportKind,
        target: ReportTarget,
        description: String,
    },
    ReportClient {
        kind: ReportKind,
        description: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    No,
    Yes,
    Answered,
}

pub fn sent(session: &RecentSession, kind: ReportKind) -> Sent {
    let (reported, answered) = match kind {
        ReportKind::Bug => (session.bug_reported, session.bug_answered),
        ReportKind::Feature => (session.feature_requested, session.feature_answered),
    };
    match (reported, answered) {
        (false, _) => Sent::No,
        (true, false) => Sent::Yes,
        (true, true) => Sent::Answered,
    }
}

impl Page {
    pub fn stale(&self, now: Instant) -> bool {
        !self.loading
            && self
                .fetched_at
                .is_none_or(|at| now.duration_since(at) >= REFRESH_EVERY)
    }

    pub fn finish(&mut self, result: Result<Vec<RecentSession>, String>, now: Instant) {
        self.loading = false;
        self.fetched_at = Some(now);
        match result {
            Ok(sessions) => {
                self.sessions = sessions;
                self.error = None;
                let sessions = &self.sessions;
                let known =
                    |id: &String| id == CLIENT || sessions.iter().any(|s| s.session_id == *id);
                self.drafts.retain(|(_, id), _| known(id));
                self.ratings.retain(|id, _| known(id));
            }
            Err(error) => self.error = Some(error),
        }
    }

    pub fn draft(&mut self, kind: ReportKind, session_id: &str) -> &mut Draft {
        self.drafts
            .entry((kind, session_id.to_owned()))
            .or_default()
    }

    pub fn rating(&mut self, session_id: &str) -> &mut Rating {
        self.ratings.entry(session_id.to_owned()).or_default()
    }

    pub fn scored(&mut self, session_id: &str, result: Result<u8, String>) {
        let script = self
            .sessions
            .iter()
            .find(|s| s.session_id == session_id)
            .map(|s| s.script_id.clone());
        let rating = self.rating(session_id);
        rating.pending = None;
        match result {
            Ok(score) => {
                rating.message = Some(Ok(format!("Rated {score}/10.")));
                if let Some(script) = script {
                    for session in self.sessions.iter_mut().filter(|s| s.script_id == script) {
                        session.score = Some(score);
                    }
                }
            }
            Err(error) => rating.message = Some(Err(error)),
        }
    }

    pub fn reported(&mut self, session_id: &str, kind: ReportKind, result: Result<(), String>) {
        let session = self
            .sessions
            .iter_mut()
            .find(|s| s.session_id == session_id);
        let replaced = session.as_ref().is_some_and(|s| sent(s, kind) != Sent::No);
        if result.is_ok()
            && let Some(session) = session
        {
            match kind {
                ReportKind::Bug => session.bug_reported = true,
                ReportKind::Feature => session.feature_requested = true,
            }
        }
        let draft = self.draft(kind, session_id);
        draft.sending = false;
        match result {
            Ok(()) => {
                draft.description.clear();
                draft.message = Some(Ok(if replaced {
                    "Report updated. Thank you!"
                } else {
                    "Report sent. Thank you!"
                }
                .to_owned()));
            }
            Err(error) => draft.message = Some(Err(error)),
        }
    }

    pub fn rate(&mut self, session_id: &str, score: u8) -> Option<Action> {
        let session = self.sessions.iter().find(|s| s.session_id == session_id)?;
        let (saved, scorable) = (session.score, session.scorable);
        let rating = self.rating(session_id);
        if !scorable || rating.pending.is_some() || saved == Some(score) {
            return None;
        }
        rating.pending = Some(score);
        rating.message = None;
        Some(Action::Score {
            session_id: session_id.to_owned(),
            score,
        })
    }

    pub fn click(&mut self, kind: ReportKind, session_id: &str, click: Click) -> Option<Action> {
        let draft = self.draft(kind, session_id);
        match click {
            Click::Target(target) => {
                draft.target = target;
                None
            }
            Click::Send => {
                let description = draft.description.trim().to_owned();
                let needs_description = kind == ReportKind::Feature || session_id == CLIENT;
                if draft.sending || (needs_description && description.is_empty()) {
                    return None;
                }
                draft.sending = true;
                draft.message = None;
                Some(if session_id == CLIENT {
                    Action::ReportClient { kind, description }
                } else {
                    Action::Report {
                        session_id: session_id.to_owned(),
                        kind,
                        target: draft.target,
                        description,
                    }
                })
            }
        }
    }

    pub fn render_reports(
        &self,
        kind: ReportKind,
        include_system: Option<Checkbox>,
        running: &[String],
        descriptions: &HashMap<(ReportKind, String), Entity<TextareaState>>,
        on_refresh: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_click: impl Fn(&str) -> OnClick,
    ) -> Div {
        let empty = Draft::default();
        let draft = |id: &str| self.drafts.get(&(kind, id.to_owned())).unwrap_or(&empty);
        let form = |id: &str, run_sent: Option<Sent>| {
            descriptions.get(&(kind, id.to_owned())).map(|description| {
                report_form(id, kind, draft(id), description, &on_click(id), run_sent)
            })
        };
        let client = form(CLIENT, None).map(|form| {
            entry_card("Client", ["loader, injector and agent".to_owned()]).child(form)
        });
        let cards = self.sessions.iter().filter_map(|session| {
            let id = &session.session_id;
            let form = form(id, Some(sent(session, kind)))?;
            Some(session_card(session, running.contains(id)).child(form))
        });
        let (intro, note) = match kind {
            ReportKind::Bug => (
                "Report bugs in the client or in the scripts you ran in the last 24 hours.",
                "Account names are removed from the logs and game state, don't put them in the descriptions either.\nYour discord username is included.",
            ),
            ReportKind::Feature => (
                "Request features for the client or for the scripts you ran in the last 24 hours.",
                "Your discord username is included.",
            ),
        };
        self.layout(intro, on_refresh)
            .child(widgets::weak(note))
            .when(kind == ReportKind::Feature, |this| {
                this.child(widgets::error(
                    "Feature requests don't include any logs nor diagnostics, make sure what you want isn't a bug report.",
                ))
            })
            .children(include_system)
            .children(client)
            .children(self.status())
            .children(cards)
    }

    pub fn render_ratings(
        &self,
        running: &[String],
        on_refresh: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_rate: impl Fn(&str) -> OnRate,
    ) -> Div {
        let empty = Rating::default();
        let cards = self.sessions.iter().map(|session| {
            let id = &session.session_id;
            session_card(session, running.contains(id)).child(rating_ui(
                session,
                self.ratings.get(id).unwrap_or(&empty),
                on_rate(id),
            ))
        });
        self.layout("Rate the scripts you ran in the last 24 hours.", on_refresh)
            .children(self.status())
            .children(cards)
    }

    pub fn wants_scorable(&self, session_id: &str, run_time: Duration, now: Instant) -> bool {
        run_time >= SCORABLE_AFTER && self.scorable(session_id).is_none() && self.stale(now)
    }

    fn scorable(&self, session_id: &str) -> Option<&RecentSession> {
        self.sessions
            .iter()
            .find(|s| s.session_id == session_id && s.scorable)
    }

    pub fn render_run_rating(&self, session_id: &str, on_rate: OnRate) -> Option<Stateful<Div>> {
        let empty = Rating::default();
        self.scorable(session_id).map(|session| {
            rating_ui(
                session,
                self.ratings.get(session_id).unwrap_or(&empty),
                on_rate,
            )
        })
    }

    fn layout(
        &self,
        intro: &'static str,
        on_refresh: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(theme::ITEM_GAP)
                    .gap_y(theme::LINE_GAP)
                    .child(widgets::weak(intro))
                    .child(widgets::button(
                        "feedback-refresh",
                        "Refresh",
                        !self.loading,
                        on_refresh,
                    )),
            )
            .when_some(self.error.clone(), |this, error| {
                this.child(widgets::error(error))
            })
    }

    fn status(&self) -> Option<Div> {
        if self.loading && self.sessions.is_empty() {
            Some(div().child("Loading your sessions…"))
        } else if self.sessions.is_empty() {
            Some(widgets::weak(
                "No sessions in the last 24 hours. Run a script from a client's scripts page first.",
            ))
        } else {
            None
        }
    }
}

pub enum Click {
    Target(ReportTarget),
    Send,
}

pub type OnClick = Rc<dyn Fn(Click, &mut Window, &mut App)>;
pub type OnRate = Rc<dyn Fn(u8, &mut Window, &mut App)>;

const SCORE_WIDTH: Pixels = px(28.0);
const REPORT_ROWS: (usize, usize) = (3, 12);

pub fn description_input(window: &mut Window, cx: &mut App) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(REPORT_ROWS.0, REPORT_ROWS.1)
            .placeholder(
                "What went wrong, or what would you like? Where were you, what was it doing, what did you expect?",
            )
    })
}

pub fn limit_description(text: &str) -> Option<String> {
    (text.chars().count() > MAX_DESCRIPTION_CHARS)
        .then(|| text.chars().take(MAX_DESCRIPTION_CHARS).collect())
}

fn when(session: &RecentSession, running: bool) -> String {
    let started = short_time(&session.started_at);
    match (&session.ended_at, running) {
        (_, true) => format!("started {started} UTC, running"),
        (None, false) => format!("started {started} UTC"),
        (Some(ended), false) => format!("started {started}, ended {} UTC", short_time(ended)),
    }
}

pub fn short_time(iso: &str) -> String {
    let mut text: String = iso.chars().take(16).collect();
    if let Some(t) = text.find('T') {
        text.replace_range(t..=t, " ");
    }
    text
}

fn entry_card(title: impl Into<SharedString>, details: impl IntoIterator<Item = String>) -> Div {
    widgets::card()
        .w_full()
        .mt(px(8.0))
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(theme::ITEM_GAP)
                .gap_y(theme::LINE_GAP)
                .child(widgets::strong(title))
                .children(details.into_iter().map(widgets::weak)),
        )
}

fn session_card(session: &RecentSession, running: bool) -> Div {
    entry_card(
        session.title.clone(),
        [
            format!("revision {}", session.revision),
            when(session, running),
        ],
    )
}

fn rating_ui(session: &RecentSession, rating: &Rating, on_rate: OnRate) -> Stateful<Div> {
    let current = rating.pending.or(session.score);
    let rating_open = session.scorable && rating.pending.is_none();
    let scores = (1..=10u8).map(|score| {
        let on_rate = on_rate.clone();
        widgets::button(("score", usize::from(score)), score.to_string(), rating_open, move |_, window, cx| {
            on_rate(score, window, cx)
        })
        .min_w(SCORE_WIDTH)
        .justify_center()
        .when(current == Some(score), |this| this.bg(theme::SEL))
        .when(rating_open, |this| {
            this.tooltip(widgets::tooltip(
                "1 is the worst, 10 the best. Only the author and moderators see ratings, and not who gave them.",
            ))
        })
    });
    div()
        .id(SharedString::from(session.session_id.clone()))
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(theme::ITEM_GAP)
                .gap_y(theme::LINE_GAP)
                .child("Your rating:")
                .children(scores)
                .map(|this| match (session.scorable, session.score) {
                    (false, _) => this.child(widgets::weak(
                        "(a run can rate the script once it has gone an hour)",
                    )),
                    (true, Some(_)) if rating_open => this.child(widgets::weak(
                        "(one rating per script: rating again replaces it)",
                    )),
                    _ => this,
                }),
        )
        .children(message(&rating.message))
}

fn message(message: &Option<Result<String, String>>) -> Option<Div> {
    message.as_ref().map(|message| match message {
        Ok(text) => div().text_color(theme::GREEN).child(text.clone()),
        Err(text) => widgets::error(text.clone()),
    })
}

fn choices<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(T, &'static str)],
    current: T,
    enabled: bool,
    on_click: &OnClick,
    click: fn(T) -> Click,
) -> Div {
    widgets::button_group(false)
        .self_start()
        .children(options.iter().enumerate().map(|(i, &(value, label))| {
            let on_click = on_click.clone();
            widgets::button((id, i), label, enabled, move |_, window, cx| {
                on_click(click(value), window, cx)
            })
            .when(value == current, |this| this.bg(theme::SEL))
        }))
}

fn audience(target: ReportTarget) -> &'static str {
    match target {
        ReportTarget::Script => "the script's author and testers",
        ReportTarget::Sdk => "testers and moderators",
    }
}

fn resend_warning(sent: Sent, bug: bool) -> Option<&'static str> {
    match (sent, bug) {
        (Sent::No, _) => None,
        (Sent::Yes, true) => Some(
            "You already sent a bug report from this run. Sending again replaces it: describe the whole problem, not only what's new.",
        ),
        (Sent::Yes, false) => Some(
            "You already requested a feature from this run. Sending again replaces that request.",
        ),
        (Sent::Answered, true) => Some(
            "You already sent a bug report from this run and it has replies on the website. Sending again adds your text to its conversation and replaces its logs.",
        ),
        (Sent::Answered, false) => Some(
            "You already requested a feature from this run and it has replies on the website. Sending again adds your text to its conversation.",
        ),
    }
}

fn report_form(
    id: &str,
    kind: ReportKind,
    draft: &Draft,
    description: &Entity<TextareaState>,
    on_click: &OnClick,
    run_sent: Option<Sent>,
) -> Stateful<Div> {
    let run = run_sent.is_some();
    let bug = kind == ReportKind::Bug;
    let send = on_click.clone();
    let enabled = !draft.sending;
    let can_send = enabled && ((run && bug) || !draft.description.trim().is_empty());
    let note = match (run, bug) {
        (true, true) => format!("Goes to {} with this run's log and game state.", audience(draft.target)),
        (true, false) => format!("Goes to {}.", audience(draft.target)),
        (false, true) => "For the loader, injector or agent when no run is involved, such as an injection that failed.\nGoes to testers and moderators with the loader's log.".to_owned(),
        (false, false) => "For the loader, injector or agent.\nGoes to testers and moderators.".to_owned(),
    };
    div()
        .id(SharedString::from(id.to_owned()))
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
        .when(run, |this| {
            this.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(theme::ITEM_GAP)
                    .gap_y(theme::LINE_GAP)
                    .child("About:")
                    .child(choices(
                        "report-target",
                        &[(ReportTarget::Script, "This script"), (ReportTarget::Sdk, "SDK")],
                        draft.target,
                        enabled,
                        on_click,
                        Click::Target,
                    )),
            )
        })
        .children(run_sent.and_then(|sent| resend_warning(sent, bug)).map(widgets::warning))
        .child(widgets::weak(note))
        .when(bug && !run, |this| {
            this.child(widgets::error(
                "If you make a client report that is really about a script it will be rejected as it won't include any of the needed logs.",
            ))
        })
        .child(Textarea::new(description).small().w_full().disabled(draft.sending))
        .child(
            widgets::button(
                "send-report",
                match (draft.sending, bug) {
                    (true, _) => "Sending…",
                    (false, true) => "Send report",
                    (false, false) => "Send request",
                },
                can_send,
                move |_, window, cx| send(Click::Send, window, cx),
            )
            .self_start(),
        )
        .children(message(&draft.message))
}

pub fn include_system_box(
    checked: bool,
    on_click: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Checkbox {
    Checkbox::new("include-system")
        .label("Include system info")
        .checked(checked)
        .tooltip("OS, Wine, CPU, memory and GPU. The loader, lib and agent versions always go with a bug report.")
        .on_click(on_click)
}

pub fn scrubbed_settings(values: Option<&Value>, names: &[String]) -> Option<Value> {
    fn scrub_strings(value: &Value, names: &[String]) -> Value {
        match value {
            Value::String(text) => Value::String(scrub(text, names)),
            Value::Array(items) => items.iter().map(|v| scrub_strings(v, names)).collect(),
            Value::Object(map) => map
                .iter()
                .map(|(key, v)| (key.clone(), scrub_strings(v, names)))
                .collect(),
            other => other.clone(),
        }
    }
    let values = values.filter(|v| v.as_object().is_some_and(|map| !map.is_empty()))?;
    let scrubbed = scrub_strings(values, names);
    let bytes = serde_json::to_vec(&scrubbed).map_or(usize::MAX, |json| json.len());
    (bytes <= MAX_SETTINGS_BYTES).then_some(scrubbed)
}

pub fn report(
    target: Option<ReportTarget>,
    description: String,
    log: &[String],
    names: &[String],
    snapshot: Option<Value>,
    settings: Option<&Value>,
    diagnostics: Option<Value>,
) -> Report {
    Report {
        kind: ReportKind::Bug,
        target,
        description,
        log: Some(scrubbed_log(log, names)).filter(|log| !log.is_empty()),
        agent_log: None,
        snapshot,
        diagnostics,
        settings: scrubbed_settings(settings, names),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, script: &str, score: Option<u8>) -> RecentSession {
        RecentSession {
            session_id: id.into(),
            script_id: script.into(),
            title: "S".into(),
            url: "s".into(),
            revision: 1,
            started_at: "2026-11-04T21:10:33.123+00:00".into(),
            ended_at: None,
            score,
            scorable: true,
            bug_reported: false,
            feature_requested: false,
            bug_answered: false,
            feature_answered: false,
        }
    }

    #[test]
    fn the_resend_warning_says_whether_the_report_is_replaced_or_added_to() {
        let mut session = session("a", "s", None);
        assert_eq!(sent(&session, ReportKind::Bug), Sent::No);
        assert_eq!(resend_warning(Sent::No, true), None);
        session.bug_reported = true;
        assert_eq!(sent(&session, ReportKind::Bug), Sent::Yes);
        assert_eq!(sent(&session, ReportKind::Feature), Sent::No);
        session.bug_answered = true;
        assert_eq!(sent(&session, ReportKind::Bug), Sent::Answered);
        for bug in [true, false] {
            assert!(resend_warning(Sent::Yes, bug).unwrap().contains("replaces"));
            assert!(
                resend_warning(Sent::Answered, bug)
                    .unwrap()
                    .contains("conversation")
            );
        }
    }

    #[test]
    fn scrub_takes_names_out_however_they_are_spelled() {
        let names = vec!["Zezima_Jr".to_owned(), "zezima jr".to_owned()];
        assert_eq!(
            scrub("Logged in as Zezima Jr", &names),
            "Logged in as [account]"
        );
        assert_eq!(
            scrub("name=zezima_jr; ZEZIMA-JR!", &names),
            "name=[account]; [account]!"
        );
        assert_eq!(scrub("zezimajr stays", &names), "zezimajr stays");
        assert_eq!(scrub("untouched", &[]), "untouched");
    }

    #[test]
    fn scrub_ignores_names_too_short_to_mean_anything() {
        assert_eq!(scrub("a b c", &["a".to_owned()]), "a b c");
    }

    #[test]
    fn snapshot_drops_the_account_names_and_xp_and_adds_the_containers_with_item_names() {
        let state = GameState {
            account_name: Some("zezima".into()),
            player_name: Some("Zezima".into()),
            run_energy: Some(57),
            skills: Some(vec![decode::Skill {
                name: "Attack".into(),
                level: 70,
                real_level: 72,
                xp: 1_000_000,
            }]),
            ..Default::default()
        };
        let containers = vec![
            (
                INVENTORY,
                vec![
                    Item {
                        slot: 0,
                        id: 995,
                        quantity: 100,
                    },
                    Item {
                        slot: 1,
                        id: -1,
                        quantity: 0,
                    },
                ],
            ),
            (
                EQUIPMENT,
                vec![Item {
                    slot: 3,
                    id: 1333,
                    quantity: 1,
                }],
            ),
        ];
        let item_names = HashMap::from([(995, "Coins".to_owned())]);
        let value = snapshot(&state, &containers, &item_names);
        assert!(value.get("account_name").is_none_or(Value::is_null));
        assert!(value.get("player_name").is_none_or(Value::is_null));
        assert_eq!(value["run_energy"], 57);
        assert_eq!(
            value["skills"],
            json!([{ "name": "Attack", "level": 70, "real_level": 72 }])
        );
        assert_eq!(
            value["inventory"],
            json!([{ "slot": 0, "id": 995, "name": "Coins", "quantity": 100 }])
        );
        assert_eq!(
            value["equipment"],
            json!([{ "slot": 3, "id": 1333, "name": null, "quantity": 1 }])
        );
        assert!(snapshot(&state, &[], &item_names)["inventory"].is_null());
    }

    #[test]
    fn tail_keeps_whole_lines_from_the_end() {
        let lines: Vec<String> = ["one", "two", "three"].map(str::to_owned).to_vec();
        assert_eq!(tail(&lines, 100), "one\ntwo\nthree");
        assert_eq!(tail(&lines, 9), "two\nthree");
        assert_eq!(tail(&lines, 5), "three");
        assert_eq!(tail(&lines, 2), "");
    }

    #[test]
    fn report_scrubs_the_log_and_leaves_an_empty_one_out() {
        let log = vec!["hello zezima".to_owned()];
        let names = vec!["zezima".to_owned()];
        let settings = json!({ "mule": "Zezima" });
        let report = report(None, "d".into(), &log, &names, None, Some(&settings), None);
        assert_eq!(report.log.as_deref(), Some("hello [account]"));
        assert_eq!(report.settings, Some(json!({ "mule": "[account]" })));
        assert_eq!(
            super::report(None, "d".into(), &[], &names, None, None, None).log,
            None
        );
    }

    #[test]
    fn diagnostics_always_carry_versions_and_system_info_only_when_asked() {
        let versions = Versions {
            agent: Some("abc".into()),
            gpu: Some("Mesa".into()),
        };
        let bare = diagnostics(&versions, false);
        assert_eq!(bare["loader"], crate::update::VERSION);
        assert_eq!(bare["agent"], "abc");
        assert!(bare.get("os").is_none());
        let full = diagnostics(&versions, true);
        assert!(full["os"].is_string());
        assert_eq!(full["gpu"], "Mesa");
    }

    #[test]
    fn short_time_cuts_the_iso_stamp_to_the_minute() {
        assert_eq!(
            short_time("2026-11-04T21:10:33.123+00:00"),
            "2026-11-04 21:10"
        );
        assert_eq!(short_time("odd"), "odd");
    }

    #[test]
    fn a_rating_shows_on_every_session_of_the_script() {
        let mut page = Page::default();
        page.finish(
            Ok(vec![
                session("a", "x", None),
                session("b", "x", None),
                session("c", "y", None),
            ]),
            Instant::now(),
        );
        page.rating("a").pending = Some(7);
        page.scored("a", Ok(7));
        assert_eq!(
            page.sessions.iter().map(|s| s.score).collect::<Vec<_>>(),
            [Some(7), Some(7), None]
        );
        assert!(page.rating("a").pending.is_none());
        page.rating("c").pending = Some(3);
        page.scored("c", Err("nope".into()));
        assert_eq!(page.sessions[2].score, None);
        assert!(matches!(page.rating("c").message, Some(Err(_))));
    }

    #[test]
    fn a_sent_report_clears_the_draft_and_marks_the_run() {
        let mut page = Page::default();
        page.finish(Ok(vec![session("a", "x", None)]), Instant::now());
        let draft = page.draft(ReportKind::Bug, "a");
        draft.description = "bug".into();
        draft.sending = true;
        page.reported("a", ReportKind::Bug, Ok(()));
        assert!(page.sessions[0].bug_reported);
        assert!(!page.sessions[0].feature_requested);
        let draft = page.draft(ReportKind::Bug, "a");
        assert_eq!(draft.description, "");
        assert!(!draft.sending);
        assert_eq!(draft.message, Some(Ok("Report sent. Thank you!".into())));
        draft.sending = true;
        page.reported("a", ReportKind::Bug, Ok(()));
        assert_eq!(
            page.draft(ReportKind::Bug, "a").message,
            Some(Ok("Report updated. Thank you!".into()))
        );
    }

    #[test]
    fn a_run_under_an_hour_cannot_be_rated() {
        let mut page = Page::default();
        let mut short = session("a", "x", None);
        short.scorable = false;
        page.finish(Ok(vec![short]), Instant::now());
        assert!(page.rate("a", 10).is_none());
        assert!(page.rating("a").pending.is_none());
    }

    #[test]
    fn a_run_asks_whether_it_can_be_rated_from_its_sixtieth_minute_until_it_can() {
        let mut page = Page::default();
        let now = Instant::now();
        assert!(!page.wants_scorable("a", SCORABLE_AFTER - Duration::from_secs(1), now));
        assert!(page.wants_scorable("a", SCORABLE_AFTER, now));
        let mut short = session("a", "x", None);
        short.scorable = false;
        page.finish(Ok(vec![short]), now);
        assert!(!page.wants_scorable("a", SCORABLE_AFTER, now));
        assert!(page.wants_scorable("a", SCORABLE_AFTER, now + REFRESH_EVERY));
        page.finish(Ok(vec![session("a", "x", None)]), now);
        assert!(!page.wants_scorable("a", SCORABLE_AFTER, now + REFRESH_EVERY));
    }

    #[test]
    fn a_rating_and_a_report_go_out_once() {
        let mut page = Page::default();
        page.finish(Ok(vec![session("a", "x", Some(5))]), Instant::now());
        assert!(page.rate("a", 5).is_none());
        assert!(matches!(
            page.rate("a", 7),
            Some(Action::Score { score: 7, .. })
        ));
        assert!(page.rate("a", 8).is_none());
        page.draft(ReportKind::Bug, "a").description = "  bug \n".into();
        assert!(matches!(
            page.click(ReportKind::Bug, "a", Click::Send),
            Some(Action::Report { description, kind: ReportKind::Bug, target: ReportTarget::Script, .. }) if description == "bug"
        ));
        assert!(page.click(ReportKind::Bug, "a", Click::Send).is_none());
    }

    #[test]
    fn bug_and_feature_drafts_of_a_run_stay_apart() {
        let mut page = Page::default();
        page.finish(Ok(vec![session("a", "x", None)]), Instant::now());
        page.click(ReportKind::Feature, "a", Click::Target(ReportTarget::Sdk));
        assert!(
            page.click(ReportKind::Feature, "a", Click::Send).is_none(),
            "a feature request needs a description"
        );
        page.draft(ReportKind::Feature, "a").description = "a pathing helper".into();
        assert!(matches!(
            page.click(ReportKind::Feature, "a", Click::Send),
            Some(Action::Report {
                kind: ReportKind::Feature,
                target: ReportTarget::Sdk,
                ..
            })
        ));
        assert_eq!(
            page.draft(ReportKind::Bug, "a").target,
            ReportTarget::Script
        );
        assert!(!page.draft(ReportKind::Bug, "a").sending);
        page.reported("a", ReportKind::Feature, Ok(()));
        assert!(page.sessions[0].feature_requested);
        assert!(!page.sessions[0].bug_reported);
    }

    #[test]
    fn a_client_report_needs_a_description_and_no_run() {
        let mut page = Page::default();
        assert!(page.click(ReportKind::Bug, CLIENT, Click::Send).is_none());
        page.draft(ReportKind::Bug, CLIENT).description = "injection fails".into();
        assert!(matches!(
            page.click(ReportKind::Bug, CLIENT, Click::Send),
            Some(Action::ReportClient { kind: ReportKind::Bug, description }) if description == "injection fails"
        ));
        page.reported(CLIENT, ReportKind::Bug, Ok(()));
        assert_eq!(page.draft(ReportKind::Bug, CLIENT).description, "");
        page.draft(ReportKind::Feature, CLIENT).description = "reload button".into();
        page.finish(Ok(vec![session("a", "x", None)]), Instant::now());
        assert!(
            page.drafts
                .contains_key(&(ReportKind::Feature, CLIENT.to_owned())),
            "a refresh keeps the client drafts"
        );
    }

    #[test]
    fn a_description_is_cut_to_the_limit() {
        assert_eq!(limit_description("short"), None);
        let long = "é".repeat(MAX_DESCRIPTION_CHARS + 5);
        assert_eq!(
            limit_description(&long).map(|text| text.chars().count()),
            Some(MAX_DESCRIPTION_CHARS)
        );
    }

    #[test]
    fn the_list_goes_stale_after_a_minute() {
        let mut page = Page::default();
        let now = Instant::now();
        assert!(page.stale(now));
        page.loading = true;
        assert!(!page.stale(now));
        page.finish(Ok(Vec::new()), now);
        assert!(!page.stale(now));
        assert!(page.stale(now + REFRESH_EVERY));
    }

    #[test]
    fn records_survive_a_round_trip_through_json() {
        let record = Record {
            session_id: "s".into(),
            title: "t".into(),
            log: "l".into(),
            agent_log: Some("a".into()),
            snapshot: Some(json!({ "a": 1 })),
            settings: Some(json!({ "food": "Shark" })),
            ended_at: 5,
        };
        let text = serde_json::to_vec(&record).unwrap();
        assert_eq!(serde_json::from_slice::<Record>(&text).unwrap(), record);
        let older: Record = serde_json::from_str(
            r#"{"session_id":"s","title":"t","log":"l","snapshot":null,"ended_at":5}"#,
        )
        .unwrap();
        assert_eq!(older.settings, None);
    }

    #[test]
    fn settings_are_scrubbed_and_left_out_when_empty_or_too_large() {
        let names = vec!["Zezima".to_owned()];
        assert_eq!(
            scrubbed_settings(
                Some(&json!({ "mule": "zezima", "foods": ["Shark", "Zezima"], "eat_at": 50 })),
                &names
            ),
            Some(json!({ "mule": "[account]", "foods": ["Shark", "[account]"], "eat_at": 50 }))
        );
        assert_eq!(scrubbed_settings(Some(&json!({})), &names), None);
        assert_eq!(scrubbed_settings(Some(&json!("text")), &names), None);
        assert_eq!(scrubbed_settings(None, &names), None);
        let large = json!({ "notes": "x".repeat(MAX_SETTINGS_BYTES) });
        assert_eq!(scrubbed_settings(Some(&large), &names), None);
    }

    #[test]
    fn a_record_file_needs_a_well_formed_session_id() {
        let dir = Path::new("/x");
        assert!(record_path(dir, "../etc/passwd").is_none());
        assert_eq!(
            record_path(dir, "0f7f8a2e-5b1b-4f6d-9c2a-1d2e3f4a5b6c"),
            Some(dir.join("0f7f8a2e-5b1b-4f6d-9c2a-1d2e3f4a5b6c.bin"))
        );
    }
}
