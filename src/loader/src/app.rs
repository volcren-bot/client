use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, ClipboardItem, Context, Div, ElementId, FocusHandle,
    FontWeight, ImageSource, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    PathBuilder, PathPromptOptions, Pixels, Render, Rgba, Stateful, StatefulInteractiveElement,
    Styled, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowOptions, canvas, div,
    img, point, prelude::FluentBuilder, px, relative, size,
};
use injector::{Cursor, CursorStyle, DisplayName, GameState, LoadReport, varp};
use serde::{Deserialize, Serialize};

use loader::backend::{self, Scan, Settings, Target};

use crate::account::{self, Auth};
use crate::api::{
    Api, ApiError, Config, Heartbeat, Me, Redeemed, Removed, StoreScript,
    models::{API_VERSION, Ended, Quote, RecentSession, ReportKind, ReportTarget, Scored},
};
use crate::feedback;
use crate::pipe::Rows;
use crate::script::{Launch, Script, ScriptEvent};
use crate::session::{self, Kept, Prepared};
use crate::storage::Storage;
use crate::store::{Confirmed, Store};
use crate::update;
use crate::wake::Wake;

mod accounts_page;
mod agent_log;
mod antiban_page;
mod chrome;
mod clients;
mod development;
mod dialogs;
mod editor;
mod feedback_page;
mod inbox_page;
mod nav;
mod output;
mod queue_page;
mod run_page;
mod sessions;
mod settings_page;
mod shared;
#[cfg(test)]
mod snapshots;
mod store_page;
mod terminal_page;

use chrome::*;
use shared::*;

enum Event {
    Scanned(Scan),
    Loaded {
        pid: u32,
        result: Result<LoadReport, String>,
    },
    Unloaded {
        pid: u32,
        result: Result<(), String>,
    },
    Done {
        pid: u32,
        what: &'static str,
        result: Result<(), String>,
    },
    State {
        pid: u32,
        read: Read,
        result: Result<GameState, String>,
    },
    Varps {
        pid: u32,
        read: Read,
        result: Result<Option<Vec<i32>>, String>,
    },
    XpState {
        run: u64,
        result: Result<GameState, String>,
    },
    AccountName(Result<Option<String>, String>),
    HouseRead {
        index: usize,
        hash: String,
        pid: u32,
        result: Result<injector::house::Survey, String>,
    },
    Name {
        pid: u32,
        name: String,
        result: Result<DisplayName, String>,
    },
    Hider {
        pid: u32,
        asked_at: u64,
        polled: bool,
        result: Result<u64, String>,
    },
    Proxy {
        pid: u32,
        set: bool,
        result: Result<injector::ProxyStatus, String>,
    },
    Tiles {
        pid: u32,
        result: Result<usize, String>,
    },
    Packets {
        pid: u32,
        result: Result<injector::PacketPage, String>,
    },
    PacketLayouts {
        pid: u32,
        result: Result<Option<Vec<injector::PacketLayout>>, String>,
    },
    ScriptNames(Result<crate::script_names::Names, String>),
    AgentLog {
        pid: u32,
        result: Result<injector::AgentLogPage, String>,
    },
    ScriptRuns {
        pid: u32,
        result: Result<crate::script_log::Poll, String>,
    },
    Vars {
        pid: u32,
        result: Result<crate::vars::Poll, String>,
    },
    Inventory {
        pid: u32,
        result: Result<crate::inventory::Poll, String>,
    },
    Icons {
        pictures: Vec<(crate::icons::Key, Option<injector::Image>)>,
        error: Option<String>,
    },
    LayoutRead {
        run: u64,
        kind: crate::layouts::Kind,
        result: Result<crate::layouts::Read, String>,
    },
    ItemsKnown(Result<Vec<(i32, String, bool)>, String>),
    Widgets {
        pid: u32,
        result: Result<crate::widgets::Poll, String>,
    },
    WidgetMouse {
        pid: u32,
        result: Result<Option<(i32, i32)>, String>,
    },
    Restored(Result<Option<Me>, ApiError>),
    SignedIn(Result<Me, String>),
    Impersonated(Result<crate::api::Impersonation, ApiError>),
    Me(Result<Me, ApiError>),
    Messages {
        fetch: u64,
        result: Result<crate::api::models::Messages, ApiError>,
    },
    MessagesRead {
        fetch: u64,
        result: Result<crate::api::models::MessagesRead, ApiError>,
    },
    Scripts {
        fetch: u64,
        offset: usize,
        result: Result<crate::api::models::ScriptList, ApiError>,
    },
    ScriptContent {
        id: String,
        result: Result<crate::api::models::ScriptContent, ApiError>,
    },
    Redeemed(Result<Redeemed, ApiError>),
    GrantRemoved {
        id: String,
        result: Result<Removed, ApiError>,
    },
    StoreStarted {
        pid: u32,
        script: Box<StoreScript>,
        replaces: Option<u64>,
        run: Option<u64>,
        launch: Box<Launch>,
        result: Result<Prepared, String>,
    },
    RunQuoted {
        script: Box<StoreScript>,
        target: Box<Target>,
        run: Option<u64>,
        values: serde_json::Value,
        result: Result<session::Quoted, ApiError>,
        proxy_lost: bool,
    },
    ManifestFetched {
        script: Box<StoreScript>,
        target: Box<Target>,
        result: Result<crate::api::models::ScriptManifest, ApiError>,
    },
    QueueManifest {
        script_id: String,
        result: Result<crate::api::models::ScriptManifest, ApiError>,
    },
    QueueChecked {
        pid: u32,
        entry: bool,
        result: Result<Box<queue_page::Check>, ApiError>,
    },
    RestartQuoted {
        run: u64,
        result: Result<Option<session::Restart>, ApiError>,
        proxy_lost: bool,
    },
    Heartbeat {
        session_id: String,
        beat: Heartbeat,
    },
    SessionStopped {
        session_id: String,
        reason: String,
        sign_out: bool,
    },
    SessionEnded(Result<Ended, ApiError>),
    Update(Result<Option<update::Available>, update::CheckError>),
    UpdatePrepared {
        progress: Arc<update::Progress>,
        result: Result<update::Prepared, String>,
    },
    RecentSessions(Result<Vec<RecentSession>, ApiError>),
    Scored {
        session_id: String,
        result: Result<Scored, ApiError>,
    },
    Reported {
        session_id: String,
        kind: ReportKind,
        result: Result<(), String>,
    },
    RunKept(Result<(), String>),
    Announced {
        run: u64,
        achievement: crate::api::models::Achievement,
        result: Result<crate::api::models::Announced, ApiError>,
    },
}

struct StoreRun {
    session_id: String,
    script_id: String,
    community: bool,
    closed: Receiver<()>,
    price: i64,
    rank: i64,
    fee: i64,
    fee_charged: i64,
    announcements: Option<injector::manifest::Announcements>,
}

impl StoreRun {
    fn rate_per_hour(&self, minutes_per_month: i64) -> f64 {
        self.price as f64 + crate::api::models::fee_per_hour(self.fee, minutes_per_month)
    }
}

enum UpdateState {
    Offered,
    Downloading(Arc<update::Progress>),
    Installing,
    Failed(String),
}

fn progress_text(progress: &update::Progress) -> String {
    const MIB: u64 = 1024 * 1024;
    let done = progress.done.load(Ordering::Relaxed) / MIB;
    match progress.total.load(Ordering::Relaxed) / MIB {
        0 => format!("Downloading: {done} MB"),
        total => format!("Downloading: {done} of {total} MB"),
    }
}

#[derive(Clone)]
enum Source {
    File(ScriptFile),
    Store(StoreScript),
    Agent,
}

struct Run {
    id: u64,
    title: String,
    script: Option<Script>,
    source: Option<Source>,
    target: Option<Target>,
    store: Option<StoreRun>,
    file: Option<ScriptFile>,
    form: Option<crate::form::Form>,
    form_sent: Option<serde_json::Value>,
    last_breaks: Option<(injector::form::BreakPlan, Instant)>,
    exit: Option<injector::form::Exit>,
    finished: Option<(Result<(), String>, bool)>,
    antiban_sent: injector::antiban::Config,
    log: Log,
    xp: crate::xp::XpTracker,
    breaks: crate::breaks::BreaksTracker,
    counters: crate::counters::CountersTracker,
    started: Instant,
    ended: Option<Instant>,
    names: Vec<String>,
    xp_next: Instant,
    xp_reading: bool,
    editors: crate::layouts::Editors,
    agent: bool,
    history: bool,
    injector: Option<crate::injectors::Pinned>,
    account: Option<String>,
    notices: crate::notifications::Allowance,
    notify: bool,
    announce_warned: bool,
}

impl Run {
    fn new(
        id: u64,
        title: String,
        script: Option<Script>,
        target: Option<Target>,
        store: Option<StoreRun>,
        settings: &Settings,
    ) -> Self {
        let now = Instant::now();
        Self {
            id,
            title,
            script,
            source: None,
            target,
            store,
            file: None,
            form: None,
            form_sent: None,
            last_breaks: None,
            exit: None,
            finished: None,
            antiban_sent: settings.antiban.clone(),
            log: Log::new(settings.log_lines, settings.log_timestamps),
            xp: Default::default(),
            breaks: Default::default(),
            counters: Default::default(),
            started: now,
            ended: None,
            names: Vec::new(),
            xp_next: now,
            xp_reading: false,
            editors: Default::default(),
            agent: false,
            history: true,
            injector: None,
            account: None,
            notices: Default::default(),
            notify: true,
            announce_warned: false,
        }
    }

    fn is_running(&self) -> bool {
        self.script.as_ref().is_some_and(Script::is_running)
            || (self.agent && self.finished.is_none())
    }

    fn ending(&self) -> Option<crate::notifications::Ending> {
        use crate::notifications::Ending;
        let scrub = |text: &str| feedback::scrub(text, &self.names);
        let reason = self
            .exit
            .as_ref()
            .and_then(|exit| exit.reason.as_deref())
            .map(scrub);
        match (
            self.finished.as_ref()?,
            self.exit.as_ref().map(|exit| &exit.status),
        ) {
            ((_, true), _) => None,
            ((Err(error), false), _) => Some(Ending::Failed(scrub(error))),
            ((Ok(()), false), Some(injector::form::ExitStatus::Blocked)) => {
                Some(Ending::Blocked(reason))
            }
            ((Ok(()), false), _) => Some(Ending::Finished(reason)),
        }
    }

    fn end_agent_run(&mut self, result: Result<(), String>, stopped: bool) {
        match (&result, stopped) {
            (_, true) => self.info("Script stopped."),
            (Ok(()), false) => self.info("Script finished."),
            (Err(error), false) => self.error(format!("Script failed: {error}")),
        }
        self.finished = Some((result, stopped));
        self.ended = Some(Instant::now());
    }

    fn pid(&self) -> Option<u32> {
        self.target.as_ref().map(|t| t.client.pid)
    }

    fn is_live(&self) -> bool {
        self.is_running() || self.is_configuring()
    }

    fn failed(&self) -> bool {
        matches!(self.finished, Some((Err(_), false)))
    }

    fn is_configuring(&self) -> bool {
        self.script.is_none() && !self.agent
    }

    fn stop(&mut self) {
        if let Some(script) = self.script.as_mut() {
            script.stop();
        }
    }

    fn stop_requested(&self) -> bool {
        self.script.as_ref().is_some_and(Script::stop_requested)
    }

    fn is_paused(&self) -> bool {
        self.script.as_ref().is_some_and(Script::is_paused)
    }

    fn send(&self, line: impl FnOnce(&Script) -> Result<(), String>) -> Result<(), String> {
        self.script
            .as_ref()
            .map_or_else(|| Err("The script isn't running yet.".into()), line)
    }

    fn run_time(&self) -> Duration {
        self.ended
            .unwrap_or_else(Instant::now)
            .saturating_duration_since(self.started)
    }

    fn loaded_target(&self) -> Option<&Target> {
        self.target.as_ref().filter(|t| t.client.loaded.is_some())
    }

    fn session_id(&self) -> Option<&str> {
        self.store.as_ref().map(|s| s.session_id.as_str())
    }

    fn info(&mut self, text: impl Into<String>) {
        self.log.push(false, text.into());
    }

    fn error(&mut self, text: impl Into<String>) {
        self.log.push(true, text.into());
    }

    fn report(&mut self, result: Result<(), String>, done: &str) {
        match result {
            Ok(()) => self.info(done),
            Err(error) => self.error(error),
        }
    }

    fn state(&self) -> RunState {
        if self.is_configuring() {
            RunState::Waiting
        } else if self.failed() {
            RunState::Failed
        } else if !self.is_running() {
            RunState::Ended
        } else if self.stop_requested() {
            RunState::Stopping
        } else if self.is_paused() {
            RunState::Paused
        } else {
            RunState::Running
        }
    }
}

#[derive(Clone, Copy)]
enum RunState {
    Running,
    Waiting,
    Paused,
    Stopping,
    Ended,
    Failed,
}

impl RunState {
    fn label(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Paused => "paused",
            Self::Stopping => "stopping",
            Self::Ended => "ended",
            Self::Failed => "failed",
        }
    }

    fn color(self) -> Rgba {
        match self {
            Self::Running => crate::ui::theme::GREEN,
            Self::Waiting => crate::ui::theme::BLUE,
            Self::Paused => crate::ui::theme::YELLOW,
            Self::Stopping => crate::ui::theme::RED,
            Self::Ended => crate::ui::theme::COMMENT,
            Self::Failed => crate::ui::theme::RED,
        }
    }
}

const EXTRA_SESSION_FEE_HINT: &str = "Each script runs on its own client. Every script past the oldest pays the extra-session fee; the oldest runs without one.";

fn start_dir(path: &str) -> Option<&std::path::Path> {
    std::path::Path::new(path).parent().filter(|d| d.is_dir())
}

pub(crate) const ICON_START: &str = "\u{f04b}";
const ICON_PAUSE: &str = "\u{f04c}";
const ICON_QUEUE: &str = "\u{f03a}";
const ICON_BACK: &str = "\u{f060}";
const ICON_SCRIPTS: &str = "\u{f121}";
const ICON_DEVELOPMENT: &str = "\u{f126}";
const ICON_TOOLS: &str = "\u{f0ad}";
const ICON_INSPECTORS: &str = "\u{f002}";
const ICON_SETTINGS: &str = "\u{f013}";
const ICON_ANTIBAN: &str = "\u{f132}";
const ICON_EDITOR: &str = "\u{f044}";
const ICON_TERMINAL: &str = "\u{f120}";
const ICON_ENTITY_HIDER: &str = "\u{f070}";
const ICON_CLIENT: &str = "\u{f108}";
const ICON_HISTORY: &str = "\u{f1da}";
const ICON_RUNNING: &str = "\u{f144}";
const ICON_NETWORK: &str = "\u{f0e8}";
const ICON_SYSTEM: &str = "\u{f085}";
const ICON_INTERFACE: &str = "\u{f1fc}";
const ICON_TRANSPORTATION: &str = "\u{f277}";
const ICON_HTTP: &str = "\u{f0ac}";
const ICON_PROXIES: &str = "\u{f0ec}";
const ICON_ANNOUNCEMENTS: &str = "\u{f0a1}";
const ICON_WEBHOOKS: &str = "\u{f0f3}";
const ICON_ADMIN: &str = "\u{f0e3}";
const ICON_BUG: &str = "\u{f188}";
const ICON_FEATURE: &str = "\u{f0eb}";
const ICON_RATINGS: &str = "\u{f005}";
const ICON_INBOX: &str = "\u{f0e0}";
const ICON_STOP: &str = "\u{f04d}";
const ICON_CANCEL: &str = "\u{f00d}";
const ICON_RESTART: &str = "\u{f01e}";
const ICON_UPDATE: &str = "\u{f021}";
const ICON_EXPAND: &str = "\u{f077}";
const ICON_COLLAPSE: &str = "\u{f078}";
const ICON_CLEAR: &str = "\u{f1f8}";
const ICON_CLOCK: &str = "\u{f017}";
const ICON_COPY: &str = "\u{f0c5}";
const ICON_SAVE: &str = "\u{f0c7}";
const ICON_SAVE_AS: &str = "\u{f0cfb}";
const ICON_OPEN: &str = "\u{f07c}";
const ICON_OPEN_LAST: &str = "\u{f1da}";
const ICON_PIPE: &str = "\u{f07e5}";
const ICON_OPEN_RUN: &str = "\u{f08e}";
const ICON_LOAD: &str = "\u{f1e6}";
const ICON_UNLOAD: &str = "\u{f052}";
const ICON_SIGN_OUT: &str = "\u{f08b}";

const PAUSE_BUTTONS: [(&str, &str); 2] = [(ICON_PAUSE, "Pause"), (ICON_START, "Resume")];

fn run_pause_label(paused: bool) -> (&'static str, &'static str) {
    PAUSE_BUTTONS[usize::from(paused)]
}

fn swap_agent(
    target: &Target,
    settings: &Settings,
    cursor: &injector::Cursor,
    pinned: &crate::injectors::Pinned,
) -> Result<(), String> {
    let pinned_settings = settings.with_helper(&pinned.path);
    let wanted = backend::agent_version(target, &pinned_settings)?;
    if target.client.version.as_deref() == Some(wanted.as_str()) {
        return Ok(());
    }
    backend::load(target, &pinned_settings, cursor)
        .map(|_| ())
        .map_err(|e| {
            format!(
                "Couldn't load the agent of injector {}: {e}",
                pinned.version
            )
        })
}

