pub use decode::{
    GameState, Position, ServerTile,
    chat::ChatMessage,
    font, game_state_name, memory, projection, state,
    state::MAX_VARPS,
    strip_tags, widgets,
    widgets::{SubInterface, TreeWidget, Widget, WidgetDetail, WidgetTree},
    worker, world,
    world::{GroundItem, Item, Npc, Player, Projectile, SpotAnim},
    world_select,
    world_select::WorldSelect,
};
pub use ipc::proxy::{VERSION as PROXY_VERSION, error as proxy_error, state as proxy_state};
use ipc::{Header, Incompatible};
pub use ipc::{PROTOCOL_VERSION, state::varp};
use serde::{Deserialize, Serialize};

pub mod account;
pub mod accounts;
pub mod antiban;
pub mod async_input;
pub mod bank_pin;
mod bank_pin_overlay;
pub mod biometrics;
pub mod cache;
pub mod check;
pub mod collision;
pub mod config;
pub mod debug_shapes;
pub mod devtools;
pub mod entry_swaps;
pub use entry_swaps::EntrySwaps;
pub mod files;
pub mod form;
pub mod house;
pub mod http;
pub mod input_jobs;
pub mod item_catalog;
pub mod landmass;
pub mod ledger;
#[cfg(windows)]
pub mod loot_tracker;
pub mod manifest;
pub mod nav;
pub mod pathfinding;
pub mod plugins;
pub mod prices;
pub mod sandbox;
pub mod scene_collision;
pub mod scene_graph;
pub mod sea;
pub mod transports;
pub mod travel;
pub mod us_keys;
mod web;
pub mod wind_mouse;
pub mod worlds;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuLayout {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub rows: MenuRect,
    pub header_height: i32,
    pub row_height: i32,
    pub scroll: i32,
    pub margin: i32,
    pub submenus: Vec<MenuSubmenu>,
    pub edit_button: Option<MenuRect>,
    pub alt: Option<bool>,
    pub editing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuSubmenu {
    pub row: u32,
    pub entries: Vec<MenuEntry>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub rows: MenuRect,
    pub header_height: i32,
    pub row_height: i32,
    pub scroll: i32,
    pub margin: i32,
    pub controls: Vec<MenuControls>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuControls {
    pub edit_kind: i32,
    pub move_first: Option<MenuRect>,
    pub move_down: Option<MenuRect>,
    pub toggle_hidden: Option<MenuRect>,
    pub toggle_promoted: Option<MenuRect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuClick {
    pub entry: MenuEntry,
    pub x: i32,
    pub y: i32,
    pub age: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectedWidget {
    pub verb: String,
    pub name: String,
    pub raw_name: String,
    pub id: i32,
    pub group: i32,
    pub child: i32,
    pub index: i32,
    pub item: i32,
    pub targets: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuEntry {
    pub option: String,
    pub target: String,
    pub raw_target: String,
    pub id: i32,
    pub index: i32,
    pub action: i32,
    pub priority: i32,
    pub x: i32,
    pub y: i32,
    pub kind: u8,
    pub submenu: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityModel {
    pub bounding_box: bool,
    pub orientation: i32,
    pub vertex_count: u32,
    pub corners: Vec<[f32; 2]>,
    pub hull: Vec<[f32; 2]>,
    pub face_count: u32,
    pub faces: Vec<[[f32; 2]; 3]>,
    pub frame_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheLoc {
    pub id: i32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub plane: i32,
    pub size_x: u8,
    pub size_y: u8,
    pub shape: u8,
    pub rotation: u8,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocView {
    pub name: String,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CacheLocFilter {
    pub plane: Option<i32>,
    pub ids: Option<Vec<u32>>,
    pub names: Option<Vec<String>>,
    pub actions: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct LocFilter {
    pub all_planes: bool,
    pub clickable: bool,
    pub ids: Option<Vec<i32>>,
    pub names: Option<Vec<String>>,
}

impl LocFilter {
    pub fn apply(&self, reply: &mut decode::locs::Locs) {
        if let Some(ids) = &self.ids {
            reply.locs.retain(|loc| ids.contains(&loc.id));
        }
        if let Some(wanted) = &self.names {
            let matching: Vec<bool> = reply
                .names
                .iter()
                .map(|name| untagged(&name.replace('\u{a0}', " ")))
                .map(|name| wanted.iter().any(|w| w.eq_ignore_ascii_case(&name)))
                .collect();
            reply.locs.retain(|loc| {
                loc.name
                    .is_some_and(|name| matching.get(usize::from(name)) == Some(&true))
            });
        }
    }
}

fn untagged(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, tag)) = rest.split_once('<')
        && let Some((_, after)) = tag.split_once('>')
    {
        out.push_str(before);
        rest = after;
    }
    out + rest
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loc {
    pub id: i32,
    pub name: Option<String>,
    pub kind: u8,
    pub x: i32,
    pub y: i32,
    pub map_x: i32,
    pub map_y: i32,
    pub plane: i32,
    pub scene_x: i32,
    pub scene_y: i32,
    pub view: Option<i32>,
    pub size_x: u8,
    pub size_y: u8,
    pub shape: Option<u8>,
    pub rotation: Option<u8>,
    pub clickable: bool,
    #[serde(default = "no_animation")]
    pub animation: i32,
}

pub const NO_ANIMATION: i32 = -1;

fn no_animation() -> i32 {
    NO_ANIMATION
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Packet {
    pub sequence: u64,
    pub time_ms: u64,
    pub sent: bool,
    pub opcode: u16,
    pub length: u32,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketLayout {
    pub opcode: u16,
    pub size: i32,
    pub fields: Option<Vec<String>>,
    pub name: Option<String>,
    pub field_names: Vec<Option<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Movement {
    pub x: i32,
    pub y: i32,
    pub plane: Option<i32>,
    pub from_x: i32,
    pub from_y: i32,
    pub from_plane: Option<i32>,
    pub moving: bool,
    pub moved_tick: Option<i32>,
    pub tick: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketPage {
    pub packets: Vec<Packet>,
    pub next: u64,
    pub dropped: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptRun {
    pub sequence: u64,
    pub time_us: u64,
    pub tick: Option<i32>,
    pub end: bool,
    pub event_type: i32,
    pub arg_count: u16,
    pub depth: u8,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptPage {
    pub runs: Vec<ScriptRun>,
    pub next: u64,
    pub dropped: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VarcChange {
    pub sequence: u64,
    pub time_ms: u64,
    pub index: i32,
    pub string: bool,
    pub old: Option<String>,
    pub new: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentLogPage {
    pub lines: Vec<String>,
    pub next: u64,
    pub dropped: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VarcPage {
    pub changes: Vec<VarcChange>,
    pub next: u64,
    pub dropped: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemChange {
    pub sequence: u64,
    pub time_ms: u64,
    pub tick: Option<i32>,
    pub container: i32,
    pub slot: i32,
    pub old_known: bool,
    pub old_item: i32,
    pub old_quantity: i32,
    pub new_item: i32,
    pub new_quantity: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemPage {
    pub changes: Vec<ItemChange>,
    pub next: u64,
    pub dropped: u64,
}

pub const ITEM_CHANGES_NOW: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedItem {
    pub id: i32,
    pub note: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ItemIconRequest {
    pub id: i32,
    pub quantity: i32,
    pub show_count: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: String,
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut hex = Vec::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        hex.push(DIGITS[usize::from(byte >> 4)]);
        hex.push(DIGITS[usize::from(byte & 0xf)]);
    }
    String::from_utf8(hex).expect("hex digits are ASCII")
}

impl Image {
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Self {
        Self {
            width,
            height,
            rgba: hex_lower(rgba),
        }
    }

    pub fn pixels(&self) -> Option<Vec<u8>> {
        let bytes = self.rgba.as_bytes();
        if bytes.len() != self.width as usize * self.height as usize * 8 {
            return None;
        }
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
            .collect()
    }
}

#[cfg(windows)]
mod input;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use input::{act, send as send_input, send_with as send_input_with};
#[cfg(windows)]
pub(crate) use win::paint_overlay;
#[cfg(windows)]
pub use win::{
    ItemWatcher, PacketWatcher, RunGuard, ScriptWatcher, agent_log, boat, cache_archive_files,
    cache_archives, cache_files, cache_locs, chat_messages, check_cache, client_cycle,
    collision_area, connection, dev_options, draw, draw_batch, draw_lines, entry_swaps, enum_def,
    every_item_def, find_path, game_state, game_val_names, ground_items, hold_run, house,
    in_instance, item_changes_wait, item_container, item_containers, item_families, item_icons,
    item_ids, item_names, item_params, item_placeholder, item_stackable, item_two_handed,
    last_script_run, launched_as, list_clients, load, loc_model, loc_shown, locs, map_regions,
    memory_words, menu, menu_click, menu_layout, menu_open, menu_shift, movement, nav_plan,
    npc_actions, npc_hitsplats, npc_model, npc_overhead_text, npc_sizes, npc_type_model, npc_words,
    npcs, outline, packet_layouts, packets, player_hitsplats, player_model, player_overhead_text,
    player_plane, player_words, players, project, project_from, projectiles, proxy,
    raw_packet_layouts, reach_route, reach_tiles, scene_collision, scene_route, screenshot,
    script_runs, sea_room, sea_route, selected_widget, server_tile, set_proxy, spot_anims, sprites,
    sub_interfaces, unload, varbit, varbits_of, varc, varc_changes, varp_value, varps,
    wait_watchers, watch_client, widget, widget_children, widget_dump, widget_model, widget_tree,
    widget_words, world_debug, world_entities, world_reach, world_route, world_select,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proxy {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

impl Proxy {
    pub fn from_args(args: &[&str]) -> Result<Option<Self>, String> {
        match args {
            ["off"] => Ok(None),
            [host, port, login @ ..] if login.len() <= 2 => Ok(Some(Self {
                host: (*host).to_owned(),
                port: port.parse().map_err(|_| format!("Invalid port: {port}"))?,
                username: login.first().copied().unwrap_or_default().to_owned(),
                password: login.get(1).copied().unwrap_or_default().to_owned(),
            })),
            _ => Err("Expected off or <host> <port> [username [password]]".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyStatus {
    pub written: u32,
    pub adopted: u32,
    pub state: i32,
    pub proxied: u32,
    pub failed: u32,
    pub dropped: u32,
    pub last_error: i32,
}

impl ProxyStatus {
    pub fn applied(&self) -> bool {
        self.adopted == self.written
    }

    pub fn last_error(&self) -> Option<String> {
        (self.last_error != proxy_error::NONE).then(|| proxy_error::describe(self.last_error))
    }
}

pub fn dll_version(dll: &[u8]) -> String {
    String::from_utf8_lossy(&ipc::build_id(dll)).into_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Client {
    pub pid: u32,
    pub exe: String,
    pub title: String,
    pub is_64bit: bool,
    pub loaded: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub foreign_bot: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    pub version: String,
    pub protocol: u8,
    pub width: i32,
    pub height: i32,
    #[serde(default)]
    pub mouse_x: Option<i32>,
    #[serde(default)]
    pub mouse_y: Option<i32>,
    pub offsets_found: Option<bool>,
}

impl Connection {
    pub fn from_header(header: Result<Header, Incompatible>) -> Self {
        match header {
            Ok(header) => {
                let mouse = header
                    .mouse()
                    .map(|(x, y)| (x - header.offset_x, y - header.offset_y_top_down()));
                Self {
                    version: header.version(),
                    protocol: header.protocol,
                    width: header.width,
                    height: header.height,
                    mouse_x: mouse.map(|(x, _)| x),
                    mouse_y: mouse.map(|(_, y)| y),
                    offsets_found: header.offsets_found(),
                }
            }
            Err(Incompatible { version, protocol }) => Self {
                version,
                protocol,
                width: -1,
                height: -1,
                mouse_x: None,
                mouse_y: None,
                offsets_found: None,
            },
        }
    }

    pub fn is_compatible(&self) -> bool {
        self.protocol == ipc::PROTOCOL_VERSION
    }

    pub fn problem(&self) -> Option<String> {
        (!self.is_compatible()).then(|| {
            format!("the agent runs protocol {}, this is {}: restart the client and load a matching agent", self.protocol, ipc::PROTOCOL_VERSION)
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadReport {
    pub already_loaded: bool,
    #[serde(default)]
    pub replaced: Option<String>,
    pub connection: Option<Connection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl MouseButton {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "middle" => Ok(Self::Middle),
            other => Err(format!("Invalid button: {other} (left, right or middle)")),
        }
    }
}

fn parse_pid(pid: &str) -> Result<u32, String> {
    pid.parse().map_err(|_| format!("Invalid pid: {pid}"))
}

fn number(s: &str) -> Result<i32, String> {
    s.parse().map_err(|_| format!("Invalid number: {s}"))
}

fn real(s: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("Invalid number: {s}"))
}

fn byte(s: &str) -> Result<u8, String> {
    s.parse()
        .map_err(|_| format!("Invalid color component: {s}"))
}

fn hold(s: &str) -> Result<u32, String> {
    s.parse().map_err(|_| format!("Invalid hold time: {s}"))
}

fn down(s: &str) -> Result<bool, String> {
    match s {
        "down" => Ok(true),
        "up" => Ok(false),
        other => Err(format!("Invalid button/key state: {other} (down or up)")),
    }
}

pub const KEY_HOLD_MS: u32 = 60;
pub const CLICK_HOLD_MS: u32 = 60;

#[derive(Debug, Clone, PartialEq)]
pub struct Act {
    pub request: ipc::state::ActRequest,
    pub mouse: wind_mouse::Options,
    pub hold_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActResult {
    pub status: &'static str,
    pub x: i32,
    pub y: i32,
    pub entry: Option<MenuEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Input {
    Move {
        x: i32,
        y: i32,
    },
    WindMouse {
        x: i32,
        y: i32,
        options: wind_mouse::Options,
    },
    Click {
        button: MouseButton,
        x: i32,
        y: i32,
        hold_ms: u32,
    },
    Button {
        button: MouseButton,
        down: bool,
    },
    Scroll {
        notches: i32,
    },
    Key {
        key: u8,
        down: bool,
    },
    Type {
        text: String,
        hold_ms: u32,
    },
}

impl Input {
    pub fn from_args(args: &[&str]) -> Option<Result<(u32, Self), String>> {
        let [command, pid, rest @ ..] = args else {
            return None;
        };
        let input = Self::parse(command, rest).transpose()?;
        Some(parse_pid(pid).and_then(|pid| Ok((pid, input?))))
    }

    fn parse(command: &str, args: &[&str]) -> Result<Option<Self>, String> {
        Ok(Some(match (command, args) {
            ("move", [x, y]) => Self::Move {
                x: number(x)?,
                y: number(y)?,
            },
            ("wind_mouse", [x, y, speed, wind, gravity, timeout_ms, pace]) => {
                let options = wind_mouse::Options {
                    speed: real(speed)?,
                    wind: real(wind)?,
                    gravity: real(gravity)?,
                    timeout_ms: timeout_ms
                        .parse()
                        .map_err(|_| format!("Invalid timeout: {timeout_ms}"))?,
                    pace: real(pace)?,
                };
                Self::WindMouse {
                    x: number(x)?,
                    y: number(y)?,
                    options,
                }
            }
            ("click", [button, x, y]) => Self::Click {
                button: MouseButton::parse(button)?,
                x: number(x)?,
                y: number(y)?,
                hold_ms: CLICK_HOLD_MS,
            },
            ("click", [button, x, y, hold_ms]) => {
                let hold_ms = hold(hold_ms)?;
                Self::Click {
                    button: MouseButton::parse(button)?,
                    x: number(x)?,
                    y: number(y)?,
                    hold_ms,
                }
            }
            ("button", [button, state]) => Self::Button {
                button: MouseButton::parse(button)?,
                down: down(state)?,
            },
            ("scroll", [notches]) => Self::Scroll {
                notches: number(notches)?,
            },
            ("key", [key, state]) => Self::Key {
                key: key
                    .parse()
                    .map_err(|_| format!("Invalid key code: {key} (0-255)"))?,
                down: down(state)?,
            },
            ("type", [text]) => Self::Type {
                text: text.to_string(),
                hold_ms: KEY_HOLD_MS,
            },
            ("type", [text, hold_ms]) => Self::Type {
                text: text.to_string(),
                hold_ms: hold(hold_ms)?,
            },
            _ => return Ok(None),
        }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Layer {
    #[default]
    World,
    Ui,
}

impl Layer {
    pub fn name(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::Ui => "ui",
        }
    }

    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "world" => Ok(Self::World),
            "ui" => Ok(Self::Ui),
            _ => Err(format!(
                "unknown overlay layer {name:?}, expected \"world\" or \"ui\""
            )),
        }
    }

    pub fn tag(self, color: Rgba) -> Rgba {
        Rgba {
            a: ipc::tag_alpha(color.a, self == Self::Ui),
            ..color
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Overlay {
    Rect {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        color: Rgba,
        layer: Layer,
    },
    Line {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        color: Rgba,
        layer: Layer,
    },
    Clear,
}

impl Overlay {
    pub fn args(&self, pid: u32) -> Vec<String> {
        let pid = pid.to_string();
        match self {
            Self::Rect {
                x1,
                y1,
                x2,
                y2,
                color: Rgba { r, g, b, a },
                layer,
            }
            | Self::Line {
                x1,
                y1,
                x2,
                y2,
                color: Rgba { r, g, b, a },
                layer,
            } => vec![
                "overlay".into(),
                pid,
                if matches!(self, Self::Line { .. }) {
                    "line"
                } else {
                    "rect"
                }
                .into(),
                x1.to_string(),
                y1.to_string(),
                x2.to_string(),
                y2.to_string(),
                r.to_string(),
                g.to_string(),
                b.to_string(),
                a.to_string(),
                layer.name().into(),
            ],
            Self::Clear => vec!["overlay".into(), pid, "clear".into()],
        }
    }

    pub fn from_args(args: &[&str]) -> Option<Result<(u32, Self), String>> {
        let ["overlay", pid, rest @ ..] = args else {
            return None;
        };
        let overlay = Self::parse(rest).transpose()?;
        Some(parse_pid(pid).and_then(|pid| Ok((pid, overlay?))))
    }

    fn parse(args: &[&str]) -> Result<Option<Self>, String> {
        Ok(Some(match args {
            [
                kind @ ("rect" | "line"),
                x1,
                y1,
                x2,
                y2,
                r,
                g,
                b,
                a,
                layer @ ..,
            ] => {
                let (x1, y1, x2, y2) = (number(x1)?, number(y1)?, number(x2)?, number(y2)?);
                let color = Rgba {
                    r: byte(r)?,
                    g: byte(g)?,
                    b: byte(b)?,
                    a: byte(a)?,
                };
                let layer = match layer {
                    [] => Layer::World,
                    [name] => Layer::parse(name)?,
                    _ => return Ok(None),
                };
                if *kind == "line" {
                    Self::Line {
                        x1,
                        y1,
                        x2,
                        y2,
                        color,
                        layer,
                    }
                } else {
                    Self::Rect {
                        x1,
                        y1,
                        x2,
                        y2,
                        color,
                        layer,
                    }
                }
            }
            ["clear"] => Self::Clear,
            _ => return Ok(None),
        }))
    }
}

#[cfg(test)]
mod tests {
    use decode::Chunk;

    use super::*;

    #[test]
    fn inputs_parse_from_args() {
        for (args, input) in [
            (&["move", "10", "20"][..], Input::Move { x: 10, y: 20 }),
            (
                &[
                    "wind_mouse",
                    "-3",
                    "400",
                    "12.5",
                    "0.1",
                    "9",
                    "2500",
                    "1.25",
                ],
                Input::WindMouse {
                    x: -3,
                    y: 400,
                    options: wind_mouse::Options {
                        speed: 12.5,
                        wind: 0.1,
                        gravity: 9.0,
                        timeout_ms: 2500,
                        pace: 1.25,
                    },
                },
            ),
            (
                &["click", "right", "0", "5", "90"],
                Input::Click {
                    button: MouseButton::Right,
                    x: 0,
                    y: 5,
                    hold_ms: 90,
                },
            ),
            (
                &["button", "middle", "down"],
                Input::Button {
                    button: MouseButton::Middle,
                    down: true,
                },
            ),
            (
                &["button", "left", "up"],
                Input::Button {
                    button: MouseButton::Left,
                    down: false,
                },
            ),
            (&["scroll", "-3"], Input::Scroll { notches: -3 }),
            (
                &["key", "37", "down"],
                Input::Key {
                    key: 37,
                    down: true,
                },
            ),
            (
                &["key", "160", "up"],
                Input::Key {
                    key: 160,
                    down: false,
                },
            ),
            (
                &["type", "Hello \"world\"", "45"],
                Input::Type {
                    text: "Hello \"world\"".into(),
                    hold_ms: 45,
                },
            ),
        ] {
            let args: Vec<&str> = [args[0], "32"]
                .into_iter()
                .chain(args[1..].iter().copied())
                .collect();
            assert_eq!(Input::from_args(&args), Some(Ok((32, input))));
        }
        assert_eq!(Input::from_args(&["list"]), None);
        assert_eq!(
            Input::from_args(&["type", "1", "hi"]),
            Some(Ok((
                1,
                Input::Type {
                    text: "hi".into(),
                    hold_ms: KEY_HOLD_MS
                }
            )))
        );
        assert!(matches!(
            Input::from_args(&["key", "1", "256", "down"]),
            Some(Err(_))
        ));
        assert!(matches!(
            Input::from_args(&["button", "1", "left", "held"]),
            Some(Err(_))
        ));
    }

    #[test]
    fn a_loc_filter_keeps_the_wanted_ids_and_whole_names() {
        let names = ["<col=00ffff>Oak\u{a0}tree</col>", "Oak tree stump", "a < b"];
        let loc = |id, name| decode::locs::Loc {
            id,
            x: 0,
            y: 0,
            size_x: 1,
            size_y: 1,
            kind: 0,
            shape: None,
            rotation: None,
            plane: 0,
            clickable: true,
            name,
            decoration_height: 0,
            animation: NO_ANIMATION,
        };
        let kept = |ids: Option<&[i32]>, wanted: Option<&[&str]>| {
            let mut reply = decode::locs::Locs {
                locs: vec![
                    loc(1, Some(0)),
                    loc(2, Some(1)),
                    loc(3, Some(2)),
                    loc(4, None),
                ],
                names: names.map(str::to_owned).to_vec(),
                ..Default::default()
            };
            LocFilter {
                ids: ids.map(<[i32]>::to_vec),
                names: wanted.map(|w| w.iter().map(|&n| n.to_owned()).collect()),
                ..Default::default()
            }
            .apply(&mut reply);
            reply.locs.iter().map(|loc| loc.id).collect::<Vec<_>>()
        };
        assert_eq!(kept(None, None), [1, 2, 3, 4]);
        assert_eq!(kept(Some(&[4, 2]), None), [2, 4]);
        assert_eq!(kept(None, Some(&["OAK TREE"])), [1]);
        assert_eq!(kept(None, Some(&["oak", "A < B"])), [3]);
        assert_eq!(kept(Some(&[2]), Some(&["oak tree"])), [0; 0]);
    }

    #[test]
    fn chunk_of_a_position() {
        let position = Position {
            local_x: 0,
            local_y: 0,
            x: 3213,
            y: 3428,
            plane: Some(0),
        };
        assert_eq!(position.chunk(), Chunk { x: 50, y: 53 });
        assert_eq!(position.chunk().id(), 12853);
    }
}
