use std::sync::{
    OnceLock,
    atomic::{AtomicU32, Ordering},
};

use ipc::state::{Layout, MenuEntryInfo, MenuStateLayout, menu_kind, part, text};
use serde::{Deserialize, Serialize};

use crate::memory::{Memory, byte};
use crate::menu_swaps::{self, Swap};

const SEARCH: u64 = 0x2000;
pub const MAX_ENTRIES: u64 = 500;
const EXAMINE_PRIORITY: i32 = 0x7fff_fffe;
const TILE_X: u64 = 0x14;
const TILE_Y: u64 = 0x18;

static VECTOR: AtomicU32 = AtomicU32::new(0);
static MINIMENU: AtomicU32 = AtomicU32::new(u32::MAX);
static FILTERS: OnceLock<Vec<Filter>> = OnceLock::new();
static FOLLOWERS: OnceLock<FollowerFilter> = OnceLock::new();
const MAX_LOCAL_FOLLOWERS: u64 = 64;
const FOLLOWER_SLOT: u64 = 4;
const NPC_ATTACK_HIDDEN: u8 = 3;
const NPC_ATTACK: &[u8] = b"Attack";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Test {
    #[default]
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Condition {
    pub field: u16,
    pub size: u8,
    pub test: Test,
    pub value: i32,
}

impl Condition {
    fn holds(&self, memory: &impl Memory, base: u64) -> Option<bool> {
        let at = base + u64::from(self.field);
        let read = match self.size {
            1 => byte(memory, at)? as i8 as i32,
            2 => {
                let mut b = [0; 2];
                memory.read(at, &mut b).then_some(())?;
                i16::from_le_bytes(b) as i32
            }
            _ => memory.i32(at)?,
        };
        let value = match self.size {
            1 => self.value as i8 as i32,
            2 => self.value as i16 as i32,
            _ => self.value,
        };
        Some(match self.test {
            Test::Eq => read == value,
            Test::Ne => read != value,
            Test::Lt => read < value,
            Test::Le => read <= value,
            Test::Gt => read > value,
            Test::Ge => read >= value,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub setting: Vec<Condition>,
    pub line: Vec<Condition>,
}

pub fn set_filters(filters: Vec<Filter>) {
    let _ = FILTERS.set(filters);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FollowerFilter {
    pub type_flag: u16,
    pub local_list: u32,
    pub index_table: u32,
}

pub fn set_follower_filter(filter: FollowerFilter) {
    let _ = FOLLOWERS.set(filter);
}

fn all_hold(conditions: &[Condition], memory: &impl Memory, base: u64) -> bool {
    conditions
        .iter()
        .all(|c| c.holds(memory, base) == Some(true))
}

#[derive(Debug, Clone, Copy)]
pub struct MenuObject {
    pub object: u64,
    pub module_base: u64,
    pub entry_vtable: u64,
    pub rules: MenuStateLayout,
    pub ordered: bool,
}

impl MenuObject {
    pub fn current(memory: &impl Memory, layout: &Layout) -> Option<Self> {
        if !layout.has(part::MENU) {
            return None;
        }
        let client = ipc::read::client(memory, layout)?;
        Some(Self {
            object: memory.ptr(client + layout.menu.object as u64)?,
            module_base: layout.module_base,
            entry_vtable: layout.module_base + layout.menu.entry_vtable as u64,
            rules: layout.menu,
            ordered: layout.has(part::MENU_ORDER),
        })
    }

    pub fn entries_offset(&self, memory: &impl Memory) -> Option<u64> {
        let known = VECTOR.load(Ordering::Relaxed);
        if known != 0 {
            return Some(known as u64);
        }
        let size = self.rules.entry_size as u64;
        for offset in (0..SEARCH).step_by(8) {
            let (Some(begin), Some(end), Some(cap)) = (
                memory.u64(self.object + offset),
                memory.u64(self.object + offset + 8),
                memory.u64(self.object + offset + 16),
            ) else {
                continue;
            };
            if begin == 0
                || end <= begin
                || cap < end
                || (end - begin) % size != 0
                || (cap - begin) % size != 0
                || (end - begin) / size > MAX_ENTRIES
            {
                continue;
            }
            if memory.u64(begin) == Some(self.entry_vtable) {
                VECTOR.store(offset as u32, Ordering::Relaxed);
                return Some(offset);
            }
        }
        None
    }

    pub fn minimenu(&self, memory: &impl Memory) -> Option<u64> {
        let known = MINIMENU.load(Ordering::Relaxed);
        if known != u32::MAX {
            return Some(self.object + known as u64);
        }
        let vtable = self.module_base + self.rules.minimenu_vtable as u64;
        let offset = (0..SEARCH)
            .step_by(8)
            .find(|&offset| memory.u64(self.object + offset) == Some(vtable))?;
        MINIMENU.store(offset as u32, Ordering::Relaxed);
        Some(self.object + offset)
    }

    pub fn entry(&self, memory: &impl Memory, e: u64) -> Option<MenuEntryInfo> {
        if memory.u64(e)? != self.entry_vtable {
            return None;
        }
        let r = &self.rules;
        let mut info = MenuEntryInfo::default();
        string(memory, e + r.option as u64, &mut info.option);
        string(memory, e + r.target as u64, &mut info.target);
        let ids = e + r.ids as u64;
        info.id = memory.i32(ids)?;
        info.index = memory.i32(ids + 4)?;
        info.action = memory.i32(ids + 8)?;
        info.x = memory.i32(ids + TILE_X)?;
        info.y = memory.i32(ids + TILE_Y)?;
        info.priority = memory.i32(e + r.priority as u64)?;
        info.kind = byte(memory, e + r.kind as u64).unwrap_or(0);
        info.category = byte(memory, e + r.category as u64).unwrap_or(0);
        info.cancel = byte(memory, e + r.cancel as u64).unwrap_or(0);
        Some(info)
    }

    pub fn sorted_entries(
        &self,
        memory: &impl Memory,
        layout: &Layout,
    ) -> Option<Vec<MenuEntryInfo>> {
        let swaps = self.swaps(memory, layout, SwapSet::Active);
        let entries = self
            .lines(memory, layout)?
            .sorted(&swaps.unwrap_or_default());
        Some(entries.into_iter().map(|(info, _)| info).collect())
    }

    fn lines(&self, memory: &impl Memory, layout: &Layout) -> Option<Lines> {
        let settings = self.settings(memory, layout);
        let filters: Vec<&Filter> = self
            .minimenu(memory)
            .zip(FILTERS.get())
            .map(|(minimenu, filters)| {
                filters
                    .iter()
                    .filter(|f| all_hold(&f.setting, memory, minimenu))
                    .collect()
            })
            .unwrap_or_default();
        let no_npc_attack = settings
            .as_ref()
            .is_some_and(|s| s.npc_attack == NPC_ATTACK_HIDDEN);
        let at = self.object + self.entries_offset(memory)?;
        let size = self.rules.entry_size as u64;
        let (items, addresses) = menu_swaps::vector(memory, at, size, MAX_ENTRIES)?;
        let dropped = |e: u64, info: &MenuEntryInfo| {
            filters.iter().any(|f| all_hold(&f.line, &items, e))
                || (no_npc_attack
                    && info.kind == menu_kind::NPC
                    && text(&info.option) == NPC_ATTACK)
                || self.foreign_follower(memory, layout, info)
        };
        let mut entries = Vec::new();
        for e in addresses {
            let info = self.entry(&items, e)?;
            if !dropped(e, &info) {
                let extra = self.extra(&items, layout, e, &info, settings.is_some())?;
                entries.push((info, extra));
            }
        }
        Some(Lines { entries, settings })
    }

    pub fn swaps(&self, memory: &impl Memory, layout: &Layout, set: SwapSet) -> Option<Vec<Swap>> {
        if !layout.has(part::MENU_SWAPS) {
            return None;
        }
        let r = &self.rules;
        let at = match set {
            SwapSet::Normal => self.object,
            SwapSet::Alt => self.object + r.swaps_alt as u64,
            SwapSet::Active => memory.ptr(self.object + r.swaps_active as u64)?,
        };
        menu_swaps::read_set(memory, at)
    }

    fn settings(&self, memory: &impl Memory, layout: &Layout) -> Option<Settings> {
        if !layout.has(part::MENU_SETTINGS) {
            return None;
        }
        let r = &self.rules;
        let minimenu = self.minimenu(memory)?;
        let client = ipc::read::client(memory, layout)?;
        let (_, me) = ipc::read::local_player(memory, layout)?;
        Some(Settings {
            player_attack: byte(memory, minimenu + r.player_attack as u64)?,
            npc_attack: byte(memory, minimenu + r.npc_attack as u64)?,
            follower: byte(memory, minimenu + r.follower as u64)?,
            local_index: memory.i32(client + layout.player.player_index as u64)?,
            local_level: memory.i32(me + r.player_level as u64)?,
            local_team: memory.i32(me + r.player_team as u64)?,
        })
    }

    fn player_level(&self, memory: &impl Memory, layout: &Layout, index: i32) -> Option<i32> {
        let (view, _) = ipc::read::local_player(memory, layout)?;
        let player = ipc::read::table_get(memory, view + layout.player.players as u64, index)?;
        memory.i32(player + self.rules.player_level as u64)
    }

    fn npc_definition(memory: &impl Memory, layout: &Layout, index: i32) -> Option<u64> {
        let w = &layout.world;
        let npc = crate::world::actor_at(memory, w, w.npc_table, index)?;
        memory.ptr(npc + w.npc_definition as u64)
    }

    fn local_follower(
        &self,
        memory: &impl Memory,
        layout: &Layout,
        f: &FollowerFilter,
        index: i32,
    ) -> bool {
        let Some(client) = ipc::read::client(memory, layout) else {
            return false;
        };
        let list = client + u64::from(f.local_list);
        let (Some(begin), Some(end), Some(table)) = (
            memory.u64(list),
            memory.u64(list + 8),
            memory.ptr(self.module_base + u64::from(f.index_table)),
        ) else {
            return false;
        };
        let count = end.saturating_sub(begin) / FOLLOWER_SLOT;
        (0..count.min(MAX_LOCAL_FOLLOWERS)).any(|k| {
            let mut npc = [0u8; 2];
            memory.i32(begin + k * FOLLOWER_SLOT).is_some_and(|slot| {
                memory.read(
                    table.wrapping_add((slot as i64 * FOLLOWER_SLOT as i64) as u64),
                    &mut npc,
                ) && i32::from(u16::from_le_bytes(npc)) == index
            })
        })
    }

    fn foreign_follower(
        &self,
        memory: &impl Memory,
        layout: &Layout,
        info: &MenuEntryInfo,
    ) -> bool {
        let Some(f) = FOLLOWERS.get() else {
            return false;
        };
        info.kind == menu_kind::NPC
            && Self::npc_definition(memory, layout, info.index)
                .and_then(|d| byte(memory, d + u64::from(f.type_flag)))
                .is_some_and(|flag| flag != 0)
            && !self.local_follower(memory, layout, f, info.index)
    }

    fn npc_type(&self, memory: &impl Memory, layout: &Layout, index: i32) -> Option<(i32, bool)> {
        let definition = Self::npc_definition(memory, layout, index)?;
        Some((
            memory.i32(definition + self.rules.npc_level as u64)?,
            byte(memory, definition + self.rules.npc_follower as u64)? != 0,
        ))
    }

    fn extra(
        &self,
        memory: &impl Memory,
        layout: &Layout,
        e: u64,
        info: &MenuEntryInfo,
        settings: bool,
    ) -> Option<Extra> {
        let r = &self.rules;
        let key = if self.ordered {
            memory.u64(e + r.order_key as u64)? as i64
        } else {
            0
        };
        let fixed = layout.has(part::MENU_SWAPS) && byte(memory, e + r.swap_flag as u64)? != 0;
        if !settings {
            return Some(Extra {
                key,
                fixed,
                ..Extra::default()
            });
        }
        let (level, follower) = match info.kind {
            menu_kind::PLAYER => (self.player_level(memory, layout, info.index), false),
            menu_kind::NPC => match self.npc_type(memory, layout, info.index) {
                Some((level, follower)) => (Some(level), follower),
                None => (None, false),
            },
            _ => (None, false),
        };
        Some(Extra {
            key,
            team: byte(memory, e + r.team as u64)?,
            flag: byte(memory, e + r.flag as u64)?,
            level,
            follower,
            fixed,
        })
    }

    pub fn open(&self, memory: &impl Memory, layout: &Layout) -> Option<bool> {
        layout
            .has(part::MENU_OPEN)
            .then(|| memory.u64(self.object + self.rules.open as u64))
            .flatten()
            .map(|v| v != 0)
    }

    pub fn click(
        &self,
        memory: &impl Memory,
        layout: &Layout,
    ) -> Option<(MenuEntryInfo, i32, i32, i32)> {
        if !layout.has(part::MENU_CLICK) {
            return None;
        }
        let r = &self.rules;
        let minimenu = self.minimenu(memory)?;
        let x = minimenu + r.click_x as u64;
        Some((
            self.entry(memory, minimenu + r.click_entry as u64)?,
            memory.i32(x)?,
            memory.i32(x + 4)?,
            memory.i32(minimenu + r.click_counter as u64)?,
        ))
    }

    pub fn selection(
        &self,
        memory: &impl Memory,
        layout: &Layout,
    ) -> Option<(MenuEntryInfo, bool)> {
        if !layout.has(part::SELECTION) {
            return None;
        }
        let r = &self.rules;
        let s = self.object + r.selection as u64;
        let mut info = MenuEntryInfo::default();
        string(memory, s + r.selection_verb as u64, &mut info.option);
        string(memory, s + r.selection_name as u64, &mut info.target);
        info.id = memory.i32(s + r.selection_id as u64)?;
        info.index = memory.i32(s + r.selection_child as u64)?;
        info.action = memory.i32(s + r.selection_item as u64)?;
        info.kind = byte(memory, s + r.selection_flags as u64).unwrap_or(0);
        let selected = byte(memory, s + r.selection_selected as u64)? != 0;
        Some((info, selected))
    }
}

pub fn string(memory: &impl Memory, address: u64, out: &mut [u8]) {
    let (Some(ptr), Some(len)) = (memory.u64(address), memory.u64(address + 8)) else {
        return;
    };
    let len = (len as usize).min(out.len() - 1);
    if ptr != 0 && len > 0 {
        memory.read(ptr, &mut out[..len]);
    }
}

const PLAYER_INDEX_LIMIT: u32 = 0x7ff;

#[derive(Debug, Clone, Copy, Default)]
struct Extra {
    key: i64,
    team: u8,
    flag: u8,
    level: Option<i32>,
    follower: bool,
    fixed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwapSet {
    Active,
    Normal,
    Alt,
}

fn swap_key(swaps: &[Swap], entry: &MenuEntryInfo, extra: &Extra) -> Option<i32> {
    if swaps.is_empty() {
        return Some(0);
    }
    let target = String::from_utf8_lossy(text(&entry.target));
    let option = String::from_utf8_lossy(text(&entry.option));
    if menu_swaps::hidden(swaps, &target, entry.id, &option) {
        return None;
    }
    let moves = entry.priority != EXAMINE_PRIORITY
        && entry.priority != -1
        && entry.cancel == 0
        && entry.kind != menu_kind::TILE
        && entry.kind != menu_kind::PLAYER
        && !extra.fixed;
    let key = moves.then(|| menu_swaps::option_key(swaps, &target, entry.id, &option, &[]));
    Some(key.flatten().unwrap_or(0))
}

#[derive(Debug, Clone, Copy)]
struct Settings {
    player_attack: u8,
    npc_attack: u8,
    follower: u8,
    local_index: i32,
    local_level: i32,
    local_team: i32,
}

fn attack_choice(setting: u8, extra: &Extra, settings: &Settings) -> u8 {
    match setting {
        0 if extra.level.unwrap_or(0) <= settings.local_level => 2,
        0 | 1 => 1,
        2 => 2,
        4 if extra.flag != 0 => 1,
        4 => 2,
        _ => 0,
    }
}

fn player_attack(entry: &MenuEntryInfo, extra: &Extra, settings: &Settings) -> u8 {
    if entry.kind != menu_kind::PLAYER
        || settings.player_attack == 3
        || entry.index as u32 > PLAYER_INDEX_LIMIT
    {
        0
    } else if extra.team != 0 && settings.local_team != 0 {
        if i32::from(extra.team) != settings.local_team {
            2
        } else {
            1
        }
    } else {
        attack_choice(settings.player_attack, extra, settings)
    }
}

fn npc_attack(entry: &MenuEntryInfo, extra: &Extra, settings: &Settings) -> u8 {
    if entry.kind != menu_kind::NPC {
        0
    } else {
        attack_choice(settings.npc_attack, extra, settings)
    }
}

fn rank(entry: &MenuEntryInfo, extra: &Extra, swap_key: i32, settings: Option<&Settings>) -> i8 {
    if entry.cancel != 0 {
        return -4;
    }
    if entry.priority == EXAMINE_PRIORITY {
        return -3;
    }
    if settings.is_some_and(|s| s.follower != 0 && entry.kind == menu_kind::NPC && extra.follower) {
        return -2;
    }
    let category = match swap_key {
        0 => entry.category,
        key if key > 0 => 0,
        _ => 2,
    };
    if entry.kind == menu_kind::WIDGET && category <= 1 {
        return 1;
    }
    let deprioritised = |choice: fn(&MenuEntryInfo, &Extra, &Settings) -> u8| {
        if settings.is_some_and(|s| choice(entry, extra, s) == 1) {
            -2
        } else {
            0
        }
    };
    match category {
        1 => -1,
        2 => -2,
        3 => deprioritised(player_attack),
        4 => deprioritised(npc_attack),
        _ => 0,
    }
}

struct Lines {
    entries: Vec<(MenuEntryInfo, Extra)>,
    settings: Option<Settings>,
}

impl Lines {
    fn sorted(&self, swaps: &[Swap]) -> Vec<(MenuEntryInfo, i32)> {
        let settings = self.settings.as_ref();
        let own = |e: &MenuEntryInfo| {
            settings.is_some_and(|s| e.kind == menu_kind::PLAYER && e.index == s.local_index)
        };
        let mut lines: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(e, x)| swap_key(swaps, e, x).map(|key| (e, x, key)))
            .collect();
        lines.sort_by(|(a, xa, ka), (b, xb, kb)| {
            rank(b, xb, *kb, settings)
                .cmp(&rank(a, xa, *ka, settings))
                .then(own(b).cmp(&own(a)))
                .then(a.action.cmp(&b.action))
                .then(xb.key.cmp(&xa.key))
                .then(a.index.cmp(&b.index))
                .then(kb.cmp(ka))
                .then(a.priority.cmp(&b.priority))
        });
        lines.into_iter().map(|(e, _, key)| (*e, key)).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub option: Vec<u8>,
    pub target: Vec<u8>,
    pub id: i32,
    pub index: i32,
    pub action: i32,
    pub priority: i32,
    pub x: i32,
    pub y: i32,
    pub kind: u8,
    pub submenu: bool,
    #[serde(default)]
    pub swap_key: i32,
}

impl From<&MenuEntryInfo> for Entry {
    fn from(e: &MenuEntryInfo) -> Self {
        Self {
            option: text(&e.option).to_vec(),
            target: text(&e.target).to_vec(),
            id: e.id,
            index: e.index,
            action: e.action,
            priority: e.priority,
            x: e.x,
            y: e.y,
            kind: e.kind,
            submenu: e.submenu != 0,
            swap_key: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Click {
    pub entry: Entry,
    pub x: i32,
    pub y: i32,
    pub age: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub entry: Entry,
    pub selected: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub rows_x: i32,
    pub rows_y: i32,
    pub rows_width: i32,
    pub rows_height: i32,
    pub header_height: i32,
    pub row_height: i32,
    pub scroll: i32,
    pub margin: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Controls {
    pub edit_kind: i32,
    pub move_first: Option<Rect>,
    pub move_down: Option<Rect>,
    pub toggle_hidden: Option<Rect>,
    pub toggle_promoted: Option<Rect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submenu {
    pub row: u32,
    pub entries: Vec<Entry>,
    pub geometry: Geometry,
    pub controls: Vec<Controls>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    pub entries: Vec<Entry>,
    pub geometry: Option<Geometry>,
    pub submenus: Vec<Submenu>,
    pub edit_button: Option<Rect>,
    pub alt: Option<bool>,
    pub editing: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Menu {
    pub open: Option<bool>,
    pub entries: Option<Vec<Entry>>,
    pub entries_alt: Option<Vec<Entry>>,
    pub swaps: Option<Vec<Swap>>,
    pub swaps_alt: Option<Vec<Swap>>,
    pub opened: Option<Opened>,
    pub click: Option<Click>,
    pub selection: Option<Selection>,
}

pub fn menu(memory: &impl Memory, layout: &Layout) -> Menu {
    let Some(menu) = MenuObject::current(memory, layout) else {
        return Menu::default();
    };
    let open = menu.open(memory, layout);
    let swaps = menu.swaps(memory, layout, SwapSet::Normal);
    let swaps_alt = menu.swaps(memory, layout, SwapSet::Alt);
    let lines = (open == Some(false))
        .then(|| menu.lines(memory, layout))
        .flatten();
    let closed = |swaps: &Option<Vec<Swap>>| {
        let sorted = lines.as_ref()?.sorted(swaps.as_deref().unwrap_or_default());
        let entry = |(info, swap_key): &(MenuEntryInfo, i32)| Entry {
            swap_key: *swap_key,
            ..Entry::from(info)
        };
        Some(sorted.iter().map(entry).collect())
    };
    let entries = closed(&swaps);
    let entries_alt = closed(&swaps_alt);
    Menu {
        open,
        entries,
        entries_alt,
        swaps,
        swaps_alt,
        opened: None,
        click: menu.click(memory, layout).map(|(entry, x, y, age)| Click {
            entry: Entry::from(&entry),
            x,
            y,
            age,
        }),
        selection: menu
            .selection(memory, layout)
            .map(|(entry, selected)| Selection {
                entry: Entry::from(&entry),
                selected,
            }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{Counting, Fake};

    const BASE: u64 = 0x1000_0000;
    const CLIENT: u64 = 0x2000_0000;
    const OBJECT: u64 = 0x3000_0000;
    const ENTRIES: u64 = 0x4000_0000;
    const STRINGS: u64 = 0x5000_0000;
    const SIZE: u64 = 0x100;

    fn layout() -> Layout {
        let mut layout = Layout {
            found: part::MENU | part::MENU_OPEN,
            module_base: BASE,
            client: 0x100,
            ..Layout::default()
        };
        layout.menu = MenuStateLayout {
            object: 0x10,
            entry_vtable: 0x50,
            entry_size: SIZE as u32,
            option: 0x08,
            target: 0x20,
            ids: 0x40,
            priority: 0x60,
            kind: 0x64,
            category: 0x65,
            cancel: 0x66,
            open: 0x400,
            ..MenuStateLayout::default()
        };
        layout
    }

    fn string(memory: &mut Fake, at: u64, slot: u64, text: &str) {
        let data = STRINGS + slot * 0x100;
        memory.put(data, text.as_bytes());
        memory.put_u64(at, data);
        memory.put_u64(at + 8, text.len() as u64);
    }

    fn menu(entries: &[(&str, u8, i32, u8)]) -> Fake {
        let mut memory = Fake::default();
        memory.put(ENTRIES, &vec![0; SIZE as usize * entries.len()]);
        memory.put_u64(BASE + 0x100, CLIENT);
        memory.put_u64(CLIENT + 0x10, OBJECT);
        memory.put_u64(OBJECT + 0x40, ENTRIES);
        memory.put_u64(OBJECT + 0x48, ENTRIES + SIZE * entries.len() as u64);
        memory.put_u64(OBJECT + 0x50, ENTRIES + SIZE * 8);
        memory.put_u64(OBJECT + 0x400, 0);
        for (i, &(option, kind, priority, cancel)) in entries.iter().enumerate() {
            let e = ENTRIES + SIZE * i as u64;
            memory.put_u64(e, BASE + 0x50);
            string(&mut memory, e + 0x08, i as u64 * 2, option);
            string(&mut memory, e + 0x20, i as u64 * 2 + 1, "Seed");
            memory.put_i32(e + 0x40, i as i32);
            memory.put_i32(e + 0x44, -1);
            memory.put_i32(e + 0x48, -1);
            memory.put_i32(e + 0x54, 3188);
            memory.put_i32(e + 0x58, 3426 + i as i32);
            memory.put_i32(e + 0x60, priority);
            memory.put(e + 0x64, &[kind, 0, cancel]);
        }
        memory
    }

    fn options(menu: &Menu) -> Vec<String> {
        menu.entries
            .iter()
            .flatten()
            .map(|e| String::from_utf8_lossy(&e.option).into_owned())
            .collect()
    }

    #[test]
    fn a_closed_menu_reads_with_the_left_click_first() {
        let memory = menu(&[
            ("Cancel", 0, 0, 1),
            ("Walk here", menu_kind::TILE, 0x7fff_ffff, 0),
            ("Examine", 4, EXAMINE_PRIORITY, 0),
            ("Take", 4, 0, 0),
        ]);
        let read = super::menu(&memory, &layout());
        assert_eq!(read.open, Some(false));
        assert_eq!(options(&read), ["Take", "Walk here", "Examine", "Cancel"]);
        let take = &read.entries.unwrap()[0];
        assert_eq!((take.x, take.y), (3188, 3429));
    }

    #[test]
    fn a_line_costs_one_read_per_text() {
        let layout = layout();
        let reads = |lines: usize| {
            let memory = menu(&vec![("Take", 4, 0, 0); lines]);
            let counting = Counting(&memory, Default::default());
            let object = MenuObject::current(&counting, &layout).unwrap();
            object.entries_offset(&counting).unwrap();
            counting.1.set(0);
            let read = object.sorted_entries(&counting, &layout).unwrap();
            assert_eq!(read.len(), lines);
            counting.1.get()
        };
        assert_eq!(reads(7) - reads(2), 5 * 2);
    }

    #[test]
    fn a_closed_menu_follows_the_clients_order() {
        let mut memory = menu(&[
            ("Cancel", 0, 0, 1),
            ("Walk here", menu_kind::TILE, 0x7fff_ffff, 0),
            ("Follow", 6, 3, 0),
            ("Trade with", 6, 4, 0),
            ("Follow", 6, 3, 0),
            ("Trade with", 6, 4, 0),
            ("Examine", 4, EXAMINE_PRIORITY, 0),
            ("Use", menu_kind::WIDGET, 0, 0),
        ]);
        let mut layout = layout();
        layout.found |= part::MENU_ORDER;
        layout.menu.order_key = 0x70;
        for (i, (index, category)) in [
            (0, 0),
            (0, 0),
            (9, 1),
            (9, 1),
            (4, 1),
            (4, 1),
            (0, 0),
            (0, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let e = ENTRIES + SIZE * i as u64;
            memory.put_i32(e + 0x44, index);
            memory.put(e + 0x65, &[category]);
            memory.put_u64(e + 0x70, 0);
        }
        let read = super::menu(&memory, &layout);
        let rows: Vec<(String, i32)> = read
            .entries
            .unwrap()
            .iter()
            .map(|e| (String::from_utf8_lossy(&e.option).into_owned(), e.index))
            .collect();
        let expected = [
            ("Use", 0),
            ("Walk here", 0),
            ("Follow", 4),
            ("Trade with", 4),
            ("Follow", 9),
            ("Trade with", 9),
            ("Examine", 0),
            ("Cancel", 0),
        ];
        assert_eq!(rows, expected.map(|(o, i)| (o.to_string(), i)).to_vec());
    }

    fn entry(option: &str, kind: u8, category: u8, index: i32, priority: i32) -> MenuEntryInfo {
        let mut e = MenuEntryInfo {
            kind,
            category,
            index,
            priority,
            ..MenuEntryInfo::default()
        };
        e.option[..option.len()].copy_from_slice(option.as_bytes());
        e
    }

    fn level(level: i32) -> Extra {
        Extra {
            level: Some(level),
            ..Extra::default()
        }
    }

    fn settings(player_attack: u8, npc_attack: u8, local_team: i32) -> Settings {
        Settings {
            player_attack,
            npc_attack,
            follower: 1,
            local_index: 7,
            local_level: 50,
            local_team,
        }
    }

    #[test]
    fn attack_options_follow_the_attack_option_settings() {
        let by_level = settings(1, 0, 0);
        let s = Some(&by_level);
        let npc = entry("Attack", menu_kind::NPC, 4, 30, 1);
        assert_eq!(rank(&npc, &level(100), 0, s), -2);
        assert_eq!(rank(&npc, &level(50), 0, s), 0);
        let player = entry("Attack", menu_kind::PLAYER, 3, 9, 1);
        assert_eq!(rank(&player, &level(3), 0, s), -2);
        let left = settings(2, 1, 0);
        assert_eq!(rank(&player, &level(126), 0, Some(&left)), 0);
        assert_eq!(rank(&npc, &level(1), 0, Some(&left)), -2);
        let flagged = Extra {
            flag: 1,
            ..level(1)
        };
        let unreachable = settings(4, 4, 0);
        assert_eq!(rank(&npc, &flagged, 0, Some(&unreachable)), -2);
        assert_eq!(rank(&npc, &level(1), 0, Some(&unreachable)), 0);
        assert_eq!(rank(&npc, &level(100), 0, None), 0);
    }

    #[test]
    fn a_team_mate_is_right_click_and_an_enemy_left_click() {
        let s = settings(0, 0, 5);
        let player = entry("Attack", menu_kind::PLAYER, 3, 2, 1);
        let team = |team: u8| Extra {
            team,
            level: Some(126),
            ..Extra::default()
        };
        assert_eq!(rank(&player, &team(5), 0, Some(&s)), -2);
        assert_eq!(rank(&player, &team(6), 0, Some(&s)), 0);
    }

    #[test]
    fn followers_and_player_options_rank_below_walk_here() {
        let s = settings(0, 0, 0);
        let pet = Extra {
            follower: true,
            ..Extra::default()
        };
        let walk = entry("Walk here", menu_kind::TILE, 0, -1, WALK);
        assert_eq!(rank(&walk, &Extra::default(), 0, Some(&s)), 0);
        assert_eq!(
            rank(
                &entry("Pick-up", menu_kind::NPC, 0, 40, 1),
                &pet,
                0,
                Some(&s)
            ),
            -2
        );
        assert_eq!(
            rank(
                &entry("Follow", menu_kind::PLAYER, 1, 9, 3),
                &Extra::default(),
                0,
                Some(&s)
            ),
            -1
        );
        assert_eq!(
            rank(
                &entry("Use", menu_kind::WIDGET, 0, 0, 0),
                &Extra::default(),
                0,
                Some(&s)
            ),
            1
        );
    }

    #[test]
    fn your_own_player_comes_first_among_equals() {
        let s = settings(0, 0, 0);
        let lines = Lines {
            entries: vec![
                (
                    entry("Follow", menu_kind::PLAYER, 1, 9, 3),
                    Extra::default(),
                ),
                (
                    entry("Follow", menu_kind::PLAYER, 1, 7, 3),
                    Extra::default(),
                ),
            ],
            settings: Some(s),
        };
        let read: Vec<i32> = lines.sorted(&[]).iter().map(|(e, _)| e.index).collect();
        assert_eq!(read, [7, 9]);
    }

    fn named(option: &str, target: &str, kind: u8, index: i32, priority: i32) -> MenuEntryInfo {
        let mut e = entry(option, kind, 0, index, priority);
        e.target[..target.len()].copy_from_slice(target.as_bytes());
        e.action = index;
        e
    }

    fn swapped(entries: &[MenuEntryInfo], file: &[(&str, &[&str])]) -> Vec<String> {
        let swaps: Vec<Swap> = file
            .iter()
            .map(|(target, options)| Swap {
                target: (*target).into(),
                options: options
                    .iter()
                    .map(|o| menu_swaps::SwapOption {
                        option: o.trim_start_matches(['-', '!']).into(),
                        below_walk: o.starts_with('-'),
                        hidden: o.starts_with('!'),
                        ..Default::default()
                    })
                    .collect(),
                ..Swap::default()
            })
            .collect();
        let lines = Lines {
            entries: entries.iter().map(|e| (*e, Extra::default())).collect(),
            settings: None,
        };
        lines
            .sorted(&swaps)
            .iter()
            .map(|(e, _)| {
                format!(
                    "{} {}",
                    String::from_utf8_lossy(text(&e.option)),
                    String::from_utf8_lossy(text(&e.target))
                )
                .trim_end()
                .to_owned()
            })
            .collect()
    }

    fn crowd() -> Vec<MenuEntryInfo> {
        let mut walk = entry("Walk here", menu_kind::TILE, 0, -1, WALK);
        walk.action = 50;
        vec![
            named("Talk-to", "Man", menu_kind::NPC, 1, 1),
            named("Pickpocket", "Man", menu_kind::NPC, 1, 3),
            named("Examine", "Man", menu_kind::NPC, 1, EXAMINE_PRIORITY),
            named("Attack", "Imp", menu_kind::NPC, 2, 2),
            named("Talk-to", "Imp", menu_kind::NPC, 2, 1),
            walk,
        ]
    }

    #[test]
    fn lines_that_tie_keep_the_order_the_client_added_them_in() {
        let item = |option: &str, category: u8, priority: i32| {
            let mut e = named(option, "Max cape", menu_kind::WIDGET, 4, priority);
            e.category = category;
            e
        };
        let lines = [
            item("Wear", 0, 2),
            item("Use", 1, 5),
            item("Tele to POH", 0, 5),
            item("Drop", 2, 6),
        ];
        assert_eq!(
            swapped(&lines, &[]),
            [
                "Wear Max cape",
                "Use Max cape",
                "Tele to POH Max cape",
                "Drop Max cape"
            ]
        );
    }

    #[test]
    fn swaps_order_lines_within_their_subject_only() {
        assert_eq!(
            swapped(&crowd(), &[]),
            [
                "Talk-to Man",
                "Pickpocket Man",
                "Talk-to Imp",
                "Attack Imp",
                "Walk here",
                "Examine Man"
            ]
        );
        assert_eq!(
            swapped(&crowd(), &[("Imp", &["Attack"]), ("Man", &["Pickpocket"])]),
            [
                "Pickpocket Man",
                "Talk-to Man",
                "Attack Imp",
                "Talk-to Imp",
                "Walk here",
                "Examine Man"
            ]
        );
    }

    #[test]
    fn a_swap_below_walk_here_and_a_hidden_option() {
        assert_eq!(
            swapped(&crowd(), &[("Man", &["-Talk-to", "!Pickpocket"])]),
            [
                "Talk-to Imp",
                "Attack Imp",
                "Walk here",
                "Talk-to Man",
                "Examine Man"
            ]
        );
    }

    #[test]
    fn examine_walk_here_and_players_dont_take_swaps() {
        let mut lines = crowd();
        lines.push(named("Follow", "Zezima", menu_kind::PLAYER, 9, 1));
        lines.push(named("Trade with", "Zezima", menu_kind::PLAYER, 9, 2));
        assert_eq!(
            swapped(
                &lines,
                &[
                    ("Man", &["Examine"]),
                    ("Zezima", &["Trade with"]),
                    ("*", &["Walk here"])
                ]
            ),
            [
                "Talk-to Man",
                "Pickpocket Man",
                "Talk-to Imp",
                "Attack Imp",
                "Follow Zezima",
                "Trade with Zezima",
                "Walk here",
                "Examine Man"
            ]
        );
    }

    #[test]
    fn a_widget_lines_swap_moves_it_within_its_item() {
        let item = |option, priority| named(option, "Book", menu_kind::WIDGET, 5, priority);
        let lines = vec![item("Wield", 1), item("Read", 3), item("Examine", 9)];
        assert_eq!(
            swapped(&lines, &[("Book", &["Examine", "-Wield"])]),
            ["Examine Book", "Read Book", "Wield Book"]
        );
    }

    #[test]
    fn a_filter_condition_reads_its_field_by_size_and_sign() {
        let mut memory = crate::memory::Fake::default();
        memory.put(0x1146, &[2]);
        memory.put(0x1144, &[0xff, 0xff]);
        memory.put_i32(0x1134, -1);
        let condition = |field, size, test, value| Condition {
            field,
            size,
            test,
            value,
        };
        let npc = condition(0x146, 1, Test::Eq, 2);
        let unowned = condition(0x144, 2, Test::Ge, 0);
        let no_priority = condition(0x134, 4, Test::Eq, -1);
        let byte_minus_one = condition(0x144, 1, Test::Eq, 0xff);
        assert_eq!(npc.holds(&memory, 0x1000), Some(true));
        assert_eq!(unowned.holds(&memory, 0x1000), Some(false));
        assert_eq!(no_priority.holds(&memory, 0x1000), Some(true));
        assert_eq!(byte_minus_one.holds(&memory, 0x1000), Some(true));
        assert!(all_hold(&[npc, no_priority], &memory, 0x1000));
        assert!(!all_hold(&[npc, unowned], &memory, 0x1000));
        assert!(!all_hold(&[npc], &memory, 0x9000));
    }

    const WALK: i32 = 0x7fff_ffff;

    #[test]
    fn an_entry_that_isnt_one_drops_the_list() {
        let mut memory = menu(&[("Cancel", 0, 0, 1), ("Take", 4, 0, 0)]);
        memory.put_u64(ENTRIES + SIZE, 0xbad);
        assert_eq!(super::menu(&memory, &layout()).entries, None);
    }

    #[test]
    fn an_open_menu_leaves_its_rows_to_the_game_thread() {
        let mut memory = menu(&[("Cancel", 0, 0, 1)]);
        memory.put_u64(OBJECT + 0x400, 1);
        let read = super::menu(&memory, &layout());
        assert_eq!(
            (read.open, read.entries, read.opened),
            (Some(true), None, None)
        );
    }

    #[test]
    fn without_the_menu_rules_nothing_is_read() {
        let memory = menu(&[("Cancel", 0, 0, 1)]);
        assert_eq!(super::menu(&memory, &Layout::default()), Menu::default());
    }
}