fn loses_proxy(target: &Target, settings: &Settings, pinned: &crate::injectors::Pinned) -> bool {
    !pinned.is_bundled()
        && backend::proxy_version(target, &settings.with_helper(&pinned.path))
            != Ok(injector::PROXY_VERSION)
}

fn quoted_proxy_lost(
    proxied: Option<&(Target, Settings)>,
    pinned: Option<&crate::injectors::Pinned>,
) -> bool {
    proxied
        .zip(pinned)
        .is_some_and(|((target, settings), pinned)| loses_proxy(target, settings, pinned))
}

const RESTORING_SIGN_IN: &str = "Checking for a saved sign-in…";
const WAITING_FOR_BROWSER: &str = "Waiting for you to sign in in the browser…";

struct PendingStart {
    script: StoreScript,
    target: Target,
    replaces: Option<u64>,
    run: Option<u64>,
    launch: Launch,
    injector: crate::injectors::Pinned,
    proxy_lost: bool,
}

struct StartPrompt {
    start: PendingStart,
    price: i64,
    fee: i64,
    nth: i64,
    old_price: Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Page {
    Client(u32),
    NoClient,
    Store,
    Script,
    Queue(u32),
    Editor,
    Development(u32, DevTab),
    History,
    Running,
    Run(RunPage),
    Terminal,
    Accounts,
    Account(usize, AccountTab),
    Feedback(FeedbackTab),
    Inbox,
    Antiban,
    Settings(SettingsTab),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum FeedbackTab {
    Bugs,
    Features,
    Ratings,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum AccountTab {
    House,
    Transportation,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum SettingsTab {
    System,
    Interface,
    Network(NetworkTab),
    Transportation,
    Admin,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum NetworkTab {
    Http,
    Proxies,
    Announcements,
    Webhooks,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum RunPage {
    Overview,
    Tools(ToolsTab),
}

#[derive(Default)]
struct Editor {
    file: ScriptFile,
    find: Find,
    fold: crate::fold::Folds,
    ui: editor::Ui,
}

struct Inspectors {
    pid: Option<u32>,
    varp: usize,
    varps: Option<Vec<i32>>,
    toggles: [bool; DEV_TOGGLES.len()],
    inspector_tab: InspectorTab,
    tiles: Option<TilesWorker>,
    packets: crate::packets::Monitor,
    vars: crate::vars::Inspector,
    script_inspector: crate::script_log::Inspector,
    inventory: crate::inventory::Inspector,
    widgets: crate::widgets::Inspector,
    ui: development::Ui,
}

impl Inspectors {
    fn new(pid: Option<u32>) -> Self {
        Self {
            pid,
            varp: varp::RUN,
            varps: None,
            toggles: [false; DEV_TOGGLES.len()],
            inspector_tab: InspectorTab::Widget,
            tiles: None,
            packets: crate::packets::Monitor::default(),
            vars: crate::vars::Inspector::default(),
            script_inspector: crate::script_log::Inspector::default(),
            inventory: crate::inventory::Inspector::default(),
            widgets: crate::widgets::Inspector::new(),
            ui: Default::default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum DevTab {
    EntityHider,
    Inspectors,
    Tools,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Widget,
    Var,
    Script,
    Inventory,
    Packet,
}

impl InspectorTab {
    const ALL: [(InspectorTab, &'static str); 5] = [
        (InspectorTab::Widget, "Widget"),
        (InspectorTab::Var, "Var"),
        (InspectorTab::Script, "Script"),
        (InspectorTab::Inventory, "Inventory"),
        (InspectorTab::Packet, "Packet"),
    ];
}

fn sidebar_name(title: &str) -> String {
    const MAX: usize = 16;
    let name = title.to_lowercase();
    if name.chars().count() <= MAX {
        return name;
    }
    name.chars().take(MAX - 1).chain(['\u{2026}']).collect()
}

fn open_site(site_url: &str, path: &str) {
    if !site_url.is_empty() {
        let _ = webbrowser::open(&format!("{site_url}{path}"));
    }
}

const SIDEBAR_MIN_WINDOW: f32 = 760.0;
const SIDEBAR_WIDTH: f32 = 220.0;
const HEADER_COMPACT_WINDOW: f32 = 640.0;
const HEADER_STACK_WINDOW: f32 = 400.0;
const HEADER_TINY_WINDOW: f32 = 200.0;
const SIDEBAR_HANDLE_WIDTH: f32 = 18.0;

#[derive(Clone, Copy)]
enum ClientAction {
    Load,
    Unload,
}

const DEV_TOGGLES: [&str; 25] = [
    "Players",
    "NPCs",
    "Ground Items",
    "Ground Objects",
    "Game Objects",
    "Grid",
    "Spot Animations",
    "Walls",
    "Decorations",
    "Projectiles",
    "Location",
    "Tile Location",
    "Camera Position",
    "Zone Borders",
    "Map Squares",
    "Loading Lines",
    "Line Of Sight",
    "Valid Movement",
    "Collision Edges",
    "Player Path",
    "Movement Flags",
    "Interacting",
    "Sound Effects",
    "Tile flags",
    "World Entities",
];

const DEV_COLUMNS: usize = 4;

const CURSOR_STYLES: [CursorStyle; 4] = [
    CursorStyle::Off,
    CursorStyle::Cross,
    CursorStyle::X,
    CursorStyle::Dot,
];

pub(crate) const DEFAULT_CURSOR: Cursor = Cursor {
    style: CursorStyle::Cross,
    color: [255, 0, 0],
    size: 20,
};

fn cursor_style_label(style: CursorStyle) -> &'static str {
    match style {
        CursorStyle::Off => "Off",
        CursorStyle::Cross => "Cross",
        CursorStyle::Dot => "Dot",
        CursorStyle::X => "X",
    }
}

const DEV_LAYERS: [Option<&str>; DEV_TOGGLES.len()] = [
    Some("players"),
    Some("npcs"),
    Some("ground-items"),
    Some("ground-objects"),
    Some("objects"),
    Some("grid"),
    Some("spot-anims"),
    Some("walls"),
    Some("decorations"),
    Some("projectiles"),
    Some("location"),
    Some("tile-location"),
    Some("camera"),
    Some("zone-borders"),
    Some("map-squares"),
    Some("loading-lines"),
    Some("line-of-sight"),
    Some("valid-movement"),
    Some("collision-edges"),
    Some("player-path"),
    Some("movement-flags"),
    Some("interacting"),
    None,
    Some("tile-flags"),
    Some("world-entities"),
];
const TILES_GIVE_UP: Duration = Duration::from_secs(10);
const TILES_RETRY: Duration = Duration::from_millis(50);

struct TilesWorker {
    pid: u32,
    layers: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl TilesWorker {
    fn start(
        wake: Wake,
        tx: Sender<Event>,
        target: Target,
        settings: Settings,
        layers: Vec<String>,
    ) -> Self {
        let pid = target.client.pid;
        let mut worker = Self {
            pid,
            layers: Arc::new(Mutex::new(layers)),
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        };
        let (layers, stop) = (worker.layers.clone(), worker.stop.clone());
        worker.thread = Some(thread::spawn(move || {
            let mut frame = 0;
            let mut failing: Option<Instant> = None;
            while !stop.load(Ordering::Relaxed) {
                let current = layers.lock().map(|l| l.clone()).unwrap_or_default();
                match backend::scene_tiles_next_frame(
                    &target,
                    &settings,
                    &current.iter().map(String::as_str).collect::<Vec<_>>(),
                    frame,
                ) {
                    Ok(Some(painted)) => {
                        frame = painted;
                        failing = None;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let since = *failing.get_or_insert_with(|| {
                            let _ = backend::scene_tiles_next_frame(&target, &settings, &[], 0);
                            Instant::now()
                        });
                        if since.elapsed() > TILES_GIVE_UP {
                            let _ = tx.send(Event::Tiles {
                                pid,
                                result: Err(error),
                            });
                            wake.wake();
                            break;
                        }
                        thread::sleep(TILES_RETRY);
                    }
                }
            }
            let _ = backend::scene_tiles_next_frame(&target, &settings, &[], 0);
        }));
        worker
    }

    fn finish(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for TilesWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

const SCRIPT_KEY: &str = "script";
const LAST_SCRIPT_KEY: &str = "last_script";
const FORMS_KEY: &str = "forms";
const LAYOUTS_KEY: &str = "layouts";
pub(crate) const CURSOR_KEY: &str = "cursor";
const UI_FONT_KEY: &str = "ui_font";
const CONFIRMED_KEY: &str = "community_confirmed";
pub(crate) const HTTP_WHITELIST_KEY: &str = "http_whitelist";

const XP_READ_EVERY: Duration = Duration::from_secs(5);
const RESCAN_EVERY: Duration = Duration::from_secs(5);
const SAVE_EVERY: Duration = Duration::from_secs(30);

const EXAMPLE_SCRIPT: &str = r#"local GameState = require("game_state")
local Login = require("login")

local function current_state()
  local state, err = game_state()
  assert(state ~= nil, err)
  return state
end

local state = current_state()
while state.game_state ~= GameState.LOGGED_IN do
  local ok, err = Login.login()
  assert(ok ~= nil, err)
  sleep(1000)
  state = current_state()
end

local total_xp = 0
local hp = nil
for _, skill in ipairs(state.skills) do
  total_xp += skill.xp
  if skill.name == "Hitpoints" then
    hp = skill.level
  end
end
print("total xp: ", total_xp)
print("hp: ", hp)
"#;

#[derive(Default)]
struct Find {
    open: bool,
    replace: bool,
    query: String,
    replacement: String,
    case_sensitive: bool,
    current: usize,
    jump: bool,
    focus: bool,
}

fn find_matches(text: &str, query: &str, case_sensitive: bool) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    if case_sensitive {
        return text.match_indices(query).map(|(at, _)| at).collect();
    }
    let (text, query) = (text.as_bytes(), query.as_bytes());
    let mut found = Vec::new();
    let mut at = 0;
    while at + query.len() <= text.len() {
        if text[at..at + query.len()].eq_ignore_ascii_case(query) {
            found.push(at);
            at += query.len();
        } else {
            at += 1;
        }
    }
    found
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
#[derive(Clone)]
struct ScriptFile {
    path: String,
    text: String,
    disk: Option<String>,
}

impl Default for ScriptFile {
    fn default() -> Self {
        Self {
            path: String::new(),
            text: EXAMPLE_SCRIPT.into(),
            disk: None,
        }
    }
}

impl ScriptFile {
    fn name(&self) -> String {
        std::path::Path::new(&self.path).file_name().map_or_else(
            || "script".into(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    fn changed_on_disk(&self) -> Option<String> {
        let disk = std::fs::read_to_string(&self.path).ok()?;
        match &self.disk {
            Some(known) => (&disk != known).then_some(disk),
            None => (disk != self.text).then_some(disk),
        }
    }
}

struct ReloadPrompt {
    disk: String,
    restart: Option<u64>,
    run_on: Option<u32>,
}

fn default_script_path() -> Option<std::path::PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let sibling =
        update::is_dev_install().then(|| exe_dir.join("../../../scripts/scripts/default.luau"));
    std::iter::once(exe_dir.join("scripts/default.luau"))
        .chain(sibling)
        .find(|path| path.is_file())
}

fn load_default_script() -> Option<ScriptFile> {
    let path = default_script_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    Some(ScriptFile {
        path: path.display().to_string(),
        disk: Some(text.clone()),
        text,
    })
}

const ACTIVE_PRAYERS: usize = 83;

const KNOWN_VARPS: [(&str, usize); 11] = [
    ("Attack style", varp::ATTACK_STYLE),
    ("Active prayers", ACTIVE_PRAYERS),
    ("Quest points", varp::QUEST_POINTS),
    ("Poison", varp::POISON),
    ("Run", varp::RUN),
    ("Tutorial progress", 281),
    ("Special attack", varp::SPECIAL_ATTACK),
    ("Special attack selected", varp::SPECIAL_ATTACK_ENABLED),
    ("Slayer task size", 394),
    ("Slayer task creature", 395),
    ("Last home teleport", 892),
];

fn paired<K: Copy, V, C: FromIterator<(K, V)>>(ids: &[K], values: Vec<Option<V>>) -> C {
    ids.iter()
        .zip(values)
        .filter_map(|(&id, value)| Some((id, value?)))
        .collect()
}

fn missed(dropped: impl Into<u64>) -> String {
    let dropped = dropped.into();
    if dropped > 0 {
        format!(", {dropped} missed")
    } else {
        String::new()
    }
}

fn known_varp(id: usize) -> Option<&'static str> {
    KNOWN_VARPS
        .iter()
        .find(|&&(_, known)| known == id)
        .map(|&(name, _)| name)
}

fn describe_varp(id: usize, value: i32) -> Option<String> {
    Some(match id {
        varp::RUN | varp::SPECIAL_ATTACK_ENABLED => (if value == 1 { "on" } else { "off" }).into(),
        varp::SPECIAL_ATTACK => format!("{}%", value / 10),
        varp::POISON if value >= 1_000_000 => "envenomed".into(),
        varp::POISON if value > 0 => "poisoned".into(),
        varp::POISON => "healthy".into(),
        ACTIVE_PRAYERS => format!("bits {value:#b}"),
        _ => return None,
    })
}

#[derive(Clone, Copy)]
enum Read {
    GameState,
    Position,
    Chunk,
    Skills,
    TickCount,
    Login,
    RootInterface,
    Varp(usize),
    KnownVarps,
    VarpChanges,
}

impl Read {
    fn is_varp(self) -> bool {
        matches!(self, Read::Varp(_) | Read::KnownVarps | Read::VarpChanges)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Normal,
    Warning,
    Error,
}

struct LogLine {
    tone: Tone,
    text: String,
    tag: Option<usize>,
    stamp: usize,
}

impl LogLine {
    fn shown(&self, stamps: bool) -> &str {
        if stamps {
            &self.text
        } else {
            &self.text[self.stamp..]
        }
    }
}

#[derive(Default)]
struct Log {
    lines: Vec<LogLine>,
    tags: Vec<String>,
    tag_index: HashMap<String, usize>,
    filter: Option<usize>,
    stamps: bool,
    view: Vec<usize>,
    text: String,
    revision: u64,
    keep: usize,
    pipe: Option<crate::pipe::Pipe>,
}

impl Log {
    fn new(keep: usize, stamps: bool) -> Self {
        Self {
            keep,
            stamps,
            ..Self::default()
        }
    }

    fn set_keep(&mut self, keep: usize) {
        self.keep = keep;
        if self.lines.len() > keep {
            self.lines.drain(..self.lines.len() - keep);
            self.rebuild();
        }
    }

    fn push(&mut self, error: bool, text: String) {
        self.push_tone(if error { Tone::Error } else { Tone::Normal }, text);
    }

    fn push_tone(&mut self, tone: Tone, text: String) {
        let stamp = stamp_len(&text);
        let tag = line_tag(&text[stamp..]).map(|name| match self.tag_index.get(name) {
            Some(&index) => index,
            None => {
                let index = self.tags.len();
                self.tags.push(name.to_owned());
                self.tag_index.insert(name.to_owned(), index);
                index
            }
        });
        let line = LogLine {
            tone,
            text,
            tag,
            stamp,
        };
        if self.filter.is_none() || self.filter == tag {
            self.show(self.lines.len(), line.shown(self.stamps));
        }
        let piped = crate::pipe::write(&mut self.pipe, [line.text.as_str()]);
        self.lines.push(line);
        if self.lines.len() > self.keep + self.keep / 4 {
            self.lines.drain(..self.lines.len() - self.keep);
            self.rebuild();
        }
        if let Err(error) = piped {
            self.push_tone(Tone::Error, error);
        }
    }

    fn show(&mut self, index: usize, text: &str) {
        if !self.view.is_empty() {
            self.text.push('\n');
        }
        self.text.push_str(text);
        self.view.push(index);
        self.revision += 1;
    }

    fn last(&self) -> Option<&LogLine> {
        self.view.last().map(|&index| &self.lines[index])
    }

    fn texts(&self) -> Vec<String> {
        self.lines.iter().map(|line| line.text.clone()).collect()
    }

    fn set_filter(&mut self, filter: Option<usize>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.rebuild();
    }

    fn set_stamps(&mut self, stamps: bool) {
        if self.stamps == stamps {
            return;
        }
        self.stamps = stamps;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        self.view.clear();
        self.text.clear();
        self.revision += 1;
        let lines = std::mem::take(&mut self.lines);
        for (index, line) in lines.iter().enumerate() {
            if self.filter.is_none() || self.filter == line.tag {
                self.show(index, line.shown(self.stamps));
            }
        }
        self.lines = lines;
    }

    fn clear(&mut self) {
        *self = Self {
            revision: self.revision + 1,
            pipe: self.pipe.take(),
            ..Self::new(self.keep, self.stamps)
        };
    }

    fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

fn stamp_len(text: &str) -> usize {
    let Some(rest) = text.strip_prefix('[') else {
        return 0;
    };
    let Some(end) = rest.find(']') else {
        return 0;
    };
    let fields: Vec<&str> = rest[..end].split(':').collect();
    let stamp = fields.len() == 4
        && fields
            .iter()
            .all(|field| !field.is_empty() && field.bytes().all(|b| b.is_ascii_digit()));
    if stamp { end + 2 } else { 0 }
}

fn line_tag(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('[')?;
    let end = rest.find(']')?;
    (end > 0 && end <= 32 && !rest[..end].contains('[')).then(|| &rest[..end])
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ToolsTab {
    Settings,
    Equipment,
    Inventory,
    Prayer,
    Breaks,
    Trackers,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BreaksTab {
    Breaks,
    Sleeps,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LogTab {
    Loader,
    Run(u64),
    Agent(u32),
}

pub struct LoaderApp {
    settings: Settings,
    page: Page,
    focus_client: Option<u32>,
    sidebar_open: bool,
    terminal: Option<crate::terminal::Terminal>,
    display_name: String,
    editor: Editor,
    last_script: Option<String>,
    runs: Vec<Run>,
    active_run: Option<u64>,
    next_run: u64,
    start_prompt: Option<StartPrompt>,
    reload_prompt: Option<ReloadPrompt>,
    remembered_forms: HashMap<String, serde_json::Map<String, serde_json::Value>>,
    manifests: HashMap<String, (i64, injector::manifest::Manifest)>,
    queues: crate::queue::Saved,
    queue_runners: Vec<crate::queue::Runner>,
    queue_page: queue_page::Page,
    clients_ui: Option<clients::Ui>,
    hiders: crate::hider::Hiders,
    proxies: crate::proxies::Proxies,
    assigned_proxies: crate::proxies::Assigned,
    accounts_ui: Option<crate::accounts::Ui>,
    account_page: accounts_page::AccountPage,
    run_ui: run_page::Ui,
    cursor: Cursor,
    ui_font: crate::ui::theme::UiFont,
    dev: Inspectors,
    parked_dev: HashMap<u32, Inspectors>,
    api: Api,
    auth: Auth,
    store: Store,
    store_page: Option<store_page::Ui>,
    open_script: Option<String>,
    sidebar_search: Option<(
        gpui_kit::Entity<gpui_kit::component::input::InputState>,
        gpui_kit::Subscription,
    )>,
    accounts: Arc<RwLock<crate::accounts::Accounts>>,
    http_whitelist: Arc<RwLock<crate::whitelist::Whitelist>>,
    whitelist_page: crate::whitelist::Page,
    notifier: crate::notifications::Notifier,
    settings_page: settings_page::Ui,
    confirmed: Confirmed,
    warning: Option<PendingStart>,
    update: Option<update::Available>,
    update_state: UpdateState,
    instance: update::Instance,
    starting: Option<u32>,
    targets: Vec<Target>,
    agent_version: Option<String>,
    scanning: bool,
    last_scan: Instant,
    scan_errors: Vec<String>,
    busy: bool,
    log_tab: LogTab,
    log_collapsed: bool,
    agent_logs: HashMap<u32, agent_log::AgentLog>,
    followed_tab: (Page, Option<u64>),
    loader_log: Log,
    output_ui: output::Ui,
    breaks_tab: BreaksTab,
    feedback: feedback::Page,
    feedback_page: feedback_page::Ui,
    inbox: inbox_page::Inbox,
    gpu: Option<String>,
    icons: crate::icons::Icons,
    layouts: crate::layouts::AllLayouts,
    layouts_unreadable: bool,
    known_items: crate::layouts::Known,
    asking_items: Vec<i32>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    wake: Wake,
    storage: Storage,
    last_save: Instant,
    quit: bool,
    copy: Option<String>,
    agent_watch: crate::agent_runs::Watcher,
    layouts_checked: Instant,
    agent_files: HashMap<std::path::PathBuf, u64>,
    chrome: Chrome,
}

fn target_in(targets: &[Target], pid: Option<u32>) -> Option<&Target> {
    let pid = pid?;
    targets
        .iter()
        .find(|t| t.client.pid == pid && t.client.foreign_bot.is_none())
}

fn loaded_in(targets: &[Target], pid: Option<u32>) -> Option<&Target> {
    target_in(targets, pid).filter(|t| t.client.loaded.is_some())
}

fn run_in(runs: &mut [Run], id: Option<u64>) -> Option<&mut Run> {
    runs.iter_mut().find(|r| Some(r.id) == id)
}

fn editors_of(runs: &mut [Run], id: Option<u64>) -> Option<&mut crate::layouts::Editors> {
    run_in(runs, id).map(|r| &mut r.editors)
}

static EMPTY_LAYOUTS: std::sync::LazyLock<crate::layouts::ScriptLayouts> =
    std::sync::LazyLock::new(Default::default);

static EMPTY_RULES: crate::layouts::Rules = crate::layouts::Rules {
    required: Vec::new(),
    locked: Vec::new(),
};

fn rules_in(
    form: &Option<crate::form::Form>,
    kind: crate::layouts::Kind,
) -> &crate::layouts::Rules {
    form.as_ref().map_or(&EMPTY_RULES, |form| form.rules(kind))
}

impl LoaderApp {
    fn new(
        storage: Storage,
        config: Config,
        instance: update::Instance,
        wake: Wake,
        gpu: Option<String>,
        chrome: Chrome,
    ) -> Self {
        let mut settings: Settings = storage
            .get(crate::storage::SETTINGS_KEY)
            .unwrap_or_default();
        settings.fill_missing();
        let data_dir = crate::paths::project_dirs().map(|dirs| dirs.data_dir().to_path_buf());
        let (layouts, layouts_unreadable) =
            crate::layouts::load(&storage, LAYOUTS_KEY, data_dir.as_deref());
        let (tx, rx) = channel();
        let loader_log = Log::new(settings.log_lines, settings.log_timestamps);
        let mut app = Self {
            settings,
            page: Page::NoClient,
            focus_client: None,
            sidebar_open: false,
            terminal: None,
            display_name: String::new(),
            editor: Editor {
                file: load_default_script()
                    .or_else(|| storage.get(SCRIPT_KEY))
                    .unwrap_or_default(),
                ..Default::default()
            },
            last_script: storage.get(LAST_SCRIPT_KEY).flatten(),
            reload_prompt: None,
            remembered_forms: storage.get(FORMS_KEY).unwrap_or_default(),
            manifests: HashMap::new(),
            queues: storage.get(crate::queue::STORAGE_KEY).unwrap_or_default(),
            queue_runners: Vec::new(),
            queue_page: queue_page::Page::default(),
            clients_ui: None,
            hiders: crate::hider::Hiders::default(),
            proxies: crate::proxies::Proxies::load(),
            assigned_proxies: crate::proxies::Assigned::default(),
            accounts_ui: None,
            account_page: accounts_page::AccountPage::default(),
            run_ui: run_page::Ui::default(),
            cursor: storage.get(CURSOR_KEY).unwrap_or(DEFAULT_CURSOR),
            ui_font: storage.get(UI_FONT_KEY).unwrap_or_default(),
            dev: Inspectors::new(None),
            parked_dev: HashMap::new(),
            api: Api::new(config.clone()),
            auth: Auth::Restoring,
            store: Store::default(),
            store_page: None,
            open_script: None,
            sidebar_search: None,
            accounts: Arc::new(RwLock::new(crate::accounts::Accounts::load())),
            http_whitelist: Arc::new(RwLock::new(crate::whitelist::Whitelist::new(
                storage.get(HTTP_WHITELIST_KEY).unwrap_or_default(),
                &config,
            ))),
            whitelist_page: Default::default(),
            notifier: crate::notifications::Notifier::new(
                storage
                    .get(crate::notifications::STORAGE_KEY)
                    .unwrap_or_default(),
                wake.clone(),
            ),
            settings_page: Default::default(),
            confirmed: storage.get(CONFIRMED_KEY).unwrap_or_default(),
            warning: None,
            runs: Vec::new(),
            active_run: None,
            next_run: 1,
            start_prompt: None,
            update: None,
            update_state: UpdateState::Offered,
            instance,
            starting: None,
            targets: Vec::new(),
            agent_version: None,
            scanning: false,
            last_scan: Instant::now(),
            scan_errors: Vec::new(),
            busy: false,
            log_tab: LogTab::Loader,
            log_collapsed: false,
            agent_logs: HashMap::new(),
            followed_tab: (Page::NoClient, None),
            breaks_tab: BreaksTab::Breaks,
            icons: Default::default(),
            layouts,
            layouts_unreadable: layouts_unreadable.is_some(),
            known_items: Default::default(),
            asking_items: Vec::new(),
            feedback: feedback::Page::default(),
            feedback_page: Default::default(),
            inbox: Default::default(),
            gpu,
            loader_log,
            output_ui: output::Ui::default(),
            tx,
            rx,
            wake,
            storage,
            last_save: Instant::now(),
            quit: false,
            copy: None,
            agent_watch: Default::default(),
            layouts_checked: Instant::now(),
            agent_files: HashMap::new(),
            chrome,
        };
        if let Some(message) = layouts_unreadable {
            app.error(message);
        }
        app
    }

    fn start(&mut self) {
        self.scan();
        thread::spawn(feedback::prune);
        self.restore_sign_in();
        self.api_job(|api| Event::Update(update::check(&api)));
        if let Some(failure) = update::failure_from_args() {
            self.error(failure.clone());
            self.update_state = UpdateState::Failed(failure);
        }
    }

    fn end_session_job(&self, session_id: String) {
        self.api_job(move |api| Event::SessionEnded(api.end_session(&session_id)));
    }

    fn next_run_id(&mut self) -> u64 {
        let id = self.next_run;
        self.next_run += 1;
        id
    }

    fn api_job(&self, job: impl FnOnce(Api) -> Event + Send + 'static) {
        let (tx, wake, api) = (self.tx.clone(), self.wake.clone(), self.api.clone());
        thread::spawn(move || {
            let _ = tx.send(job(api));
            wake.wake();
        });
    }

    fn restore_sign_in(&mut self) {
        self.auth = Auth::Restoring;
        self.api_job(|api| Event::Restored(account::restore(&api)));
    }

    fn start_sign_in(&mut self) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.auth = Auth::SigningIn(cancel.clone());
        self.info(WAITING_FOR_BROWSER);
        self.api_job(move |api| Event::SignedIn(account::sign_in(&api, &cancel)));
    }

    fn stop_all(&mut self) {
        self.queue_runners.clear();
        let deadline = Instant::now() + Duration::from_secs(3);
        for run in &mut self.runs {
            run.stop();
        }
        for store in self.runs.iter().filter_map(|r| r.store.as_ref()) {
            let left = deadline.saturating_duration_since(Instant::now());
            let _ = store.closed.recv_timeout(left);
        }
    }

    fn leave_account(&mut self) {
        self.stop_all();
        self.store = Store {
            fetch: self.store.fetch,
            ..Store::default()
        };
        self.inbox = inbox_page::Inbox::after(&self.inbox);
        self.warning = None;
    }

    fn sign_out(&mut self, why: Option<String>) {
        self.leave_account();
        self.api.sign_out();
        self.auth = Auth::SignedOut;
        match why {
            Some(why) => self.error(format!("Signed out: {why}")),
            None => self.info("Signed out."),
        }
    }

    fn signed_in(&mut self, me: Me) {
        self.info(format!("Signed in as {}.", me.username));
        if me.api_version > API_VERSION {
            self.error("This launcher is too old for the server. Update it to run store scripts.");
        }
        self.auth = Auth::SignedIn(me);
        self.fetch_scripts();
    }

    fn scripts_loaded(
        &mut self,
        offset: usize,
        result: Result<crate::api::models::ScriptList, ApiError>,
    ) {
        match result {
            Ok(list) => {
                if offset == 0 {
                    self.store.scripts.clear();
                    self.store.contents.clear();
                }
                for script in list.scripts {
                    if self.store.scripts.iter().all(|known| known.id != script.id) {
                        self.store.scripts.push(script);
                    }
                }
                self.store
                    .scripts
                    .sort_by_cached_key(|script| (script.title.to_lowercase(), script.id.clone()));
                self.store.loaded = true;
                self.store.loading = list.more;
                if list.more {
                    self.fetch_script_page(offset + crate::api::SCRIPT_PAGE);
                }
            }
            Err(ApiError::SignedOut(why)) => {
                self.store.loading = false;
                self.sign_out(Some(why));
            }
            Err(error) => {
                self.store.loading = false;
                self.store.error = Some(format!("Couldn't load the scripts: {error}"));
            }
        }
    }

    fn fetch_script_content(&mut self, id: &str) {
        if self.store.contents.contains_key(id) {
            return;
        }
        self.store
            .contents
            .insert(id.to_owned(), crate::store::Content::Loading);
        let id = id.to_owned();
        self.api_job(move |api| Event::ScriptContent {
            result: api.content(&id),
            id,
        });
    }

    fn script_content_loaded(
        &mut self,
        id: String,
        result: Result<crate::api::models::ScriptContent, ApiError>,
    ) {
        let content = match result {
            Ok(found) => crate::store::Content::Loaded(found.content),
            Err(ApiError::SignedOut(why)) => return self.sign_out(Some(why)),
            Err(error) => {
                crate::store::Content::Failed(format!("Couldn't load the script's page: {error}"))
            }
        };
        self.store.contents.insert(id, content);
    }

    fn store_changed<T>(&mut self, result: Result<T, ApiError>, done: &str) -> bool {
        match result {
            Ok(_) => {
                self.store.redeem_result = Some((true, done.into()));
                self.fetch_scripts();
                true
            }
            Err(ApiError::SignedOut(why)) => {
                self.sign_out(Some(why));
                false
            }
            Err(error) => {
                self.store.redeem_result = Some((false, error.to_string()));
                false
            }
        }
    }

    fn start_failed(&mut self, title: &str, error: impl std::fmt::Display) {
        self.script_error(format!("Couldn't start {title}: {error}"));
        self.fetch_scripts();
    }

    fn fetch_scripts(&mut self) {
        self.store.loading = true;
        self.store.error = None;
        self.store.fetch += 1;
        self.fetch_script_page(0);
    }

    fn fetch_script_page(&self, offset: usize) {
        let (community, fetch) = (self.store.community, self.store.fetch);
        self.api_job(move |api| Event::Scripts {
            fetch,
            offset,
            result: api.script_page(community, offset),
        });
    }

    fn run_block(&self, target: Option<&Target>) -> Option<String> {
        if self
            .auth
            .me()
            .is_some_and(|me| me.api_version > API_VERSION)
        {
            return Some("Update the launcher to run store scripts.".into());
        }
        if self.starting.is_some() {
            return Some("A script is starting.".into());
        }
        if self.start_prompt.is_some() || self.warning.is_some() {
            return Some("Answer the open dialog first.".into());
        }
        target
            .is_none()
            .then(|| "This client needs the agent loaded and no script running.".into())
    }

    fn client_free(&self, target: &Target) -> bool {
        target.client.loaded.is_some()
            && target.client.foreign_bot.is_none()
            && target.client.is_64bit
            && !self.client_in_use(target.client.pid)
    }

    fn free_client(&self, pid: u32) -> Option<&Target> {
        self.targets
            .iter()
            .find(|t| t.client.pid == pid && self.client_free(t))
    }

    fn restart_refusal(&self, run: &Run) -> Option<String> {
        if run.agent {
            return Some("An agent started this run. Ask it to run the script again.".into());
        }
        if run.store.is_none() {
            return self.file_restart_refusal(run);
        }
        if self.auth.me().is_none() {
            return Some("Sign in to run store scripts.".into());
        }
        if let Some(why) = self.run_block(run.target.as_ref()) {
            return Some(why);
        }
        run.target
            .as_ref()
            .and_then(|t| self.free_client(t.client.pid))
            .is_none()
            .then(|| "Its client is gone or busy. Start it from a client's scripts page.".into())
    }

    fn file_restart_refusal(&self, run: &Run) -> Option<String> {
        if self.reload_prompt.is_some() || self.start_prompt.is_some() || self.warning.is_some() {
            return Some("Answer the open dialog first.".into());
        }
        run.target
            .as_ref()
            .is_some_and(|t| self.free_client(t.client.pid).is_none())
            .then(|| "Its client is gone or busy. Run it from a client's editor.".into())
    }

    fn restart_run(&mut self, id: u64) {
        let Some(run) = self.run_by_id(id) else {
            return;
        };
        let Some(store) = &run.store else {
            self.restart_file(id);
            return;
        };
        let (session_id, script_id, community) = (
            store.session_id.clone(),
            store.script_id.clone(),
            store.community,
        );
        let cached_revision = self
            .manifests
            .get(&script_id)
            .map(|(revision, _)| *revision);
        let proxied = self.proxied_target(run.target.as_ref());
        self.starting = run.target.as_ref().map(|t| t.client.pid);
        self.active_run = Some(id);
        self.log_tab = LogTab::Run(id);
        self.remember_form(id);
        let helper = self.settings.helper.clone();
        self.api_job(move |api| {
            let result = session::restart_quote(
                &api,
                std::path::Path::new(&helper),
                &session_id,
                &script_id,
                community,
                cached_revision,
            );
            let pinned = result
                .as_ref()
                .ok()
                .and_then(Option::as_ref)
                .and_then(|restart| restart.quoted.injector.as_ref().ok());
            let proxy_lost = quoted_proxy_lost(proxied.as_ref(), pinned);
            Event::RestartQuoted {
                run: id,
                result,
                proxy_lost,
            }
        });
    }

    fn proxied_target(&self, target: Option<&Target>) -> Option<(Target, Settings)> {
        target
            .filter(|target| self.assigned_proxies.name(target.client.pid).is_some())
            .map(|target| (target.clone(), self.settings.clone()))
    }

    fn restart_quoted(&mut self, id: u64, restart: session::Restart, proxy_lost: bool) {
        let session::Restart {
            mut script,
            quoted:
                session::Quoted {
                    me,
                    quote,
                    injector,
                },
            manifest,
        } = restart;
        self.refresh_me(me);
        let injector = match injector {
            Ok(injector) => injector,
            Err(error) => return self.script_error(format!("Couldn't restart: {error}")),
        };
        if let Some(fetched) = manifest {
            match injector::manifest::Manifest::parse(fetched.manifest) {
                Ok(manifest) => {
                    self.manifests
                        .insert(script.id.clone(), (fetched.revision, manifest));
                    script.revision = Some(fetched.revision);
                }
                Err(error) => return self.script_error(format!("Couldn't restart: {error}")),
            }
        }
        let Some((_, manifest)) = self.manifests.get(&script.id).cloned() else {
            return self.script_error("Couldn't restart: the script's settings couldn't be read.");
        };
        let Some(run) = self.run_by_id(id) else {
            return;
        };
        let (Some(old_price), Some(target)) =
            (run.store.as_ref().map(|s| s.price), run.target.clone())
        else {
            return;
        };
        let values = match (&manifest.settings, self.form_values(id)) {
            (None, _) => serde_json::json!({}),
            (Some(spec), Some((ran_with, values))) if *spec == ran_with => values,
            (Some(_), _) => {
                let title = script.title.clone();
                self.configure_store_script(script, target, &manifest);
                self.close_run(id);
                return self.script_error(format!(
                    "{title}'s settings changed since it last ran. Check them, then press Start."
                ));
            }
        };
        let start = PendingStart {
            script,
            target,
            replaces: Some(id),
            run: None,
            launch: Launch::with(values),
            injector,
            proxy_lost,
        };
        self.start_at_quote(start, Some(old_price), quote);
    }

    fn form_values(&self, id: u64) -> Option<(serde_json::Value, serde_json::Value)> {
        let form = self.run_by_id(id)?.form.as_ref()?;
        let layouts = self.layouts.get(&form.title).unwrap_or(&EMPTY_LAYOUTS);
        let crate::form::Outcome::Submitted(values) = form.submitted(layouts, &self.known_items)
        else {
            return None;
        };
        Some((form.spec().clone(), values))
    }

    fn quote_store_script(
        &mut self,
        script: StoreScript,
        target: Target,
        run: Option<u64>,
        values: serde_json::Value,
    ) {
        self.starting = Some(target.client.pid);
        let helper = self.settings.helper.clone();
        let proxied = self.proxied_target(Some(&target));
        self.api_job(move |api| {
            let result = session::quote(&api, std::path::Path::new(&helper), &script.id);
            let pinned = result
                .as_ref()
                .ok()
                .and_then(|quoted| quoted.injector.as_ref().ok());
            let proxy_lost = quoted_proxy_lost(proxied.as_ref(), pinned);
            Event::RunQuoted {
                result,
                script: Box::new(script),
                target: Box::new(target),
                run,
                values,
                proxy_lost,
            }
        });
    }

    fn open_store_script(&mut self, script: StoreScript, target: Target) {
        match script.revision.and_then(|revision| {
            self.manifests
                .get(&script.id)
                .filter(|(r, _)| *r == revision)
        }) {
            Some((_, manifest)) => {
                let manifest = manifest.clone();
                self.configure_store_script(script, target, &manifest);
            }
            None => {
                self.starting = Some(target.client.pid);
                let id = script.id.clone();
                self.api_job(move |api| Event::ManifestFetched {
                    result: api.manifest(&id),
                    script: Box::new(script),
                    target: Box::new(target),
                });
            }
        }
    }

    fn manifest_fetched(
        &mut self,
        script: StoreScript,
        target: Target,
        fetched: crate::api::models::ScriptManifest,
    ) {
        match injector::manifest::Manifest::parse(fetched.manifest) {
            Ok(manifest) => {
                self.manifests
                    .insert(script.id.clone(), (fetched.revision, manifest.clone()));
                let script = StoreScript {
                    revision: Some(fetched.revision),
                    ..script
                };
                self.configure_store_script(script, target, &manifest);
            }
            Err(error) => self.start_failed(&script.title, error),
        }
    }

    fn configure_store_script(
        &mut self,
        script: StoreScript,
        target: Target,
        manifest: &injector::manifest::Manifest,
    ) {
        let Some(spec) = manifest.settings.clone() else {
            return self.quote_store_script(script, target, None, serde_json::json!({}));
        };
        let title = script.title.clone();
        let id = self.next_run_id();
        let mut run = Run::new(id, title.clone(), None, Some(target), None, &self.settings);
        run.source = Some(Source::Store(script));
        run.form = Some(self.settings_form(spec, &title));
        run.info(format!(
            "Set up {title}, then press Start. Nothing is billed until it starts."
        ));
        self.add_run(run);
    }

    fn settings_form(&self, spec: serde_json::Value, title: &str) -> crate::form::Form {
        let mut form = crate::form::Form::new(spec, self.remembered_forms.get(title));
        form.title = title.to_owned();
        form
    }

    fn refresh_me(&mut self, me: Me) {
        if let Some(current) = self.auth.me_mut() {
            *current = me;
        }
    }

    fn start_at_quote(&mut self, start: PendingStart, old_price: Option<i64>, quote: Quote) {
        let microcredits = self.auth.me().map_or(0, |me| me.microcredits);
        let target = self.free_client(start.target.client.pid).cloned();
        let refusal = session::start_block(&start.script, &quote, microcredits);
        let (Some(target), None) = (target, refusal.as_ref()) else {
            let why = refusal.unwrap_or_else(|| "Its client is gone or busy.".into());
            self.script_error(format!("Couldn't start {}: {why}", start.script.title));
            return;
        };
        let asks = session::asks_first(old_price, &quote) || start.proxy_lost;
        let start = PendingStart { target, ..start };
        if asks {
            self.start_prompt = Some(StartPrompt {
                start,
                price: quote.price,
                fee: quote.fee,
                nth: quote.rank + 1,
                old_price: old_price.filter(|old| *old != quote.price),
            });
        } else {
            self.confirm_store_script(start);
        }
    }

    fn start_store_script(&mut self, start: PendingStart) {
        let PendingStart {
            script,
            target,
            replaces,
            run,
            launch,
            injector,
            proxy_lost: _,
        } = start;
        let pid = target.client.pid;
        self.starting = Some(pid);
        self.info(format!("Starting {}…", script.title));
        let warned = script.community.then_some(script.revision).flatten();
        let (settings, cursor) = (self.settings.clone(), self.cursor);
        self.api_job(move |api| {
            let bundled = std::path::PathBuf::from(&settings.helper);
            let swap =
                |pinned: &crate::injectors::Pinned| swap_agent(&target, &settings, &cursor, pinned);
            let result = session::prepare(
                &api,
                &script,
                warned,
                &session::Start {
                    injector: &injector,
                    bundled: &bundled,
                    swap_agent: &swap,
                },
            );
            Event::StoreStarted {
                pid,
                script: Box::new(script),
                replaces,
                run,
                launch: Box::new(launch),
                result,
            }
        });
    }

    fn run(&self) -> Option<&Run> {
        self.active_run.and_then(|id| self.run_by_id(id))
    }

    fn run_mut(&mut self) -> Option<&mut Run> {
        run_in(&mut self.runs, self.active_run)
    }

    fn run_by_id(&self, id: u64) -> Option<&Run> {
        self.runs.iter().find(|r| r.id == id)
    }

    fn run_by_id_mut(&mut self, id: u64) -> Option<&mut Run> {
        run_in(&mut self.runs, Some(id))
    }

    fn run_by_session(&mut self, session_id: &str) -> Option<&mut Run> {
        self.runs
            .iter_mut()
            .find(|r| r.session_id() == Some(session_id))
    }

    fn store_runs(&self) -> impl Iterator<Item = &StoreRun> {
        self.runs
            .iter()
            .filter(|r| r.is_running())
            .filter_map(|r| r.store.as_ref())
    }

    fn client_in_use(&self, pid: u32) -> bool {
        let pending = [
            self.start_prompt.as_ref().map(|prompt| &prompt.start),
            self.warning.as_ref(),
        ];
        self.starting == Some(pid)
            || self.queue_runners.iter().any(|r| r.pid == pid)
            || pending
                .into_iter()
                .flatten()
                .any(|start| start.target.client.pid == pid)
            || self
                .runs
                .iter()
                .any(|r| r.is_running() && r.target.as_ref().is_some_and(|t| t.client.pid == pid))
    }

    fn add_run(&mut self, run: Run) {
        self.active_run = Some(run.id);
        self.log_tab = LogTab::Run(run.id);
        self.page = Page::Run(if run.is_configuring() && run.form.is_some() {
            RunPage::Tools(ToolsTab::Settings)
        } else {
            RunPage::Overview
        });
        self.runs.push(run);
        self.sidebar_open = false;
    }

    fn drive_xp(&mut self) {
        let now = Instant::now();
        let mut reads = Vec::new();
        for run in &mut self.runs {
            if !run.is_running() {
                continue;
            }
            self.wake.wake_after(Duration::from_secs(1));
            let Some(target) = run.loaded_target() else {
                continue;
            };
            if run.xp_reading || now < run.xp_next {
                self.wake.wake_after(
                    run.xp_next
                        .saturating_duration_since(now)
                        .max(Duration::from_millis(250)),
                );
                continue;
            }
            reads.push((run.id, target.clone()));
            run.xp_reading = true;
        }
        for (id, target) in reads {
            self.background(move |settings| Event::XpState {
                run: id,
                result: backend::state(&target, &settings),
            });
        }
    }

    fn watch_agent_runs(&mut self) {
        use crate::agent_runs::Entry;
        let now = Instant::now();
        if self.runs.iter().any(|r| r.agent && r.is_running()) {
            self.wake.wake_after(crate::agent_runs::POLL_EVERY);
        }
        let Some(seen) = self.agent_watch.poll(now) else {
            return;
        };
        for crate::agent_runs::Seen { file, entry } in seen {
            match entry {
                Entry::Start {
                    pid,
                    title,
                    history,
                } => {
                    let Some(target) = self.target_of(pid).cloned() else {
                        self.agent_watch.rewind(&file);
                        continue;
                    };
                    let id = self.next_run_id();
                    let mut run = Run::new(id, title, None, Some(target), None, &self.settings);
                    run.agent = true;
                    run.history = history;
                    run.source = Some(Source::Agent);
                    run.info("An agent started this run.");
                    self.runs.push(run);
                    self.agent_files.insert(file, id);
                }
                Entry::Line { text } => {
                    if let Some(run) = self.agent_run(&file) {
                        run.info(text);
                    }
                }
                Entry::End { error, stopped } => {
                    if let Some(run) = self.agent_run(&file) {
                        run.end_agent_run(error.map_or(Ok(()), Err), stopped);
                    }
                }
            }
        }
        for run in self.runs.iter_mut().filter(|r| r.agent && r.is_running()) {
            if run
                .target
                .as_ref()
                .is_some_and(|target| !crate::script::client_held(target))
            {
                run.end_agent_run(
                    Err("The agent's run ended without saying how.".into()),
                    false,
                );
            }
        }
        let forgotten: Vec<u64> = self
            .runs
            .iter()
            .filter(|r| r.agent && !r.history && !r.is_running())
            .map(|r| r.id)
            .collect();
        for id in forgotten {
            self.agent_files.retain(|_, run| *run != id);
            self.close_run(id);
        }
    }

    fn receive_layouts(&mut self) {
        if self.layouts_unreadable || self.layouts_checked.elapsed() < crate::agent_runs::POLL_EVERY
        {
            return;
        }
        self.layouts_checked = Instant::now();
        let mut stored = false;
        for delivery in crate::layouts::receive() {
            match delivery {
                Ok(delivery) => {
                    let kind = delivery.layout.kind().label().to_lowercase();
                    let name = delivery.layout.name().to_owned();
                    let script = delivery.script.clone();
                    let replaced = crate::layouts::store(&mut self.layouts, delivery);
                    let verb = if replaced { "replaced" } else { "saved" };
                    self.info(format!(
                        "An agent {verb} the {kind} layout {name} for {script}."
                    ));
                    stored = true;
                }
                Err(error) => self.error(error),
            }
        }
        if stored {
            self.save();
        }
    }

    fn agent_run(&mut self, file: &std::path::Path) -> Option<&mut Run> {
        let id = *self.agent_files.get(file)?;
        self.run_by_id_mut(id)
    }

    fn script_host(&self) -> crate::script::Host {
        crate::script::Host {
            wake: self.wake.clone(),
            accounts: self.accounts.clone(),
            whitelist: self.http_whitelist.clone(),
            prices_url: self.api.config().prices_url.clone(),
        }
    }

    fn keep_session(
        &self,
        session_id: String,
        process: crate::script::Process,
        interval: Duration,
    ) -> Receiver<()> {
        let (tx, wake, api) = (self.tx.clone(), self.wake.clone(), self.api.clone());
        let (closing, closed) = channel();
        thread::spawn(move || {
            let _closing: Sender<()> = closing;
            session::keep(&api, &session_id, &process, interval, |kept| {
                let session_id = session_id.clone();
                let _ = tx.send(match kept {
                    Kept::Beat(beat) => Event::Heartbeat { session_id, beat },
                    Kept::Stop { reason, sign_out } => Event::SessionStopped {
                        session_id,
                        reason,
                        sign_out,
                    },
                    Kept::Ended(result) => Event::SessionEnded(result),
                });
                wake.wake();
            });
        });
        closed
    }

    fn confirm_store_script(&mut self, start: PendingStart) {
        let script = &start.script;
        let confirmed = script
            .revision
            .is_some_and(|revision| self.confirmed.has(&script.id, revision));
        if script.community && !confirmed {
            self.warning = Some(start);
        } else {
            self.start_store_script(start);
        }
    }

    fn fetch_sessions_if_stale(&mut self) {
        if self.feedback.stale(Instant::now()) {
            self.fetch_sessions();
        }
    }

    fn fetch_sessions(&mut self) {
        self.feedback.loading = true;
        self.api_job(|api| Event::RecentSessions(api.recent_sessions()));
    }

    fn apply_feedback_actions(&mut self, actions: Vec<feedback::Action>) {
        for action in actions {
            match action {
                feedback::Action::Refresh => self.fetch_sessions(),
                feedback::Action::Score { session_id, score } => self.api_job(move |api| {
                    let result = api.score_session(&session_id, score);
                    Event::Scored { session_id, result }
                }),
                feedback::Action::Report {
                    session_id,
                    kind,
                    target,
                    description,
                } => self.send_report(session_id, kind, target, description),
                feedback::Action::ReportClient { kind, description } => {
                    self.send_client_report(kind, description)
                }
            }
        }
    }

    fn versions(&self, run: Option<&Run>) -> feedback::Versions {
        feedback::Versions {
            agent: run
                .and_then(|r| r.target.as_ref())
                .and_then(|t| t.client.version.clone())
                .or_else(|| self.agent_version.clone()),
            gpu: self.gpu.clone(),
        }
    }

    fn send_client_report(&mut self, kind: ReportKind, description: String) {
        let versions = self.versions(None);
        let bug = kind == ReportKind::Bug;
        let diagnostics =
            bug.then(|| feedback::diagnostics(&versions, self.settings.include_system_info));
        let mut names: Vec<String> = self.runs.iter().flat_map(|r| r.names.clone()).collect();
        names.extend(crate::script::read(&self.accounts).names());
        let log = bug.then(|| feedback::scrubbed_log(&self.loader_log.texts(), &names));
        let loaded: Vec<Target> = self
            .targets
            .iter()
            .filter(|t| t.client.loaded.is_some())
            .cloned()
            .collect();
        let (tx, wake, api, settings) = (
            self.tx.clone(),
            self.wake.clone(),
            self.api.clone(),
            self.settings.clone(),
        );
        thread::spawn(move || {
            let agent_log = bug
                .then(|| feedback::read_agent_log(&loaded, &settings, &names))
                .flatten();
            let report = crate::api::models::Report {
                kind,
                target: None,
                description,
                log: log.filter(|log| !log.is_empty()),
                agent_log,
                snapshot: None,
                diagnostics,
                settings: None,
            };
            let result = api
                .report_client(&report)
                .map(|_| ())
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Reported {
                session_id: feedback::CLIENT.to_owned(),
                kind,
                result,
            });
            wake.wake();
        });
    }

    fn send_report(
        &mut self,
        session_id: String,
        kind: ReportKind,
        target: ReportTarget,
        description: String,
    ) {
        let run = self
            .runs
            .iter()
            .find(|r| r.session_id() == Some(session_id.as_str()));
        let versions = self.versions(run);
        let bug = kind == ReportKind::Bug;
        let diagnostics =
            bug.then(|| feedback::diagnostics(&versions, self.settings.include_system_info));
        let (tx, wake, api, settings) = (
            self.tx.clone(),
            self.wake.clone(),
            self.api.clone(),
            self.settings.clone(),
        );
        let live = run.filter(|r| bug && r.is_running()).map(|r| {
            (
                r.log.texts(),
                r.names.clone(),
                r.loaded_target().cloned(),
                r.form_sent.clone(),
            )
        });
        thread::spawn(move || {
            let report = match live {
                Some((log, mut names, client, values)) => {
                    let snapshot = client
                        .as_ref()
                        .and_then(|client| feedback::read_snapshot(client, &settings, &mut names));
                    let agent_log = feedback::read_agent_log(client.as_slice(), &settings, &names);
                    crate::api::models::Report {
                        agent_log,
                        ..feedback::report(
                            Some(target),
                            description,
                            &log,
                            &names,
                            snapshot,
                            values.as_ref(),
                            diagnostics,
                        )
                    }
                }
                None => {
                    let record = bug.then(|| feedback::load_record(&session_id)).flatten();
                    crate::api::models::Report {
                        kind,
                        target: Some(target),
                        description,
                        log: record
                            .as_ref()
                            .map(|r| r.log.clone())
                            .filter(|log| !log.is_empty()),
                        agent_log: record.as_ref().and_then(|r| r.agent_log.clone()),
                        snapshot: record.as_ref().and_then(|r| r.snapshot.clone()),
                        diagnostics,
                        settings: record.and_then(|r| r.settings),
                    }
                }
            };
            let result = api
                .report_session(&session_id, &report)
                .map(|_| ())
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Reported {
                session_id,
                kind,
                result,
            });
            wake.wake();
        });
    }

    fn keep_run_record(&mut self, index: usize) {
        let run = &self.runs[index];
        let Some(session_id) = run.session_id().map(str::to_owned) else {
            return;
        };
        let title = run.title.clone();
        let (log, mut names, target, values) = (
            run.log.texts(),
            run.names.clone(),
            run.loaded_target().cloned(),
            run.form_sent.clone(),
        );
        self.feedback.fetched_at = None;
        self.background(move |settings| {
            let snapshot = target
                .as_ref()
                .and_then(|target| feedback::read_snapshot(target, &settings, &mut names));
            let log = feedback::scrubbed_log(&log, &names);
            let agent_log = feedback::read_agent_log(target.as_slice(), &settings, &names);
            let record = feedback::Record {
                session_id,
                title,
                log,
                agent_log,
                snapshot,
                settings: feedback::scrubbed_settings(values.as_ref(), &names),
                ended_at: crate::paths::unix_secs(),
            };
            Event::RunKept(feedback::store_record(&record))
        });
    }

    fn start_in_progress(&self) -> bool {
        self.runs.iter().any(|run| run.ended.is_none()) || self.start_pending()
    }

    fn start_pending(&self) -> bool {
        self.starting.is_some() || self.start_prompt.is_some() || self.warning.is_some()
    }

    fn update_failed(&mut self, error: String) {
        self.error(error.clone());
        self.update_state = UpdateState::Failed(error);
    }

    fn can_update(&mut self) -> bool {
        let alone = self.instance.alone();
        if !alone {
            self.update_failed(
                "Another VOLCREN window is open. Close it to update, so the update doesn't replace the files it runs from.".into(),
            );
        }
        alone
    }

    fn start_update(&mut self, release: update::Release) {
        if !self.can_update() {
            return;
        }
        let progress = Arc::new(update::Progress::default());
        self.update_state = UpdateState::Downloading(progress.clone());
        let repaint = self.wake.clone();
        self.api_job(move |api| {
            let result = update::prepare(&api, &release, &progress, &|| {
                repaint.wake();
            });
            Event::UpdatePrepared { progress, result }
        });
    }

    fn apply_update(&mut self, prepared: &update::Prepared) {
        if !self.can_update() {
            return;
        }
        match update::apply(prepared) {
            Ok(()) => {
                self.update_state = UpdateState::Installing;
                self.quit = true;
            }
            Err(error) => self.update_failed(error),
        }
    }

    fn version_text(&self) -> String {
        let mut text = format!("Version {}", update::VERSION);
        if let Some(available) = &self.update
            && available.kind == update::Kind::Dev
        {
            text.push_str(&format!(
                "\nVersion {} is available. Development build: updates aren't installed here.",
                available.release.version
            ));
        }
        text
    }

    fn info(&mut self, text: impl Into<String>) {
        self.loader_log.push(false, text.into());
    }

    fn error(&mut self, text: impl Into<String>) {
        self.loader_log.push(true, text.into());
    }

    fn script_log(&mut self, error: bool, text: impl Into<String>) {
        match self.run_mut() {
            Some(run) => run.log.push(error, text.into()),
            None => self.loader_log.push(error, text.into()),
        }
    }

    fn script_info(&mut self, text: impl Into<String>) {
        self.script_log(false, text);
    }

    fn script_error(&mut self, text: impl Into<String>) {
        self.script_log(true, text);
    }

    fn spawn(&mut self, job: impl FnOnce(Settings) -> Event + Send + 'static) {
        self.busy = true;
        self.background(job);
    }

    fn background(&self, job: impl FnOnce(Settings) -> Event + Send + 'static) {
        let (tx, wake, settings) = (self.tx.clone(), self.wake.clone(), self.settings.clone());
        thread::spawn(move || {
            let _ = tx.send(job(settings));
            wake.wake();
        });
    }

    fn tiles_ui(&mut self) {
        let mut layers: Vec<String> = DEV_LAYERS
            .iter()
            .zip(&self.dev.toggles)
            .filter(|(_, on)| **on)
            .filter_map(|(layer, _)| layer.map(str::to_owned))
            .collect();
        if self.widget_inspector_showing() {
            layers.extend(self.dev.widgets.highlight_layers());
        }
        let Some(target) = (!layers.is_empty())
            .then(|| loaded_in(&self.targets, self.dev.pid))
            .flatten()
        else {
            self.dev.tiles = None;
            return;
        };
        if self
            .dev
            .tiles
            .as_ref()
            .is_some_and(|worker| worker.pid != target.client.pid)
        {
            self.dev.tiles = None;
        }
        match &self.dev.tiles {
            Some(worker) => {
                if let Ok(mut current) = worker.layers.lock()
                    && *current != layers
                {
                    *current = layers;
                }
            }
            None => {
                self.dev.tiles = Some(TilesWorker::start(
                    self.wake.clone(),
                    self.tx.clone(),
                    target.clone(),
                    self.settings.clone(),
                    layers,
                ))
            }
        }
    }

    fn poll_packets(&mut self) {
        if !self.dev.packets.capture {
            return;
        }
        let Some(target) = loaded_in(&self.targets, self.dev.pid) else {
            return;
        };
        let now = Instant::now();
        self.wake.wake_after(crate::packets::POLL_EVERY);
        if self.dev.packets.wants_layouts(target.client.pid, now) {
            self.dev.packets.start_layouts(target.client.pid);
            let (pid, target) = (target.client.pid, target.clone());
            self.background(move |settings| Event::PacketLayouts {
                pid,
                result: backend::packet_layouts(&target, &settings),
            });
        }
        if !self.dev.packets.due(target.client.pid, now) {
            return;
        }
        let (pid, since) = (target.client.pid, self.dev.packets.start(target.client.pid));
        let target = target.clone();
        self.background(move |settings| Event::Packets {
            pid,
            result: backend::packets(&target, &settings, since),
        });
    }

    fn poll_vars(&mut self) {
        if !self.dev.vars.enabled {
            return;
        }
        let Some(target) = loaded_in(&self.targets, self.dev.pid) else {
            return;
        };
        let now = Instant::now();
        self.wake.wake_after(crate::vars::POLL_EVERY);
        if !self.dev.vars.due(target.client.pid, now) {
            return;
        }
        let pid = target.client.pid;
        let crate::vars::Request {
            previous,
            known,
            varc_since,
        } = self.dev.vars.start(pid);
        let target = target.clone();
        self.background(move |settings| {
            let tick_count = || {
                backend::state(&target, &settings)
                    .ok()
                    .and_then(|state| state.tick_count)
            };
            let read = || -> Result<crate::vars::Poll, String> {
                let varps = backend::varps(&target, &settings)?;
                let (mut tick, mut varbits) = (None, Vec::new());
                if let (Some(varps), Some(previous)) = (&varps, &previous) {
                    let changed = crate::vars::Inspector::unknown(previous, varps, &known);
                    if previous != varps {
                        tick = tick_count();
                    }
                    for varp in changed {
                        varbits.push((varp, backend::varbits_of(&target, &settings, varp)?));
                    }
                }
                let (varcs, varc_error) =
                    match backend::varc_changes(&target, &settings, varc_since) {
                        Ok(page) => (page, None),
                        Err(error) => (
                            injector::VarcPage {
                                next: varc_since,
                                ..Default::default()
                            },
                            Some(error),
                        ),
                    };
                if tick.is_none() && !varcs.changes.is_empty() {
                    tick = tick_count();
                }
                Ok(crate::vars::Poll {
                    varps,
                    tick,
                    varbits,
                    varcs,
                    varc_error,
                })
            };
            Event::Vars {
                pid,
                result: read(),
            }
        });
    }

    fn poll_widget_mouse(&mut self) {
        if !self.dev.widgets.follow_mouse || !self.widget_inspector_showing() {
            return;
        }
        let Some(target) = loaded_in(&self.targets, self.dev.pid) else {
            return;
        };
        self.wake.wake_after(crate::widgets::FOLLOW_EVERY);
        if !self.dev.widgets.follow_due(Instant::now()) {
            return;
        }
        let (pid, target) = (target.client.pid, target.clone());
        self.background(move |settings| {
            let result = backend::connection(&target, &settings).map(|connection| {
                connection
                    .filter(|c| c.mouse_x >= 0 && c.mouse_y >= 0)
                    .map(|c| (c.mouse_x, c.mouse_y))
            });
            Event::WidgetMouse { pid, result }
        });
    }

    fn refresh_widgets(&mut self, target: Target) {
        let pid = target.client.pid;
        self.dev.widgets.start(pid);
        let known = self.dev.widgets.known_groups();
        self.background(move |settings| {
            let read = || -> Result<crate::widgets::Poll, String> {
                let tree = backend::widget_tree(&target, &settings)?;
                let mut groups: Vec<i32> = tree
                    .widgets
                    .iter()
                    .map(|w| w.widget.group)
                    .filter(|group| !known.contains(group))
                    .collect();
                groups.sort_unstable();
                groups.dedup();
                let names = if groups.is_empty() {
                    Vec::new()
                } else {
                    let names = backend::game_val_names(
                        &target,
                        &settings,
                        crate::widgets::INTERFACE_GAME_VAL,
                        &groups,
                    )?;
                    paired(&groups, names)
                };
                Ok(crate::widgets::Poll { tree, names })
            };
            Event::Widgets {
                pid,
                result: read(),
            }
        });
    }

    fn poll_script_log(&mut self) {
        if !self.dev.script_inspector.enabled {
            return;
        }
        let Some(target) = loaded_in(&self.targets, self.dev.pid) else {
            return;
        };
        let now = Instant::now();
        self.wake.wake_after(crate::script_log::POLL_EVERY);
        if !self.dev.script_inspector.due(target.client.pid, now) {
            return;
        }
        let (pid, since) = (
            target.client.pid,
            self.dev.script_inspector.start(target.client.pid),
        );
        let target = target.clone();
        self.background(move |settings| Event::ScriptRuns {
            pid,
            result: backend::script_runs(&target, &settings, since)
                .map(|page| crate::script_log::Poll { page }),
        });
    }

    fn poll_inventory(&mut self) {
        if !self.dev.inventory.enabled {
            return;
        }
        let Some(target) = loaded_in(&self.targets, self.dev.pid) else {
            return;
        };
        let now = Instant::now();
        if let Some(wait) = self.dev.inventory.retry_in(now) {
            self.wake.wake_after(wait);
        }
        if !self.dev.inventory.due(target.client.pid, now) {
            return;
        }
        let pid = target.client.pid;
        let crate::inventory::Request {
            since,
            known_containers,
            known_items,
        } = self.dev.inventory.start(pid);
        let target = target.clone();
        self.background(move |settings| {
            let read = || -> Result<crate::inventory::Poll, String> {
                let (page, baseline) = match since {
                    Some(since) => (
                        backend::item_changes(
                            &target,
                            &settings,
                            since,
                            crate::inventory::WAIT_FOR_CHANGE,
                        )?,
                        None,
                    ),
                    None => {
                        let page = backend::item_changes(
                            &target,
                            &settings,
                            injector::ITEM_CHANGES_NOW,
                            Duration::ZERO,
                        )?;
                        (page, Some(backend::item_containers(&target, &settings)?))
                    }
                };
                let missing = |known: &[i32], mut ids: Vec<i32>| {
                    ids.retain(|id| *id >= 0 && !known.contains(id));
                    ids.sort_unstable();
                    ids.dedup();
                    ids
                };
                let mut containers: Vec<i32> =
                    page.changes.iter().map(|change| change.container).collect();
                let mut items: Vec<i32> = page
                    .changes
                    .iter()
                    .flat_map(|change| [change.old_item, change.new_item])
                    .collect();
                for (id, held) in baseline.iter().flatten() {
                    containers.push(*id);
                    items.extend(held.iter().map(|item| item.id));
                }
                let new_containers = missing(&known_containers, containers);
                let new_items = missing(&known_items, items);
                let container_names = if new_containers.is_empty() {
                    Vec::new()
                } else {
                    paired(
                        &new_containers,
                        backend::game_val_names(
                            &target,
                            &settings,
                            crate::inventory::INV_GAME_VAL,
                            &new_containers,
                        )?,
                    )
                };
                let (item_names, stackable) = if new_items.is_empty() {
                    (Vec::new(), Vec::new())
                } else {
                    crate::layouts::item_info(&target, &settings, &new_items)?
                };
                Ok(crate::inventory::Poll {
                    page,
                    baseline,
                    container_names,
                    item_names,
                    stackable,
                })
            };
            Event::Inventory {
                pid,
                result: read(),
            }
        });
    }

    fn poll_icons(&mut self) {
        let now = Instant::now();
        if let Some(wait) = self.icons.retry_in(now) {
            self.wake.wake_after(wait);
        }
        if !self.icons.due(now) {
            return;
        }
        let Some(target) = self.icon_target().cloned() else {
            return;
        };
        let batch = self.icons.start();
        self.background(move |settings| {
            let mut pictures = Vec::new();
            let mut read = || -> Result<(), String> {
                if !batch.items.is_empty() {
                    let images = backend::item_icons(&target, &settings, &batch.items)?;
                    pictures.extend(
                        batch
                            .items
                            .iter()
                            .map(|r| crate::icons::Key::Item(*r))
                            .zip(images),
                    );
                }
                if !batch.sprites.is_empty() {
                    let images = backend::sprites(&target, &settings, &batch.sprites)?;
                    pictures.extend(
                        batch
                            .sprites
                            .iter()
                            .map(|id| crate::icons::Key::Sprite(*id))
                            .zip(images),
                    );
                }
                Ok(())
            };
            let error = read().err();
            Event::Icons { pictures, error }
        });
    }

    fn scan(&mut self) {
        self.scanning = true;
        self.last_scan = Instant::now();
        self.background(|settings| Event::Scanned(backend::scan(&settings)));
    }

    fn rescan_when_due(&mut self) {
        let due = self.last_scan + RESCAN_EVERY;
        if !self.scanning && Instant::now() >= due {
            self.scan();
        }
        self.wake.wake_after(
            due.saturating_duration_since(Instant::now())
                .max(RESCAN_EVERY / 4),
        );
    }

    fn unload(&mut self, target: Target) {
        let pid = target.client.pid;
        self.info(format!("Unloading agent from {pid}…"));
        self.spawn(move |settings| Event::Unloaded {
            pid,
            result: backend::unload(&target, &settings),
        });
    }

    fn set_cursor(&mut self, target: Target) {
        let pid = target.client.pid;
        let cursor = self.cursor;
        self.background(move |settings| Event::Done {
            pid,
            what: "Setting the cursor",
            result: backend::set_cursor(&target, &settings, &cursor),
        });
    }

    fn load(&mut self, target: Target) {
        let pid = target.client.pid;
        self.info(format!("Loading into {pid}…"));
        let cursor = self.cursor;
        let proxy = self.client_proxy(pid);
        self.spawn(move |settings| Event::Loaded {
            pid,
            result: proxy
                .map_or(Ok(()), |proxy| {
                    backend::set_proxy(&target, &settings, Some(&proxy)).map(drop)
                })
                .and_then(|()| backend::load(&target, &settings, &cursor)),
        });
    }

    fn load_current_agent_back(&mut self, pid: u32) {
        let pinned = self
            .runs
            .iter()
            .rev()
            .find(|run| run.pid() == Some(pid))
            .is_some_and(|run| run.injector.is_some() && !run.is_running());
        if !pinned {
            return;
        }
        if let Some(target) = self.target_of(pid).cloned() {
            self.info(format!("Loading the current agent back into {pid}…"));
            self.load(target);
        }
    }

    fn read_state(&mut self, target: Target, read: Read) {
        let pid = target.client.pid;
        if read.is_varp() {
            self.spawn(move |settings| Event::Varps {
                pid,
                read,
                result: backend::varps(&target, &settings),
            });
            return;
        }
        self.spawn(move |settings| Event::State {
            pid,
            read,
            result: backend::state(&target, &settings),
        });
    }

    fn poll_hider(&mut self) {
        let Page::Development(pid, DevTab::EntityHider) = self.page else {
            return;
        };
        let Some(target) = self
            .target_of(pid)
            .filter(|t| t.client.loaded.is_some() && t.client.version == self.agent_version)
            .cloned()
        else {
            self.hiders.forget(pid);
            return;
        };
        let now = Instant::now();
        match self.hiders.due(now) {
            Some(wait) if wait.is_zero() => {}
            Some(wait) => {
                self.wake.wake_after(wait);
                return;
            }
            None => return,
        }
        let asked_at = self.hiders.poll(now);
        self.wake.wake_after(crate::hider::POLL_EVERY);
        self.background(move |settings| Event::Hider {
            pid,
            asked_at,
            polled: true,
            result: backend::hider(&target, &settings),
        });
    }

    fn set_hider(&mut self, pid: u32, mask: u64) {
        let Some(target) = self.target_of(pid).cloned() else {
            return;
        };
        let asked_at = self.hiders.change();
        self.background(move |settings| Event::Hider {
            pid,
            asked_at,
            polled: false,
            result: backend::set_hider(&target, &settings, mask),
        });
    }

    fn poll_proxy(&mut self) {
        let Page::Client(pid) = self.page else {
            return;
        };
        if self.assigned_proxies.name(pid).is_none() {
            return;
        }
        let Some(target) = self.target_of(pid).cloned() else {
            return;
        };
        if let Some(wait) = self.assigned_proxies.due(Instant::now()) {
            self.wake.wake_after(wait);
            return;
        }
        self.wake.wake_after(crate::proxies::POLL_EVERY);
        self.background(move |settings| Event::Proxy {
            pid,
            set: false,
            result: backend::proxy(&target, &settings),
        });
    }

    fn client_proxy(&self, pid: u32) -> Option<injector::Proxy> {
        self.assigned_proxies
            .name(pid)
            .and_then(|name| self.proxies.named(name))
            .map(crate::proxies::Saved::proxy)
    }

    fn set_client_proxy(&mut self, pid: u32, name: Option<String>) {
        let Some(target) = self.target_of(pid).cloned() else {
            return;
        };
        let proxy = name
            .as_deref()
            .and_then(|name| self.proxies.named(name))
            .map(crate::proxies::Saved::proxy);
        if name.is_some() && proxy.is_none() {
            return;
        }
        self.assigned_proxies.assign(pid, name);
        self.background(move |settings| Event::Proxy {
            pid,
            set: true,
            result: backend::set_proxy(&target, &settings, proxy.as_ref()),
        });
    }

    fn proxies_changed(&mut self, change: crate::proxies::Change) {
        let crate::proxies::Change::Saved { was, saved } = change;
        if let Some(was) = was {
            self.assigned_proxies.rename(&was, &saved.name);
        }
        for pid in self.assigned_proxies.users_of(&saved.name) {
            self.set_client_proxy(pid, Some(saved.name.clone()));
        }
    }

    fn set_display_name(&mut self, target: Target) {
        let pid = target.client.pid;
        let name = self.display_name.trim().to_owned();
        self.spawn(move |settings| {
            let result = backend::set_display_name(&target, &settings, &name);
            Event::Name { pid, name, result }
        });
    }

    fn handle_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            if !matches!(
                event,
                Event::Tiles { .. }
                    | Event::XpState { .. }
                    | Event::AccountName(_)
                    | Event::HouseRead { .. }
                    | Event::Packets { .. }
                    | Event::PacketLayouts { .. }
                    | Event::Vars { .. }
                    | Event::AgentLog { .. }
                    | Event::ScriptRuns { .. }
                    | Event::Inventory { .. }
                    | Event::Icons { .. }
                    | Event::LayoutRead { .. }
                    | Event::Widgets { .. }
                    | Event::WidgetMouse { .. }
                    | Event::Scanned(_)
                    | Event::Hider { .. }
                    | Event::Proxy { .. }
            ) {
                self.busy = false;
            }
            match event {
                Event::Scanned(scan) => {
                    self.scanning = false;
                    self.targets = scan.targets;
                    if scan.errors.is_empty() {
                        let alive: Vec<u32> = self.targets.iter().map(|t| t.client.pid).collect();
                        self.assigned_proxies.retain(|pid| alive.contains(&pid));
                    }
                    self.agent_version = scan.agent_version;
                    for error in &scan.errors {
                        if !self.scan_errors.contains(error) {
                            self.error(error.clone());
                        }
                    }
                    self.scan_errors = scan.errors;
                    self.forget_gone_clients();
                }
                Event::Loaded { pid, result } => {
                    match result {
                        Ok(report) => {
                            self.report(pid, report);
                        }
                        Err(error) => self.error(format!("Loading into {pid} failed: {error}")),
                    }
                    self.scan();
                }
                Event::Unloaded { pid, result } => {
                    match result {
                        Ok(()) => self.info(format!("Unloaded agent from {pid}.")),
                        Err(error) => self.error(format!("Unloading agent from {pid} failed: {error}")),
                    }
                    self.scan();
                }
                Event::Tiles { pid, result } => {
                    if let (Err(error), Some(dev)) = (result, self.dev_of(pid)) {
                        dev.tiles = None;
                        for (on, layer) in dev.toggles.iter_mut().zip(DEV_LAYERS) {
                            if layer.is_some() {
                                *on = false;
                            }
                        }
                        self.error(format!("Scene tiles in {pid} failed: {error}"));
                    }
                }
                Event::Restored(result) => match result {
                    Ok(Some(me)) => self.signed_in(me),
                    Ok(None) => self.auth = Auth::SignedOut,
                    Err(error) => {
                        self.auth = Auth::SignedOut;
                        if let ApiError::SignedOut(why) = &error {
                            self.error(format!("Your saved sign-in is no longer valid: {why}"));
                        } else {
                            self.error(format!("Couldn't sign in with the saved session: {error}"));
                        }
                    }
                },
                Event::SignedIn(result) => match result {
                    Ok(me) => self.signed_in(me),
                    Err(error) => {
                        self.auth = Auth::SignedOut;
                        self.error(error);
                    }
                },
                Event::Impersonated(result) => self.impersonated(result),
                Event::Update(result) => match result {
                    Ok(available) => {
                        let failed = matches!(self.update_state, UpdateState::Failed(_));
                        let busy = self.start_in_progress() || !self.instance.alone();
                        let automatic = available
                            .as_ref()
                            .filter(|a| update::installs_by_itself(a.kind, failed, busy))
                            .map(|a| a.release.clone());
                        self.update = available;
                        if let Some(release) = automatic {
                            self.start_update(release);
                        }
                    }
                    Err(update::CheckError::Unavailable(error)) => {
                        self.info(format!("Couldn't check for updates: {error}"));
                    }
                    Err(update::CheckError::BadSignature) => {
                        self.error("Update manifest signature is invalid");
                    }
                },
                Event::UpdatePrepared { progress, result } => {
                    let current = matches!(&self.update_state, UpdateState::Downloading(now) if Arc::ptr_eq(now, &progress));
                    match result {
                        Ok(prepared) if current => self.apply_update(&prepared),
                        Err(error) if current => self.update_failed(error),
                        _ => {}
                    }
                }
                Event::Me(result) => match result {
                    Ok(me) => self.refresh_me(me),
                    Err(ApiError::Unauthorized | ApiError::SignedOut(_)) => {
                        if self.auth.me().is_some() {
                            self.sign_out(Some("your session expired.".into()));
                        }
                    }
                    Err(error) => self.error(format!("Couldn't refresh your account: {error}")),
                },
                Event::Messages { fetch, result } => self.messages_loaded(fetch, result),
                Event::MessagesRead { fetch, result } => self.messages_read(fetch, result),
                Event::Scripts { fetch, offset, result } => {
                    if fetch == self.store.fetch {
                        self.scripts_loaded(offset, result);
                    }
                }
                Event::ScriptContent { id, result } => self.script_content_loaded(id, result),
                Event::Redeemed(result) => {
                    self.store.redeeming = false;
                    if self.store_changed(result, "Added to your scripts.") {
                        self.store.code.clear();
                    }
                }
                Event::GrantRemoved { id, result } => {
                    self.store.removing = None;
                    if self.store_changed(result, "Removed from your account.") {
                        self.confirmed.forget(&id);
                    }
                }
                Event::StoreStarted { pid, script, replaces, run, launch, result } => {
                    self.starting = None;
                    let started = match result {
                        Ok(prepared) => {
                            let started = self.run_prepared(pid, &script, prepared, run, *launch);
                            if let (Some(new), Some(old)) = (started, replaces) {
                                self.carry_form(old, new);
                                self.close_run(old);
                            }
                            started
                        }
                        Err(error) => {
                            self.start_failed(&script.title, error);
                            None
                        }
                    };
                    self.queue_entry_started(pid, started);
                }
                Event::QueueManifest { script_id, result } => self.queue_manifest(script_id, result),
                Event::QueueChecked { pid, entry, result } => self.queue_checked(pid, entry, result),
                Event::ManifestFetched { script, target, result } => {
                    self.starting = None;
                    match result {
                        Ok(fetched) => self.manifest_fetched(*script, *target, fetched),
                        Err(ApiError::SignedOut(why)) => self.sign_out(Some(why)),
                        Err(error) => self.start_failed(&script.title, error),
                    }
                }
                Event::RunQuoted { script, target, run, values, result, proxy_lost } => {
                    self.starting = None;
                    match result {
                        Ok(session::Quoted { me, quote, injector }) => {
                            self.refresh_me(me);
                            match injector {
                                Ok(injector) => {
                                    let start = PendingStart { script: *script, target: *target, replaces: None, run, launch: Launch::with(values), injector, proxy_lost };
                                    self.start_at_quote(start, None, quote);
                                }
                                Err(error) => self.start_failed(&script.title, error),
                            }
                        }
                        Err(ApiError::SignedOut(why)) => self.sign_out(Some(why)),
                        Err(error) => self.start_failed(&script.title, error),
                    }
                }
                Event::RestartQuoted { run, result, proxy_lost } => {
                    self.starting = None;
                    match result {
                        Ok(Some(restart)) => self.restart_quoted(run, restart, proxy_lost),
                        Ok(None) => self.script_error("Couldn't restart: the script is no longer available to this account."),
                        Err(ApiError::SignedOut(why)) => self.sign_out(Some(why)),
                        Err(error) => self.script_error(format!("Couldn't restart: {error}")),
                    }
                }
                Event::Heartbeat { session_id, beat } => {
                    if let (Some(microcredits), Some(me)) = (beat.microcredits, self.auth.me_mut()) {
                        me.microcredits = microcredits;
                    }
                    if let Some(store) = self.run_by_session(&session_id).and_then(|run| run.store.as_mut()) {
                        store.rank = beat.rank.unwrap_or(store.rank);
                        store.fee = beat.fee.unwrap_or(store.fee);
                        store.fee_charged = beat.fee_charged.unwrap_or(store.fee_charged);
                    }
                }
                Event::SessionStopped { session_id, reason, sign_out } => {
                    if let Some(run) = self.run_by_session(&session_id) {
                        run.stop();
                        run.error(reason.clone());
                    }
                    if sign_out {
                        self.sign_out(Some(reason));
                    }
                }
                Event::SessionEnded(result) => match result {
                    Ok(ended) => {
                        self.script_info(format!("Session ended, {} charged for the last minutes.", crate::api::models::credits_label(ended.charged as f64)));
                        if self.auth.me().is_some() {
                            self.api_job(|api| Event::Me(api.me()));
                        }
                    }
                    Err(error) => self.script_error(format!("Couldn't end the session: {error}. The server will end it within 5 minutes.")),
                },
                Event::Proxy { pid, set, result } => {
                    if set && let Err(error) = &result {
                        self.error(format!("Setting the proxy of {pid} failed: {error}"));
                    }
                    if self.assigned_proxies.name(pid).is_some() && (set || result.is_ok()) {
                        self.assigned_proxies.answered(pid, result);
                    }
                }
                Event::Hider {
                    pid,
                    asked_at,
                    polled,
                    result,
                } => match result {
                    Ok(mask) => {
                        let shown = self.hiders.answered(pid, asked_at, polled, Some(mask));
                        if polled && shown != 0 {
                            self.info(format!(
                                "{pid}: showing {} again, because a script reached for something hidden.",
                                crate::hider::labels(shown).join(", ")
                            ));
                        }
                    }
                    Err(error) => {
                        self.hiders.answered(pid, asked_at, polled, None);
                        if !polled {
                            self.error(format!("Hiding entities in {pid} failed: {error}"));
                        }
                    }
                },
                Event::Done { pid, what, result } => {
                    if let Err(error) = result {
                        self.error(format!("{what} of {pid} failed: {error}"));
                    }
                }
                Event::Name { pid, name, result } => match result {
                    Ok(DisplayName::Kept { real }) => self.info(format!(
                        "{pid}: showing \"{name}\" instead of {}, kept across logins. Text already on screen changes when the client redraws it (the chatbox's input line soon, the quest tab's summary after switching tabs).",
                        real.map_or_else(|| "the real name".to_owned(), |real| format!("\"{real}\""))
                    )),
                    Ok(DisplayName::Waiting) => {
                        self.info(format!("{pid}: \"{name}\" will show once that account is logged in."))
                    }
                    Ok(DisplayName::Off) => self.info(format!("{pid}: the real display name shows.")),
                    Err(error) => self.error(format!("Setting the display name in {pid} failed: {error}")),
                },
                Event::AccountName(result) => crate::script::write(&self.accounts).client_name(result),
                Event::HouseRead {
                    index,
                    hash,
                    pid,
                    result,
                } => self.house_read(index, hash, pid, result),
                Event::XpState { run: id, result } => {
                    let mut levels = Vec::new();
                    if let Some(run) = self.run_by_id_mut(id) {
                        run.xp_reading = false;
                        run.xp_next = Instant::now() + XP_READ_EVERY;
                        if let Ok(state) = &result {
                            for name in feedback::names_of(state) {
                                if !run.names.contains(&name) {
                                    run.names.push(name);
                                }
                            }
                        }
                        let account = result
                            .as_ref()
                            .ok()
                            .and_then(|state| state.account_name.as_deref())
                            .filter(|name| !name.trim().is_empty())
                            .map(injector::bank_pin::hash_name);
                        let skills = result.ok().and_then(|state| state.skills).filter(|skills| skills.iter().any(|s| s.xp > 0));
                        if let Some(skills) = skills.filter(|_| run.is_running()) {
                            let skills: Vec<_> = skills
                                .into_iter()
                                .map(|s| crate::xp::SkillXp { name: s.name, level: s.real_level as i64, xp: s.xp as i64 })
                                .collect();
                            let switched = account.is_some() && run.account.is_some() && account != run.account;
                            if !switched {
                                levels = run.xp.level_ups(&skills);
                            }
                            if account.is_some() {
                                run.account = account;
                            }
                            let elapsed = run.run_time();
                            run.xp.update(skills, elapsed);
                        }
                    }
                    if !levels.is_empty() {
                        let event = crate::notifications::Event::LevelUps(levels);
                        self.announce(id, &event);
                        self.notify(id, event);
                    }
                }
                Event::RecentSessions(result) => self
                    .feedback
                    .finish(result.map_err(|e| e.to_string()), Instant::now()),
                Event::Scored { session_id, result } => self
                    .feedback
                    .scored(&session_id, result.map(|s| s.score).map_err(|e| e.to_string())),
                Event::Reported {
                    session_id,
                    kind,
                    result,
                } => self.feedback.reported(&session_id, kind, result),
                Event::Announced {
                    run,
                    achievement,
                    result,
                } => self.announced(run, &achievement, result),
                Event::RunKept(Ok(())) => {}
                Event::RunKept(Err(error)) => {
                    self.error(format!("Couldn't keep the run for bug reports: {error}"))
                }
                Event::Packets { pid, result } => {
                    let piped = self.dev_of(pid).map(|dev| {
                        dev.packets.finish(pid, Instant::now(), result);
                        dev.packets.write_pipe()
                    });
                    if let Some(Err(error)) = piped {
                        self.error(error);
                    }
                }
                Event::PacketLayouts { pid, result } => {
                    if let Some(dev) = self.dev_of(pid) {
                        dev.packets.finish_layouts(pid, result);
                    }
                }
                Event::ScriptNames(result) => self.dev.script_inspector.finish_names(result),
                Event::ScriptRuns { pid, result } => {
                    let piped = self.dev_of(pid).map(|dev| {
                        dev.script_inspector.finish(pid, Instant::now(), result);
                        dev.script_inspector.write_pipe()
                    });
                    if let Some(Err(error)) = piped {
                        self.error(error);
                    }
                }
                Event::Inventory { pid, result } => {
                    if let Some(dev) = self.dev_of(pid) {
                        dev.inventory.finish(pid, Instant::now(), result);
                    }
                }
                Event::Icons { pictures, error } => self.icons.finish(Instant::now(), pictures, error),
                Event::LayoutRead { run, kind, result } => {
                    if let Some(editors) = editors_of(&mut self.runs, Some(run)) {
                        match kind {
                            crate::layouts::Kind::Equipment => editors
                                .equipment
                                .finish_read(result, crate::layouts::apply_equipment),
                            crate::layouts::Kind::Inventory => editors
                                .inventory
                                .finish_read(result, crate::layouts::apply_inventory),
                            crate::layouts::Kind::Prayer => editors
                                .prayer
                                .finish_read(result, crate::layouts::apply_prayers),
                        }
                    }
                }
                Event::ItemsKnown(result) => match result {
                    Ok(items) => {
                        self.asking_items.clear();
                        self.known_items
                            .extend(items.into_iter().map(|(id, name, stacks)| (id, (name, stacks))));
                    }
                    Err(error) => self.error(format!("Couldn't read the script's required items: {error}")),
                },
                Event::Widgets { pid, result } => {
                    if let Some(dev) = self.dev_of(pid) {
                        dev.widgets.finish(pid, result);
                    }
                }
                Event::WidgetMouse { pid, result } => {
                    if let Some(dev) = self.dev_of(pid) {
                        let widgets = &mut dev.widgets;
                        widgets.mouse_done();
                        match result {
                            Ok(Some((x, y))) if widgets.follow_mouse && widgets.has_pid(pid) => widgets.pick_at(x, y),
                            Ok(_) => {}
                            Err(error) => widgets.error = Some(error),
                        }
                    }
                }
                Event::AgentLog { pid, result } => self.agent_log_read(pid, result),
                Event::Vars { pid, result } => {
                    let piped = self.dev_of(pid).map(|dev| {
                        dev.vars.finish(pid, Instant::now(), result, |id| known_varp(id).map(str::to_owned));
                        dev.vars.write_pipe()
                    });
                    if let Some(Err(error)) = piped {
                        self.error(error);
                    }
                }
                Event::State { pid, read, result } => match result {
                    Ok(state) => self.report_state(pid, read, &state),
                    Err(error) => self.error(format!("Reading the game state of {pid} failed: {error}")),
                },
                Event::Varps { pid, read, result } => match result {
                    Ok(None) => self.info(format!("{pid}: No varps (not logged in).")),
                    Ok(Some(varps)) => {
                        let Some(dev) = self.dev_of(pid) else {
                            continue;
                        };
                        let text = varps_report(read, &varps, dev.varps.as_deref());
                        dev.varps = Some(varps);
                        if let Some(text) = text {
                            self.info(format!("{pid}: {text}"));
                        }
                    }
                    Err(error) => self.error(format!("Reading the varps of {pid} failed: {error}")),
                },
            }
        }
    }

    fn report(&mut self, pid: u32, report: LoadReport) {
        if report.already_loaded {
            self.info(format!("This build of agent was already loaded in {pid}."));
        }
        if let Some(old) = &report.replaced {
            self.info(format!("Unloaded agent {old} from {pid}."));
        }
        match report.connection {
            Some(c) if !c.is_compatible() => self.error(format!(
                "agent {} in {pid} uses shared memory protocol {}, this loader uses {}. Load a matching agent.",
                c.version,
                c.protocol,
                injector::PROTOCOL_VERSION
            )),
            Some(c) if c.width > 0 => {
                self.info(format!("Connected to agent {} in {pid} ({}x{}).", c.version, c.width, c.height));
                self.report_offsets(pid, c.offsets_found);
            }
            Some(c) => {
                self.info(format!(
                    "Connected to agent {} in {pid}, waiting for the client to render a frame.",
                    c.version
                ));
                self.report_offsets(pid, c.offsets_found);
            }
            None => self.error(format!(
                "Loaded into {pid}, but agent's shared memory never appeared. It may have failed to start."
            )),
        }
    }

    fn report_state(&mut self, pid: u32, read: Read, state: &GameState) {
        let text = match (read, state.game_state, state.position) {
            (Read::GameState, Some(game_state), _) => {
                format!(
                    "Game state: {} ({game_state}).",
                    injector::game_state_name(game_state)
                )
            }
            (Read::GameState, None, _) => "Game state: unknown (offset not found).".into(),
            (Read::Position, _, Some(p)) => {
                let plane = p
                    .plane
                    .map_or_else(|| "?".into(), |plane| plane.to_string());
                format!(
                    "Position: tile ({}, {}, plane {plane}), local ({}, {}).",
                    p.x, p.y, p.local_x, p.local_y
                )
            }
            (Read::Chunk, _, Some(p)) => {
                let chunk = p.chunk();
                format!(
                    "Chunk: ({}, {}), region id {}.",
                    chunk.x,
                    chunk.y,
                    chunk.id()
                )
            }
            (Read::Position | Read::Chunk, _, None) => "No local player (logged out?).".into(),
            (Read::Skills, ..) => match &state.skills {
                Some(skills) => {
                    let total: i32 = skills.iter().map(|s| s.real_level).sum();
                    let lines: Vec<String> = skills
                        .iter()
                        .map(|s| format!("  {}: {}/{}, {} xp", s.name, s.level, s.real_level, s.xp))
                        .collect();
                    format!(
                        "Skills (current/real), total level {total}:\n{}",
                        lines.join("\n")
                    )
                }
                None => "No skills (logged out, or the offsets weren't found).".into(),
            },
            (Read::Login, ..) => match state.login {
                Some(l) => format!(
                    "Login screen {}: panel x {}, box x {}, center x {}, y {}, Steam sign-in {}.",
                    l.screen,
                    l.panel_x,
                    l.box_x,
                    l.center_x,
                    l.y,
                    match l.steam {
                        Some(true) => "yes",
                        Some(false) => "no",
                        None => "unknown",
                    }
                ),
                None => "No login layout (not on the login screen, or the offsets weren't found)."
                    .into(),
            },
            (Read::RootInterface, ..) => match state.root_interface {
                Some(165) => "Top-level interface: 165 (lobby).".into(),
                Some(root) => format!("Top-level interface: {root}."),
                None => {
                    "No top-level interface (not logged in, or the offsets weren't found).".into()
                }
            },
            (Read::TickCount, ..) => match state.tick_count {
                Some(ticks) => format!("Tick count: {ticks} ({:.1} s).", ticks as f64 * 0.6),
                None => "Tick count: unknown (offset not found).".into(),
            },
            (Read::Varp(_) | Read::KnownVarps | Read::VarpChanges, ..) => return,
        };
        self.info(format!("{pid}: {text}"));
    }

    fn report_offsets(&mut self, pid: u32, found: Option<bool>) {
        match found {
            Some(true) => self.info(format!("Game state offsets found in {pid}.")),
            Some(false) => self.error(format!(
                "Game state offsets were not found in {pid}: this client build isn't supported yet."
            )),
            None => self.info(format!("Still looking for game state offsets in {pid}.")),
        }
    }

    fn target_of(&self, pid: u32) -> Option<&Target> {
        target_in(&self.targets, Some(pid))
    }

    fn handle_script_events(&mut self) {
        for index in 0..self.runs.len() {
            let events = {
                let run = &mut self.runs[index];
                let Some(script) = run.script.as_mut() else {
                    continue;
                };
                if script.stop_ignored(Duration::from_secs(2)) {
                    run.error("The script's process didn't exit after being killed. It will end when the loader closes.");
                } else if script.is_running() && script.stop_requested() {
                    self.wake.wake_after(Duration::from_millis(250));
                }
                match run.script.as_mut() {
                    Some(script) => script.poll(),
                    None => continue,
                }
            };
            let mut notices = Vec::new();
            let mut announce = Vec::new();
            for event in events {
                let finished = matches!(event, ScriptEvent::Finished { .. });
                let run = &mut self.runs[index];
                if let ScriptEvent::Finished { result, stopped } = &event {
                    run.finished = Some((result.clone(), *stopped));
                }
                match event {
                    ScriptEvent::Output(line) => run.info(line),
                    ScriptEvent::Warning(line) => run.log.push_tone(Tone::Warning, line),
                    ScriptEvent::Exit(exit) => {
                        match (&exit.status, &exit.reason) {
                            (injector::form::ExitStatus::Blocked, Some(reason)) => {
                                run.info(format!("The script can't go on: {reason}"));
                            }
                            (injector::form::ExitStatus::Blocked, None) => {
                                run.info("The script can't go on.");
                            }
                            (injector::form::ExitStatus::Done, Some(reason)) => {
                                run.info(reason.clone())
                            }
                            (injector::form::ExitStatus::Done, None) => {}
                        }
                        run.exit = Some(exit);
                    }
                    ScriptEvent::Counters(counters) => {
                        let elapsed = run.run_time();
                        run.counters.update(counters, elapsed);
                    }
                    ScriptEvent::Notify(notification) => {
                        let event = match crate::notifications::Event::from_script(notification) {
                            crate::notifications::Event::Message(text) => {
                                crate::notifications::Event::Message(feedback::scrub(
                                    &text, &run.names,
                                ))
                            }
                            event => event,
                        };
                        announce.push(event.clone());
                        let sent = self.notifier.settings.wants(event.clone()).is_some();
                        if sent && run.notices.take(Instant::now()) {
                            notices.push(event);
                        } else if sent {
                            run.log.push_tone(
                                Tone::Warning,
                                format!(
                                    "Notification dropped: a script sends at most {} a minute.",
                                    crate::notifications::SCRIPT_LIMIT
                                ),
                            );
                        }
                    }
                    ScriptEvent::Breaks(plan) => {
                        let now = Instant::now();
                        run.last_breaks = Some((plan.clone(), now));
                        run.breaks.update(plan, now);
                    }
                    ScriptEvent::Finished { stopped: true, .. } => run.info("Script stopped."),
                    ScriptEvent::Finished { result: Ok(()), .. } => run.info("Script finished."),
                    ScriptEvent::Finished {
                        result: Err(error), ..
                    } => run.error(format!("Script failed: {error}")),
                }
                if finished && let Some(ending) = self.runs[index].ending() {
                    notices.push(crate::notifications::Event::RunEnded(ending));
                }
                if finished {
                    self.runs[index].ended = Some(Instant::now());
                    self.keep_run_record(index);
                    let pid = self.runs[index].pid();
                    if let Some(pid) =
                        pid.filter(|pid| !self.queue_runners.iter().any(|r| r.pid == *pid))
                    {
                        self.load_current_agent_back(pid);
                    }
                }
            }
            let id = self.runs[index].id;
            for event in announce {
                self.announce(id, &event);
            }
            for event in notices {
                self.notify(id, event);
            }
        }
    }

    fn announce(&mut self, id: u64, event: &crate::notifications::Event) {
        let settings = &self.notifier.settings;
        let named = match settings.discord {
            crate::notifications::Announce::Off => return,
            crate::notifications::Announce::Anonymous => false,
            crate::notifications::Announce::Named => true,
        };
        let (levels, drops) = (settings.discord_levels, settings.discord_drops);
        let Some(run) = self.run_by_id(id).filter(|run| !run.agent && run.notify) else {
            return;
        };
        let Some((session_id, announcements)) = run.store.as_ref().and_then(|store| {
            store
                .announcements
                .as_ref()
                .map(|announcements| (store.session_id.clone(), announcements))
        }) else {
            return;
        };
        let wanted = |achievement: &crate::api::models::Achievement| match achievement {
            crate::api::models::Achievement::Level { .. } => levels,
            crate::api::models::Achievement::Drop { .. } => drops,
        };
        for achievement in crate::notifications::achievements(event, announcements)
            .into_iter()
            .filter(wanted)
        {
            let session_id = session_id.clone();
            self.api_job(move |api| Event::Announced {
                run: id,
                result: api.announce(&session_id, &achievement, named),
                achievement,
            });
        }
    }

    fn announced(
        &mut self,
        id: u64,
        achievement: &crate::api::models::Achievement,
        result: Result<crate::api::models::Announced, ApiError>,
    ) {
        use crate::api::models::Achievement;
        let Some(run) = self.run_by_id_mut(id) else {
            return;
        };
        match result {
            Ok(announced) => {
                let what = match achievement {
                    Achievement::Level { skill, level } => format!("level {level} {skill}"),
                    Achievement::Drop { .. } => "the drop".into(),
                };
                run.info(if announced.delayed {
                    format!("Will announce {what} in the VOLCREN Discord within the hour.")
                } else {
                    format!("Announced {what} in the VOLCREN Discord.")
                });
            }
            Err(
                ApiError::Refused(_)
                | ApiError::NotFound(_)
                | ApiError::Unauthorized
                | ApiError::SignedOut(_),
            ) => {}
            Err(error) if !run.announce_warned => {
                run.announce_warned = true;
                run.log.push_tone(
                    Tone::Warning,
                    format!("Couldn't announce in the VOLCREN Discord: {error}"),
                );
            }
            Err(_) => {}
        }
    }

    fn notify(&mut self, id: u64, event: crate::notifications::Event) {
        let Some(run) = self.run_by_id(id).filter(|run| !run.agent && run.notify) else {
            return;
        };
        let hash = run.account.clone();
        let saved_name = hash
            .as_deref()
            .and_then(|hash| crate::script::read(&self.accounts).name_for(hash));
        let notice = crate::notifications::Notice {
            event,
            script: Some(run.title.clone()),
            account: crate::notifications::account_label(
                self.notifier.settings.label,
                hash.as_deref(),
                saved_name,
            ),
        };
        if let Err(error) = self.notifier.send(notice) {
            self.error(error);
        }
    }

    fn close_run(&mut self, id: u64) {
        let back = self
            .run_by_id(id)
            .map(|run| (run.pid(), run.is_configuring(), run.source.clone()));
        self.runs.retain(|r| r.id != id || r.is_running());
        if self.active_run == Some(id) && self.run().is_none() {
            self.active_run = None;
            if let (Page::Run(_), Some((pid, configuring, source))) = (self.page, back) {
                self.page = match (pid, configuring, source) {
                    (_, true, Some(Source::Store(script))) => {
                        self.open_script = Some(script.id.clone());
                        Page::Script
                    }
                    (None, ..) => Page::Store,
                    (Some(_), true, _) => Page::Editor,
                    (Some(_), false, _) => Page::History,
                };
            }
        }
        self.repair_log_tab();
    }

    fn repair_log_tab(&mut self) {
        self.forget_agent_logs();
        let gone = match self.log_tab {
            LogTab::Run(id) => self.run_by_id(id).is_none(),
            LogTab::Agent(pid) => loaded_in(&self.targets, Some(pid)).is_none(),
            LogTab::Loader => false,
        };
        if gone {
            self.log_tab = LogTab::Loader;
        }
    }

    fn carry_form(&mut self, from: u64, to: u64) {
        let form = run_in(&mut self.runs, Some(from)).and_then(|r| r.form.take());
        if let Some(run) = run_in(&mut self.runs, Some(to)) {
            run.form = form;
        }
    }

    fn remember_form(&mut self, id: u64) {
        if let Some(form) = self.run_by_id(id).and_then(|r| r.form.as_ref()) {
            let (title, remembered) = (form.title.clone(), form.remembered());
            self.remembered_forms.insert(title, remembered);
        }
    }

    fn answer_form(&mut self, id: u64, outcome: crate::form::Outcome) {
        match outcome {
            crate::form::Outcome::Submitted(values) => {
                self.remember_form(id);
                self.launch_run(id, values);
            }
            crate::form::Outcome::Cancelled => self.close_run(id),
        }
    }

    fn launch_run(&mut self, id: u64, values: serde_json::Value) {
        let Some(run) = self.run_by_id(id).filter(|r| r.is_configuring()) else {
            return;
        };
        match (run.source.clone(), run.target.clone()) {
            (Some(Source::File(file)), Some(target)) => self.start_file(id, &file, &target, values),
            (Some(Source::Store(script)), Some(target)) => {
                self.quote_store_script(script, target, Some(id), values)
            }
            (Some(Source::File(_) | Source::Store(_)), None) => {
                self.script_error("Pick a client to run the script on.")
            }
            (Some(Source::Agent) | None, _) => {}
        }
    }

    fn push_form_update(&mut self) {
        let Some(form) = self.run().and_then(|r| r.form.as_ref()) else {
            return;
        };
        let crate::form::Outcome::Submitted(values) =
            form.submitted(self.script_layouts(), &self.known_items)
        else {
            return;
        };
        if let Some(id) = self.active_run {
            self.remember_form(id);
        }
        if let Some(run) = self.run_mut() {
            match run.send(|s| s.push_update(&values)) {
                Ok(()) => {
                    run.form_sent = Some(values);
                    run.info("Settings updated.");
                }
                Err(error) => run.error(error),
            }
        }
    }

    fn describe_items(&mut self, ids: Vec<i32>) {
        let Some(target) = self.layout_target().cloned() else {
            return;
        };
        self.asking_items.extend(&ids);
        self.background(move |settings| {
            Event::ItemsKnown((|| {
                let names = backend::item_names(&target, &settings, &ids)?;
                let stacks = backend::item_stackable(&target, &settings, &ids)?;
                Ok(ids
                    .iter()
                    .zip(names)
                    .zip(stacks)
                    .map(|((&id, name), stacks)| {
                        (id, name.unwrap_or_default(), stacks.unwrap_or(false))
                    })
                    .collect())
            })())
        });
    }

    fn script_layouts(&self) -> &crate::layouts::ScriptLayouts {
        self.run()
            .and_then(|r| r.form.as_ref())
            .and_then(|form| self.layouts.get(&form.title))
            .unwrap_or(&EMPTY_LAYOUTS)
    }

    fn layout_target(&self) -> Option<&Target> {
        self.run()
            .and_then(Run::loaded_target)
            .or_else(|| loaded_in(&self.targets, self.focus_client))
    }

    fn read_layout(&mut self, kind: crate::layouts::Kind, quick: bool) {
        let Some(run) = self.active_run else {
            return;
        };
        let Some(target) = self.layout_target().cloned() else {
            if let Some(editors) = editors_of(&mut self.runs, Some(run)) {
                editors.equipment.reading = false;
                editors.inventory.reading = false;
                editors.prayer.reading = false;
            }
            return;
        };
        self.background(move |settings| Event::LayoutRead {
            run,
            kind,
            result: crate::layouts::read_client(&target, &settings, kind, quick),
        });
    }

    fn toggle_pause_of(&mut self, id: u64) {
        let Some(run) = self.run_by_id_mut(id) else {
            return;
        };
        let paused = run.is_paused();
        let Some(script) = run.script.as_mut() else {
            return;
        };
        match script.set_paused(!paused) {
            Ok(()) => run.info(if paused {
                "Script resumed."
            } else {
                "Script paused."
            }),
            Err(error) => run.error(error),
        }
    }

    fn open_script(&mut self, cx: &mut Context<Self>) {
        prompt_open(false, |app, path| app.open_path(&path), cx);
    }

    fn open_path(&mut self, path: &std::path::Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                self.editor.file = ScriptFile {
                    path: path.display().to_string(),
                    disk: Some(text.clone()),
                    text,
                };
                self.last_script = Some(self.editor.file.path.clone());
                self.info(format!("Opened {}.", path.display()));
            }
            Err(error) => {
                if self.last_script.as_deref() == path.to_str() {
                    self.last_script = None;
                }
                self.error(format!("Cannot open {}: {error}", path.display()));
            }
        }
    }

    fn run_prepared(
        &mut self,
        pid: u32,
        script: &StoreScript,
        prepared: Prepared,
        configured: Option<u64>,
        launch: Launch,
    ) -> Option<u64> {
        let title = script.title.as_str();
        let session_id = prepared.session.session_id.clone();
        let Some(target) = self
            .targets
            .iter()
            .find(|t| t.client.pid == pid && t.client.loaded.is_some())
            .cloned()
        else {
            self.script_error(format!(
                "The client {pid} is gone, so {title} wasn't started."
            ));
            self.end_session_job(session_id);
            return None;
        };
        match Script::start_with(
            &self.script_host(),
            &prepared.source,
            &prepared.modules,
            Some(&prepared.entry),
            None,
            &target,
            &self.settings.with_helper(&prepared.injector.path),
            &launch,
        ) {
            Ok(process) => {
                let interval =
                    Duration::from_secs(prepared.session.heartbeat_seconds.clamp(10, 120));
                let closed = self.keep_session(session_id.clone(), process.process(), interval);
                let store = StoreRun {
                    session_id,
                    script_id: script.id.clone(),
                    community: script.community,
                    closed,
                    price: prepared.session.price,
                    rank: prepared.session.rank,
                    fee: prepared.session.fee,
                    fee_charged: 0,
                    announcements: self
                        .manifests
                        .get(&script.id)
                        .filter(|(revision, _)| *revision == prepared.session.revision)
                        .and_then(|(_, manifest)| manifest.announcements.clone()),
                };
                let id = match configured
                    .filter(|id| self.run_by_id(*id).is_some_and(Run::is_configuring))
                {
                    Some(id) => id,
                    None => {
                        let id = self.next_run_id();
                        let run = Run::new(id, title.to_owned(), None, None, None, &self.settings);
                        if self.queue_runners.iter().any(|r| r.pid == pid) {
                            self.runs.push(run);
                        } else {
                            self.add_run(run);
                        }
                        id
                    }
                };
                let quiet = self.queue_runners.iter().any(|r| r.pid == pid);
                let run = self.run_by_id_mut(id)?;
                run.script = Some(process);
                run.target = Some(target);
                run.store = Some(store);
                run.injector = (!prepared.injector.is_bundled()).then(|| prepared.injector.clone());
                run.source = Some(Source::Store(script.clone()));
                run.form_sent = Some(launch.values);
                run.started = Instant::now();
                run.info(format!(
                    "Running {title} (revision {}).",
                    prepared.session.revision
                ));
                if !quiet {
                    self.active_run = Some(id);
                    self.log_tab = LogTab::Run(id);
                }
                self.feedback.fetched_at = None;
                Some(id)
            }
            Err(error) => {
                self.script_error(format!("Couldn't start {title}: {error}"));
                self.end_session_job(session_id);
                None
            }
        }
    }

    fn restart_file(&mut self, id: u64) {
        let Some(file) = self.run_by_id(id).and_then(|r| r.file.clone()) else {
            return;
        };
        match file.changed_on_disk() {
            Some(disk) => {
                self.reload_prompt = Some(ReloadPrompt {
                    disk,
                    restart: Some(id),
                    run_on: None,
                })
            }
            None => self.rerun_file(id, file),
        }
    }

    fn rerun_file(&mut self, id: u64, file: ScriptFile) {
        let Some(run) = self.run_by_id(id) else {
            return;
        };
        let Some(target) = run
            .target
            .as_ref()
            .and_then(|old| self.free_client(old.client.pid))
            .cloned()
        else {
            self.script_error(format!(
                "Couldn't restart {}: its client is gone or busy.",
                file.name()
            ));
            return;
        };
        self.remember_form(id);
        let previous = self.form_values(id);
        self.run_file(file, &target, Some(id), previous);
    }

    fn run_file(
        &mut self,
        file: ScriptFile,
        target: &Target,
        replaces: Option<u64>,
        previous: Option<(serde_json::Value, serde_json::Value)>,
    ) {
        let name = file.name();
        let path = std::path::Path::new(&file.path);
        let manifest = if path.is_file() {
            match injector::manifest::Manifest::beside(path) {
                Ok(manifest) => manifest.unwrap_or_default(),
                Err(error) => {
                    return self.script_error(format!("Couldn't start the script: {error}"));
                }
            }
        } else {
            injector::manifest::Manifest::default()
        };
        let id = self.next_run_id();
        let mut run = Run::new(
            id,
            name.clone(),
            None,
            Some(target.clone()),
            None,
            &self.settings,
        );
        run.source = Some(Source::File(file.clone()));
        run.file = Some(file.clone());
        let values = match (&manifest.settings, previous) {
            (None, _) => Some(manifest.defaults()),
            (Some(spec), Some((ran_with, values))) if *spec == ran_with => Some(values),
            (Some(_), _) => None,
        };
        if let Some(spec) = manifest.settings.clone() {
            run.form = Some(self.settings_form(spec, &name));
            if values.is_none() {
                run.info(format!("Set up {name}, then press Start."));
            }
        }
        self.add_run(run);
        if let Some(old) = replaces {
            self.close_run(old);
        }
        if let Some(values) = values {
            self.start_file(id, &file, target, values);
        }
    }

    fn start_file(
        &mut self,
        id: u64,
        file: &ScriptFile,
        target: &Target,
        values: serde_json::Value,
    ) {
        let name = file.name();
        let path = Some(std::path::Path::new(&file.path)).filter(|p| p.is_file());
        let sdk = match crate::sdk::custom(&self.settings) {
            Ok(sdk) => sdk,
            Err(error) => {
                self.script_error(format!(
                    "Couldn't start the script: {error} Fix it in the settings."
                ));
                return;
            }
        };
        let launch = Launch::with(values.clone());
        match Script::start(
            &self.script_host(),
            &file.text,
            path,
            sdk.as_deref(),
            target,
            &self.settings,
            &launch,
        ) {
            Ok(script) => {
                if let Some(run) = self.run_by_id_mut(id) {
                    run.script = Some(script);
                    run.form_sent = Some(values);
                    run.started = Instant::now();
                    run.info(format!("Running {name}…"));
                }
            }
            Err(error) => {
                if let Some(run) = self.run_by_id_mut(id) {
                    run.error(format!("Couldn't start the script: {error}"));
                }
            }
        }
    }

    fn save_script(&mut self) {
        let path = self.editor.file.path.clone();
        match std::fs::write(&path, &self.editor.file.text) {
            Ok(()) => {
                self.editor.file.disk = Some(self.editor.file.text.clone());
                self.info(format!("Saved {path}."));
            }
            Err(error) => self.error(format!("Cannot save {path}: {error}")),
        }
    }

    fn save_script_as(&mut self, cx: &mut Context<Self>) {
        let directory = start_dir(&self.editor.file.path).map(std::path::Path::to_path_buf);
        let name = self.editor.file.name().to_owned();
        prompt_save(
            directory,
            &name,
            |app, path| {
                app.editor.file.path = path.display().to_string();
                app.last_script = Some(app.editor.file.path.clone());
                app.save_script();
            },
            cx,
        );
    }

    fn widget_inspector_showing(&self) -> bool {
        matches!(self.page, Page::Development(pid, DevTab::Inspectors) if self.dev.pid == Some(pid))
            && self.dev.inspector_tab == InspectorTab::Widget
    }

    fn log_ref(&self, tab: LogTab) -> &Log {
        match tab {
            LogTab::Run(id) => self.run_by_id(id).map_or(&self.loader_log, |run| &run.log),
            LogTab::Agent(pid) => self.agent_log_ref(pid).unwrap_or(&self.loader_log),
            LogTab::Loader => &self.loader_log,
        }
    }

    fn log_of(&mut self, tab: LogTab) -> &mut Log {
        match tab {
            LogTab::Run(id) => match run_in(&mut self.runs, Some(id)) {
                Some(run) => &mut run.log,
                None => &mut self.loader_log,
            },
            LogTab::Agent(pid) => self.agent_log_mut(pid),
            LogTab::Loader => &mut self.loader_log,
        }
    }

    fn save_text(
        &mut self,
        what: &'static str,
        file_name: &str,
        text: String,
        cx: &mut Context<Self>,
    ) {
        prompt_save(
            None,
            file_name,
            move |app, path| {
                let shown = path.display().to_string();
                match std::fs::write(&path, text) {
                    Ok(()) => app.info(format!("Saved {what} to {shown}.")),
                    Err(error) => app.error(format!("Cannot save {what} to {shown}: {error}")),
                }
            },
            cx,
        );
    }

    fn rows_action<T: crate::pipe::Rows + 'static>(
        &mut self,
        action: RowsAction,
        what: &'static str,
        file_name: &str,
        rows: fn(&mut Self) -> &mut T,
        cx: &mut Context<Self>,
    ) {
        match action {
            RowsAction::Copy => self.copy = Some(rows(self).shown_text()),
            RowsAction::Save => {
                let text = rows(self).shown_text();
                self.save_text(what, file_name, text, cx);
            }
            RowsAction::Pipe => {
                if let Some(stopped) = crate::pipe::stop(rows(self).pipe()) {
                    self.info(stopped);
                    return;
                }
                prompt_save(
                    None,
                    file_name,
                    move |app, path| {
                        let rows = rows(app);
                        let next = rows.end();
                        let started = crate::pipe::start(rows.pipe(), path, next);
                        app.report_pipe(started);
                    },
                    cx,
                );
            }
        }
    }

    fn report_pipe(&mut self, started: Result<String, String>) {
        match started {
            Ok(message) => self.info(message),
            Err(error) => self.error(error),
        }
    }

    fn shown_run_log(&self) -> Option<&Run> {
        self.context_run().and_then(|id| self.run_by_id(id))
    }
}

fn varps_report(read: Read, varps: &[i32], previous: Option<&[i32]>) -> Option<String> {
    let varp = |id: usize| varps.get(id).copied();
    Some(match read {
        Read::Varp(id) => match varp(id) {
            Some(value) => format!("{}.", varp_text(None, id, value)),
            None => format!("Varp {id}: no such varp, the client has {}.", varps.len()),
        },
        Read::KnownVarps => {
            let lines: Vec<String> = KNOWN_VARPS
                .iter()
                .map(|&(name, id)| match varp(id) {
                    Some(value) => format!("  {}", varp_text(Some(name), id, value)),
                    None => format!("  {name} ({id}): missing"),
                })
                .collect();
            format!("Known varps:\n{}", lines.join("\n"))
        }
        Read::VarpChanges => match previous {
            Some(previous) => {
                let changes: Vec<String> = varps
                    .iter()
                    .enumerate()
                    .filter(|&(id, value)| previous.get(id) != Some(value))
                    .map(|(id, value)| {
                        let before = previous
                            .get(id)
                            .map_or_else(|| "none".to_owned(), i32::to_string);
                        format!("  {} (was {before})", varp_text(None, id, *value))
                    })
                    .collect();
                match changes.len() {
                    0 => "No varps changed since the previous read.".into(),
                    n => format!(
                        "{n} varps changed since the previous read:\n{}",
                        changes.join("\n")
                    ),
                }
            }
            None => "Varps read; click again after changing something in game to see what changed."
                .into(),
        },
        _ => return None,
    })
}

fn varp_text(name: Option<&str>, id: usize, value: i32) -> String {
    let mut text = match name.or_else(|| known_varp(id)) {
        Some(name) => format!("{name} ({id}): {value}"),
        None => format!("Varp {id}: {value}"),
    };
    if let Some(meaning) = describe_varp(id, value) {
        let _ = write!(text, " ({meaning})");
    }
    text
}

#[derive(Clone, Copy)]
enum RowsAction {
    Copy,
    Save,
    Pipe,
}

fn prompt_save(
    directory: Option<std::path::PathBuf>,
    file_name: &str,
    then: impl FnOnce(&mut LoaderApp, std::path::PathBuf) + 'static,
    cx: &mut Context<LoaderApp>,
) {
    let directory = directory
        .or_else(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()))
        .unwrap_or_default();
    let picked = cx.prompt_for_new_path(&directory, Some(file_name));
    when_picked(picked, then, cx);
}

fn prompt_open(
    directories: bool,
    then: impl FnOnce(&mut LoaderApp, std::path::PathBuf) + 'static,
    cx: &mut Context<LoaderApp>,
) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: !directories,
        directories,
        multiple: false,
        prompt: None,
    });
    let first = async move {
        picked
            .await
            .map(|paths| paths.map(|paths| paths.and_then(|paths| paths.into_iter().next())))
    };
    when_picked(first, then, cx);
}

fn when_picked<E: std::fmt::Display, C>(
    picked: impl std::future::Future<Output = Result<Result<Option<std::path::PathBuf>, E>, C>>
    + 'static,
    then: impl FnOnce(&mut LoaderApp, std::path::PathBuf) + 'static,
    cx: &mut Context<LoaderApp>,
) {
    cx.spawn(async move |app, cx| {
        let Ok(picked) = picked.await else {
            return;
        };
        app.update(cx, |app, cx| {
            match picked {
                Ok(Some(path)) => then(app, path),
                Ok(None) => {}
                Err(error) => app.error(format!("Cannot open the file dialog: {error}")),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

impl LoaderApp {
    pub fn tick(&mut self) {
        self.handle_events();
        self.handle_script_events();
        self.drive_queues();
        self.drive_xp();
        self.rescan_when_due();
        self.watch_agent_runs();
        self.receive_layouts();
        self.poll_inbox();
        for failure in self.notifier.poll() {
            self.error(failure);
        }
        if self.last_save.elapsed() >= SAVE_EVERY {
            self.save();
        }
        self.wake
            .wake_after(SAVE_EVERY.saturating_sub(self.last_save.elapsed()));
        if matches!(
            self.update_state,
            UpdateState::Downloading(_) | UpdateState::Installing
        ) {
            return;
        }
        self.tiles_ui();
        self.poll_packets();
        self.poll_vars();
        self.poll_agent_log();
        self.poll_script_log();
        self.poll_inventory();
        self.poll_icons();
        self.poll_widget_mouse();
        self.poll_hider();
        self.poll_proxy();
    }

    pub fn save(&mut self) {
        self.last_save = Instant::now();
        self.sync_queue_form();
        let script = self.editor.file.clone();
        let storage = &mut self.storage;
        storage.set(crate::storage::SETTINGS_KEY, &self.settings);
        storage.set(SCRIPT_KEY, &script);
        storage.set(LAST_SCRIPT_KEY, &self.last_script);
        storage.set(FORMS_KEY, &self.remembered_forms);
        storage.set(crate::queue::STORAGE_KEY, &self.queues);
        if !self.layouts_unreadable {
            storage.set(LAYOUTS_KEY, &self.layouts);
        }
        storage.set(CURSOR_KEY, &self.cursor);
        storage.set(UI_FONT_KEY, &self.ui_font);
        storage.set(CONFIRMED_KEY, &self.confirmed);
        storage.set(
            HTTP_WHITELIST_KEY,
            &crate::script::read(&self.http_whitelist).user(),
        );
        storage.set(crate::notifications::STORAGE_KEY, &self.notifier.settings);
        storage.flush();
    }

    pub fn on_exit(&mut self) {
        if let Some(tiles) = self.dev.tiles.take() {
            tiles.finish();
        }
        for dev in self.parked_dev.values_mut() {
            if let Some(tiles) = dev.tiles.take() {
                tiles.finish();
            }
        }
        if let Some(terminal) = &mut self.terminal {
            terminal.close();
        }
        self.stop_all();
        backend::shutdown();
        self.save();
        self.storage.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_ignores_ascii_case_like_lowercasing_does() {
        let old = |text: &str, query: &str| -> Vec<usize> {
            text.to_ascii_lowercase()
                .match_indices(&query.to_ascii_lowercase())
                .map(|(at, _)| at)
                .collect()
        };
        for (text, query) in [
            ("Foo foo FOO", "foo"),
            ("aaaa", "aa"),
            ("ÄpfelÄ äpfel", "ä"),
            ("ÄpfelÄ äpfel", "PFEL"),
            ("über Über", "Über"),
            ("", "x"),
            ("short", "longer query"),
        ] {
            assert_eq!(
                find_matches(text, query, false),
                old(text, query),
                "{text:?} / {query:?}"
            );
        }
        assert_eq!(find_matches("Foo foo", "foo", true), [4]);
        assert!(find_matches("anything", "", false).is_empty());
    }

    #[test]
    fn the_log_keeps_the_newest_lines_and_its_filter() {
        let keep = *backend::LOG_LINES.start() * 2;
        let mut log = Log::new(keep, true);
        for i in 0..keep + keep / 4 + 1 {
            log.push(
                false,
                if i % 2 == 0 {
                    format!("[even] {i}")
                } else {
                    format!("{i}")
                },
            );
        }
        assert_eq!(log.lines.len(), keep);
        assert_eq!(
            log.lines.last().unwrap().text,
            format!("[even] {}", keep + keep / 4)
        );
        assert_eq!(log.text.lines().count(), keep);
        log.set_filter(Some(0));
        assert_eq!(log.view.len(), keep / 2);
        assert!(log.text.lines().all(|line| line.starts_with("[even]")));
        log.set_keep(keep / 2);
        assert_eq!(log.lines.len(), keep / 2);
        assert_eq!(log.view.len(), keep / 4);
        let revision = log.revision;
        log.clear();
        assert!(log.revision > revision);
        assert_eq!(log.keep, keep / 2);
    }
}
