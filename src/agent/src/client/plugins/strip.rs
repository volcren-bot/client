use std::{
    ffi::c_void,
    hash::{DefaultHasher, Hash, Hasher},
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex, OnceLock, PoisonError,
    },
    thread::sleep,
    time::{Duration, Instant},
};

use decode::{
    state::{root_interface, ui_scale},
    widgets::{
        button_at, find_children, find_widget, scroll_bar, scroll_bar_at, sub_interfaces, Button,
        Press, ScrollBar, Widget,
    },
};
use ipc::{
    input::SWITCH_CLICK,
    plugins::MAX_PLUGINS,
    state::{part, Layout},
};
use retour::GenericDetour;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{PostMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE},
};

use crate::shared::memory::memory_manager;

use super::{
    super::{
        detour,
        hooks::hooked_window,
        name,
        own::{OwnMemory, LAYOUT},
        total_xp,
        unload::HookCall,
    },
    built_in,
    controls::{Click, Control, Drag},
    external, game_scroll,
    hand::{self, inside, is_press, packed, unpacked, Hand, SCRIPT, USER},
    mount,
    panel::{
        box_children, close_list, scroll_box, scroll_by, scroll_to_top, scrolled, Drawing, Panel,
    },
    raised::Sign,
    script::{op, Built, Code, Script, Shared},
    server_switch, settings_link, typing, Icon, Plugin,
};

const POPOUT: i32 = 728;
const ENTRIES: u16 = 6;
pub const ENTRIES_ID: i32 = POPOUT << 16 | ENTRIES as i32;
const CONTENT: u16 = 9;
const CONTENT_ID: i32 = POPOUT << 16 | CONTENT as i32;
pub const CONTENT_SIZE: [i32; 2] = [264, 490];

const FIRST_GAME: i32 = 1000;
const GAME_ENTRIES: [GameEntry; 3] = [
    GameEntry {
        panel: 729,
        record: 3742,
    },
    GameEntry {
        panel: 650,
        record: 4531,
    },
    GameEntry {
        panel: 894,
        record: 1107,
    },
];
const GAME_SLOTS: i32 = 8;
const GAME_LIST: i32 = 4067;
const RECORD_KEY: i32 = 105;
const RECORD_VALUE: i32 = 74;
const NAME_FIELD: i32 = 1413;
const ICON_FIELD: i32 = 1412;

const REDRAW_SCRIPT: i32 = 5354;
const STRIP_SCRIPT: i32 = 5355;
const ENTRIES_SCRIPT: i32 = 5356;
const HOVER_SCRIPT: i32 = 244;
const STRIP_MOUNTED_CHECK: usize = 116;
const STRIP_SHOWN_CALL: usize = 24;
const SHOWN_SCRIPT: i32 = 5357;
const SHOWN_SETTING: usize = 28;
const SHOWN_ANY_ENTRY: usize = 34;
const ENTRIES_END: usize = 96;
const ENTRIES_TOP_LOCAL: i32 = 2;
const ENTRIES_RECORD_LOCAL: i32 = 3;
const ENTRY_SIZE: i32 = 30;
const ENTRY_STEP: i32 = 36;

const FIRST_GAME_SLOT: i32 = 90;
const FIRST_SLOT: i32 = 100;
const FIRST_SPRITE: i32 = 60_000;
const PANEL_SCRIPT: i32 = 60_000;
const SETTINGS_SCRIPT: i32 = 60_001;
const CODE_SCRIPT: i32 = 60_002;
const ALWAYS_SHOWN_SCRIPT: i32 = 60_003;
const FIRST_GAME_CLICK: i32 = 60_090;
const LAST_GAME_CLICK: i32 = FIRST_GAME_CLICK + GAME_ENTRIES.len() as i32 - 1;
const FIRST_ENTRY_CLICK: i32 = 60_100;
const FIRST_CONTROL_CLICK: i32 = 61_000;
const LAST_CONTROL_CLICK: i32 = FIRST_CONTROL_CLICK + u16::MAX as i32;

pub const NONE: i32 = -1;
const SWITCH_TIMEOUT_MS: u64 = 3000;
const CLICK_STEPS: [(u64, u32, usize); 4] = [
    (260, WM_MOUSEMOVE, 0),
    (90, WM_LBUTTONDOWN, 1),
    (70, WM_LBUTTONUP, 0),
    (30, WM_MOUSEMOVE, 0),
];
const CLICK_LIMIT_MS: u64 = 500;
const PREPARE_INTERVAL_MS: u64 = 250;
const REFRESH_INTERVAL_MS: u64 = 100;
const DRAG_REFRESH_MS: u64 = 30;
const CLICK_SETTLE_MS: u64 = 80;
const HOLD_DELAY_MS: u64 = 400;
const HOLD_REPEAT_MS: u64 = 60;
const REMOVE_TIMEOUT: Duration = Duration::from_secs(1);

mod work {
    pub const NONE: u32 = 0;
    pub const ADD: u32 = 1;
    pub const REMOVE: u32 = 2;
}

type ScriptLookup = unsafe extern "system" fn(i32) -> *const [u64; 2];
type SpriteLookup =
    unsafe extern "system" fn(*mut c_void, i32, i32, u8, u8, i32, *mut u8) -> *const [u64; 2];

static SCRIPTS: OnceLock<GenericDetour<ScriptLookup>> = OnceLock::new();
static SPRITES: OnceLock<GenericDetour<SpriteLookup>> = OnceLock::new();
static STRIP: OnceLock<Strip> = OnceLock::new();
static WORK: AtomicU32 = AtomicU32::new(work::NONE);
static REMOVING: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicI32 = AtomicI32::new(NONE);
static PANEL_OF: AtomicI32 = AtomicI32::new(NONE);
static OPENING: AtomicI32 = AtomicI32::new(NONE);
static OPENING_UNTIL: AtomicU64 = AtomicU64::new(0);
static CLICK_AT: AtomicU32 = AtomicU32::new(0);
static CLICK_NEXT: AtomicU64 = AtomicU64::new(0);
static CLICK_STEP: AtomicUsize = AtomicUsize::new(0);
static SWITCHING_UNTIL: AtomicU64 = AtomicU64::new(0);
static NEXT_PREPARE: AtomicU64 = AtomicU64::new(0);
static NEXT_REFRESH: AtomicU64 = AtomicU64::new(0);
static OWN_SPRITES: Mutex<Vec<OwnSprite>> = Mutex::new(Vec::new());
static PRESSED_AT: AtomicU64 = AtomicU64::new(0);
static NEXT_CODE: Mutex<Option<Code>> = Mutex::new(None);
static DRAG: Mutex<Option<Dragging>> = Mutex::new(None);
static HOLD: Mutex<Option<Holding>> = Mutex::new(None);

struct GameEntry {
    panel: i32,
    record: i32,
}

struct Holding {
    press: Click,
    next: u64,
    hand: &'static Hand,
}

struct Dragging {
    drag: Drag,
    hand: &'static Hand,
    at: [i32; 2],
    size: [i32; 2],
    seen: Option<[i32; 2]>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SpriteKey {
    Icon(u64),
    Shades(i32),
    Raised([i32; 2], Option<Sign>),
    Flame,
    Wordmark,
    Hues,
}

struct OwnSprite {
    key: SpriteKey,
    sprite: Shared<Sprite>,
}

unsafe impl Send for OwnSprite {}

pub fn own_sprite(key: SpriteKey, size: [i32; 2], pixels: impl FnOnce() -> Vec<u32>) -> i32 {
    let mut sprites = OWN_SPRITES.lock().unwrap_or_else(PoisonError::into_inner);
    let index = sprites
        .iter()
        .position(|own| own.key == key)
        .unwrap_or_else(|| {
            sprites.push(OwnSprite {
                key,
                sprite: Shared::new(Sprite::new(size, pixels())),
            });
            sprites.len() - 1
        });
    FIRST_SPRITE + index as i32
}

pub fn icon_sprite(icon: Icon) -> i32 {
    let mut hasher = DefaultHasher::new();
    icon.hash(&mut hasher);
    let key = SpriteKey::Icon(hasher.finish());
    own_sprite(key, icon_size(icon), || {
        let pixels = icon.as_chunks::<4>().0.iter();
        pixels.map(|&pixel| u32::from_le_bytes(pixel)).collect()
    })
}

pub fn icon_size(icon: Icon) -> [i32; 2] {
    [(icon.len() / 4).isqrt() as i32; 2]
}

#[repr(C)]
struct Sprite {
    count: u64,
    owner: u64,
    address: u64,
    size: [i32; 2],
    offset: [i32; 2],
    canvas: [i32; 2],
    pixels: Vec<u32>,
}

impl Sprite {
    fn new(size: [i32; 2], pixels: Vec<u32>) -> Self {
        Self {
            count: pixels.len() as u64,
            owner: 0,
            address: pixels.as_ptr() as u64,
            size,
            offset: [0; 2],
            canvas: size,
            pixels,
        }
    }
}

struct Strip {
    redraw: Script,
    entries: Script,
    click: Shared<Built>,
    open: Shared<Built>,
    closed: Shared<Built>,
    always_shown: Shared<Built>,
    drawn: Mutex<Drawn>,
}

unsafe impl Send for Strip {}
unsafe impl Sync for Strip {}

#[derive(Default)]
struct Drawn {
    scripts: Vec<Shared<Built>>,
    panel: Option<Drawing>,
}

impl Drawn {
    fn keep(&mut self, script: Shared<Built>) -> *const [u64; 2] {
        let pair = script.pair();
        self.scripts.push(script);
        pair
    }
}

pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn plugins() -> Vec<Arc<dyn Plugin>> {
    let mut plugins = built_in();
    plugins.extend(
        external::all()
            .into_iter()
            .map(|plugin| plugin as Arc<dyn Plugin>),
    );
    plugins
}

fn open_plugin() -> Option<Arc<dyn Plugin>> {
    plugin(OPEN.load(Ordering::Relaxed))
}

fn plugin(index: i32) -> Option<Arc<dyn Plugin>> {
    plugins().into_iter().nth(usize::try_from(index).ok()?)
}

fn game_entry(index: i32) -> Option<&'static GameEntry> {
    GAME_ENTRIES.get(usize::try_from(index.checked_sub(FIRST_GAME)?).ok()?)
}

fn known(index: i32) -> bool {
    game_entry(index).is_some() || plugin(index).is_some()
}

fn slot_entry(slot: i32) -> i32 {
    if slot >= FIRST_SLOT {
        slot - FIRST_SLOT
    } else {
        slot - FIRST_GAME_SLOT + FIRST_GAME
    }
}

fn external_index(index: i32) -> Option<usize> {
    if game_entry(index).is_some() {
        return None;
    }
    usize::try_from(index).ok()?.checked_sub(built_in().len())
}

fn follow_open(before: &[Arc<external::External>]) {
    let Some(open) = external_index(OPEN.load(Ordering::Relaxed)) else {
        return;
    };
    let now = before.get(open).and_then(|open| {
        external::all()
            .iter()
            .position(|plugin| plugin.id() == open.id())
    });
    let index = now.map_or(NONE, |now| (built_in().len() + now) as i32);
    OPEN.store(index, Ordering::Relaxed);
}

fn add_to_top(code: &mut Code, size: i32) {
    code.op(op::LOAD_LOCAL, ENTRIES_TOP_LOCAL)
        .int(size)
        .run(op::ADD)
        .op(op::STORE_LOCAL, ENTRIES_TOP_LOCAL);
}

fn move_to_top(code: &mut Code) {
    code.int(0)
        .op(op::LOAD_LOCAL, ENTRIES_TOP_LOCAL)
        .ints(&[1, 0])
        .run(op::SET_POSITION);
}

fn button(code: &mut Code, open: bool, click: i32) {
    code.action(if open { "Close" } else { "Open" })
        .size([ENTRY_SIZE; 2], [0, 0]);
    move_to_top(code);
    for (transparency, event) in [(128, op::ON_MOUSE_OVER), (0, op::ON_MOUSE_LEAVE)] {
        code.ints(&[
            HOVER_SCRIPT,
            0x8000_0003_u32 as i32,
            0x8000_0005_u32 as i32,
            transparency,
            -1,
        ])
        .string("iiii")
        .run(event);
    }
    code.on_click(click);
}

fn plugin_button(code: &mut Code, index: i32, plugin: &dyn Plugin, open: i32) {
    code.create(ENTRIES_ID, op::GRAPHIC, FIRST_SLOT + index)
        .name(plugin.name())
        .int(icon_sprite(plugin.icon()))
        .run(op::SET_GRAPHIC);
    button(code, index == open, FIRST_ENTRY_CLICK + index);
    add_to_top(code, ENTRY_STEP);
}

fn own_game_button(slot: i32, open: i32) -> Code {
    let mut code = Code::default();
    code.int(1)
        .run(op::SET_HIDDEN)
        .create(ENTRIES_ID, op::GRAPHIC, FIRST_GAME_SLOT + slot)
        .string("<col=ff9040>")
        .op(op::LOAD_LOCAL, ENTRIES_RECORD_LOCAL)
        .int(NAME_FIELD)
        .run(op::RECORD_FIELD)
        .string("</col>")
        .op(op::JOIN, 3)
        .run(op::SET_NAME)
        .op(op::LOAD_LOCAL, ENTRIES_RECORD_LOCAL)
        .int(ICON_FIELD)
        .run(op::RECORD_FIELD)
        .run(op::SET_GRAPHIC);
    button(
        &mut code,
        FIRST_GAME + slot == open,
        FIRST_GAME_CLICK + slot,
    );
    code
}

fn game_button(code: &mut Code, slot: i32, open: i32, server_open: i32) {
    let mut placed = Code::default();
    if mount::popout_hidden() {
        placed.int(1).run(op::SET_HIDDEN);
        code.ints(&[ENTRIES_ID, slot])
            .run(op::FIND)
            .when_equal(1, placed);
        return;
    }
    move_to_top(&mut placed);
    let own = game_entry(FIRST_GAME + slot).filter(|_| mount::ready() && slot + 1 != server_open);
    if let Some(entry) = own {
        placed
            .ints(&[RECORD_KEY, RECORD_VALUE, GAME_LIST, slot + 1])
            .run(op::ENUM_VALUE)
            .op(op::STORE_LOCAL, ENTRIES_RECORD_LOCAL)
            .op(op::LOAD_LOCAL, ENTRIES_RECORD_LOCAL)
            .when_equal(entry.record, own_game_button(slot, open));
    }
    add_to_top(&mut placed, ENTRY_STEP);
    code.ints(&[ENTRIES_ID, slot])
        .run(op::FIND)
        .when_equal(1, placed);
}

fn entries(open: i32, removing: bool) -> Code {
    let mut code = Code::default();
    let plugins = if removing { Vec::new() } else { plugins() };
    let unused = plugins.len() as i32..(built_in().len() + MAX_PLUGINS) as i32;
    let replaced = 0..GAME_ENTRIES.len() as i32;
    for slot in unused
        .map(|index| FIRST_SLOT + index)
        .chain(replaced.map(|slot| FIRST_GAME_SLOT + slot))
    {
        code.create(ENTRIES_ID, op::GRAPHIC, slot).run(op::DELETE);
    }
    if !removing {
        let server_open = mount::server_open().unwrap_or(0);
        code.int(0).op(op::STORE_LOCAL, ENTRIES_TOP_LOCAL);
        let mut buttons = (0..).zip(&plugins);
        for (index, plugin) in buttons.by_ref().take(built_in().len()) {
            plugin_button(&mut code, index, plugin.as_ref(), open);
        }
        for slot in 0..GAME_SLOTS {
            game_button(&mut code, slot, open, server_open);
        }
        for (index, plugin) in buttons {
            plugin_button(&mut code, index, plugin.as_ref(), open);
        }
    }
    code.op(op::CALL, PANEL_SCRIPT);
    code
}

fn content() -> Option<Widget> {
    let layout = layout()?;
    let root = root_interface(&OwnMemory, layout)?;
    find_widget(&OwnMemory, &layout.interfaces, root, POPOUT as u16, CONTENT)
}

fn scaled_content() -> Option<Widget> {
    Some(content()?.scaled(ui_scale(&OwnMemory, layout()?)?))
}

fn unscaled(at: [i32; 2]) -> Option<[i32; 2]> {
    let scale = ui_scale(&OwnMemory, layout()?)?;
    Some(at.map(|at| ((at as f32 + 0.5) / scale).floor() as i32))
}

fn in_content(at: [i32; 2]) -> Option<[i32; 2]> {
    let content = content().filter(|content| !content.hidden)?;
    let [x, y] = unscaled(at)?;
    Some([x - content.x, y - content.y])
}

fn game_button_at(at: [i32; 2]) -> Option<Button> {
    let layout = layout()?;
    let root = root_interface(&OwnMemory, layout)?;
    let panel = game_entry(OPEN.load(Ordering::Relaxed))?.panel;
    button_at(&OwnMemory, &layout.interfaces, root, panel, unscaled(at)?)
}

fn game_scroll_bar_at(at: [i32; 2]) -> Option<(ScrollBar, bool)> {
    let layout = layout()?;
    let root = root_interface(&OwnMemory, layout)?;
    let panel = game_entry(OPEN.load(Ordering::Relaxed)).filter(|_| mount::mounted())?;
    scroll_bar_at(
        &OwnMemory,
        &layout.interfaces,
        root,
        panel.panel,
        game_scroll::WHEEL_SCRIPT,
        unscaled(at)?,
    )
}

fn held_scroll_bar() -> Option<ScrollBar> {
    let layout = layout()?;
    let root = root_interface(&OwnMemory, layout)?;
    scroll_bar(&OwnMemory, &layout.interfaces, root, game_scroll::parts()?)
}

fn run_code(code: Code, run: &impl Fn(i32)) {
    if let Ok(mut next) = NEXT_CODE.lock() {
        *next = Some(code);
    }
    run(CODE_SCRIPT);
}

fn press_button([component, child]: [i32; 2], run: &impl Fn(i32)) {
    let mut code = Code::default();
    code.ints(&[component, child, 1]).run(op::PRESS);
    run_code(code, run);
}

fn panel() -> Drawing {
    let size = content()
        .filter(|content| content.width >= CONTENT_SIZE[0] / 2)
        .map_or(CONTENT_SIZE, |content| [content.width, content.height]);
    let open = OPEN.load(Ordering::Relaxed);
    if PANEL_OF.swap(open, Ordering::Relaxed) != open {
        scroll_to_top();
        typing::stop();
    }
    let plugin = open_plugin().filter(|_| !REMOVING.load(Ordering::Relaxed));
    let mouse = in_content(USER.at());
    scrolled(size[1], |scroll| {
        let mut panel = Panel::new(CONTENT_ID, FIRST_CONTROL_CLICK, size, scroll);
        panel.point(mouse, hand::apart());
        if let Some(plugin) = &plugin {
            plugin.title(&mut panel);
            plugin.draw(&mut panel);
        }
        panel.finish()
    })
}

unsafe fn load(id: i32, expected: u64) -> Result<Option<Script>, String> {
    let Some(found) = SCRIPTS.get().map(|detour| detour.call(id)) else {
        return Ok(None);
    };
    let Some(&[control, address]) = found.as_ref().filter(|pair| pair[0] != 0 && pair[1] != 0)
    else {
        return Ok(None);
    };
    let script = Script::read(address);
    let seen = script.as_ref().map_or(0, Script::fingerprint);
    if seen != expected {
        return Err(format!(
            "script {id} isn't the one this was built for ({seen:x})"
        ));
    }
    (*((control + 8) as *const AtomicI32)).fetch_add(1, Ordering::SeqCst);
    Ok(script)
}

unsafe fn prepare() -> Result<Option<Strip>, String> {
    let (Some(redraw), Some(mut strip), Some(entries), Some(mut always_shown)) = (
        load(REDRAW_SCRIPT, 0xc52_efd8_b4d1_a482)?,
        load(STRIP_SCRIPT, 0xf0f4_4dde_769c_c9f6)?,
        load(ENTRIES_SCRIPT, 0x158e_2ca2_c4f4_27aa)?,
        load(SHOWN_SCRIPT, 0xcc70_5a28_f067_041e)?,
    ) else {
        return Ok(None);
    };
    if !entries.ends_at(ENTRIES_END) {
        return Err("the entries script doesn't end in a return".into());
    }
    always_shown.set(SHOWN_SETTING, op::INT, 0);
    always_shown.set(SHOWN_ANY_ENTRY, op::INT, 1);
    always_shown.set(SHOWN_ANY_ENTRY + 1, op::JUMP, 0);
    strip.set(STRIP_SHOWN_CALL, op::CALL, ALWAYS_SHOWN_SCRIPT);
    let closed = strip.share();
    let mut open = strip;
    open.set(STRIP_MOUNTED_CHECK, op::INT, 1);
    open.set(STRIP_MOUNTED_CHECK + 1, op::JUMP, 0);
    Ok(Some(Strip {
        click: redraw.share(),
        open: open.share(),
        closed,
        always_shown: always_shown.share(),
        redraw,
        entries,
        drawn: Mutex::default(),
    }))
}

pub fn layout() -> Option<&'static Layout> {
    LAYOUT.get().filter(|layout| layout.has(part::INTERFACES))
}

fn game_entry_open() -> Option<bool> {
    mount::server_owns(CONTENT_ID)
}

fn shown() -> bool {
    layout()
        .and_then(|layout| sub_interfaces(&OwnMemory, &layout.interfaces))
        .is_some_and(|subs| subs.iter().any(|sub| sub.group == POPOUT))
}

fn settle() {
    let Some(taken) = game_entry_open() else {
        return;
    };
    let hidden = mount::popout_hidden() && game_entry(OPEN.load(Ordering::Relaxed)).is_some();
    if taken || hidden {
        OPEN.store(NONE, Ordering::Relaxed);
        mount::soon();
    }
    if taken {
        return;
    }
    let opening = OPENING.swap(NONE, Ordering::Relaxed);
    if opening != NONE && now_ms() < OPENING_UNTIL.load(Ordering::Relaxed) {
        OPEN.store(opening, Ordering::Relaxed);
    }
}

fn draw(strip: &Strip, id: i32) -> Option<*const [u64; 2]> {
    let removing = REMOVING.load(Ordering::Relaxed);
    match id {
        STRIP_SCRIPT => {
            if !removing {
                settle();
            }
            if removing {
                None
            } else if OPEN.load(Ordering::Relaxed) == NONE {
                Some(strip.closed.pair())
            } else {
                Some(strip.open.pair())
            }
        }
        ENTRIES_SCRIPT => {
            let code = entries(OPEN.load(Ordering::Relaxed), removing);
            let script = strip.entries.with(&code);
            Some(strip.drawn.lock().ok()?.keep(script))
        }
        ALWAYS_SHOWN_SCRIPT => Some(strip.always_shown.pair()),
        SETTINGS_SCRIPT => {
            let code = settings_link::work(ground_items_shown());
            Some(strip.drawn.lock().ok()?.keep(strip.redraw.only(&code)))
        }
        CODE_SCRIPT => {
            let code = NEXT_CODE.lock().ok()?.take().unwrap_or_default();
            Some(strip.drawn.lock().ok()?.keep(strip.redraw.only(&code)))
        }
        FIRST_GAME_CLICK..=LAST_GAME_CLICK | FIRST_ENTRY_CLICK..FIRST_CONTROL_CLICK => {
            Some(strip.click.pair())
        }
        _ => {
            let drawing = panel();
            let script = strip.redraw.only(&drawing.code);
            let mut drawn = strip.drawn.lock().ok()?;
            drawn.panel = Some(drawing);
            Some(drawn.keep(script))
        }
    }
}

fn ours(id: i32) -> bool {
    matches!(
        id,
        STRIP_SCRIPT
            | ENTRIES_SCRIPT
            | PANEL_SCRIPT
            | SETTINGS_SCRIPT
            | CODE_SCRIPT
            | ALWAYS_SHOWN_SCRIPT
            | FIRST_GAME_CLICK..=LAST_GAME_CLICK
            | FIRST_ENTRY_CLICK..=LAST_CONTROL_CLICK
    )
}

unsafe extern "system" fn script_lookup(id: i32) -> *const [u64; 2] {
    let _call = HookCall::enter();
    if ours(id) {
        let drawn = STRIP.get().and_then(|strip| {
            catch_unwind(AssertUnwindSafe(|| draw(strip, id)))
                .ok()
                .flatten()
        });
        if let Some(script) = drawn {
            return script;
        }
    }
    SCRIPTS.get().unwrap().call(id)
}

unsafe extern "system" fn sprite_lookup(
    cache: *mut c_void,
    id: i32,
    border: i32,
    flip_x: u8,
    flip_y: u8,
    shadow: i32,
    loaded: *mut u8,
) -> *const [u64; 2] {
    let _call = HookCall::enter();
    if id >= FIRST_SPRITE {
        let own = OWN_SPRITES.lock().ok().and_then(|sprites| {
            let own = sprites.get((id - FIRST_SPRITE) as usize)?;
            Some(own.sprite.pair())
        });
        if let Some(own) = own {
            *loaded = 1;
            return own;
        }
    }
    let detour = SPRITES.get().unwrap();
    detour.call(cache, id, border, flip_x, flip_y, shadow, loaded)
}

fn popout_children(parent: u16) -> Option<Vec<Widget>> {
    let layout = layout()?;
    let root = root_interface(&OwnMemory, layout)?;
    let scale = ui_scale(&OwnMemory, layout)?;
    let children = find_children(&OwnMemory, &layout.interfaces, root, POPOUT as u16, parent)?;
    Some(
        children
            .into_iter()
            .map(|widget| widget.scaled(scale))
            .collect(),
    )
}

fn open_game_entry() -> Option<Widget> {
    popout_children(ENTRIES)?.into_iter().find(|entry| {
        entry.index < FIRST_GAME_SLOT && !entry.hidden && entry.action.as_deref() == Some("Close")
    })
}

pub fn switching() -> bool {
    CLICK_STEP.load(Ordering::Acquire) > 1 && now_ms() < SWITCHING_UNTIL.load(Ordering::Relaxed)
}

fn start_click(widget: &Widget) {
    let middle = [widget.x + widget.width / 2, widget.y + widget.height / 2];
    CLICK_AT.store(packed(middle), Ordering::Relaxed);
    CLICK_NEXT.store(now_ms() + CLICK_STEPS[0].0, Ordering::Relaxed);
    CLICK_STEP.store(1, Ordering::Release);
}

fn continue_click() {
    let step = CLICK_STEP.load(Ordering::Acquire);
    let released = step == 1 && !hand::client_presser().holds();
    if step == 0 || !released && now_ms() < CLICK_NEXT.load(Ordering::Relaxed) {
        return;
    }
    if step == 1 {
        SWITCHING_UNTIL.store(now_ms() + CLICK_LIMIT_MS, Ordering::Relaxed);
    }
    let (_, message, held) = CLICK_STEPS[step - 1];
    let window = HWND(hooked_window() as *mut c_void);
    let at = if step == CLICK_STEPS.len() {
        packed(memory_manager().get_mouse_position().into())
    } else {
        CLICK_AT.load(Ordering::Relaxed)
    };
    let wparam = WPARAM(held | SWITCH_CLICK as usize);
    let _ = unsafe { PostMessageW(Some(window), message, wparam, LPARAM(at as isize)) };
    match CLICK_STEPS.get(step) {
        Some(&(wait, ..)) => {
            CLICK_NEXT.store(now_ms() + wait, Ordering::Relaxed);
            CLICK_STEP.store(step + 1, Ordering::Release);
        }
        None => CLICK_STEP.store(0, Ordering::Release),
    }
}

fn panel_child(child: i32) -> Option<Widget> {
    popout_children(CONTENT)?
        .into_iter()
        .find(|widget| widget.index == child)
}

fn control_clicked(index: usize, hand: &'static Hand) {
    close_list();
    continue_typing();
    let control = STRIP.get().and_then(|strip| {
        strip
            .drawn
            .lock()
            .ok()?
            .panel
            .as_ref()?
            .controls
            .get(index)
            .cloned()
    });
    match control {
        Some(Control::Click(press)) => press(),
        Some(Control::Hold(press)) => {
            press();
            if let Ok(mut hold) = HOLD.lock() {
                *hold = Some(Holding {
                    press,
                    next: now_ms() + HOLD_DELAY_MS,
                    hand,
                });
            }
        }
        Some(Control::Edit(edit)) => typing::start(&edit),
        Some(Control::Drag(drag)) => {
            if let (Some(area), Ok(mut dragging)) = (panel_child(drag.child), DRAG.lock()) {
                *dragging = Some(Dragging {
                    drag,
                    hand,
                    at: [area.x, area.y],
                    size: [area.width, area.height],
                    seen: None,
                });
            }
        }
        None => {}
    }
    NEXT_REFRESH.store(0, Ordering::Relaxed);
}

fn continue_drag() {
    let Ok(mut dragging) = DRAG.lock() else {
        return;
    };
    let Some(drag) = dragging.as_mut() else {
        return;
    };
    let mouse = drag.hand.at();
    let changed = drag.seen.replace(mouse) != Some(mouse);
    let shares = drag.drag.shares(mouse, drag.at, drag.size);
    let moved = Arc::clone(&drag.drag.moved);
    if !drag.hand.holds() {
        *dragging = None;
    }
    drop(dragging);
    if changed {
        moved(shares);
        NEXT_REFRESH.fetch_min(now_ms() + DRAG_REFRESH_MS, Ordering::Relaxed);
    }
}

fn continue_hold() {
    let Ok(mut hold) = HOLD.lock() else {
        return;
    };
    if hold.as_ref().is_some_and(|holding| !holding.hand.holds()) {
        *hold = None;
    }
    let now = now_ms();
    let Some(holding) = hold.as_mut().filter(|holding| now >= holding.next) else {
        return;
    };
    holding.next = now + HOLD_REPEAT_MS;
    let press = Arc::clone(&holding.press);
    drop(hold);
    press();
    NEXT_REFRESH.store(0, Ordering::Relaxed);
}

fn continue_typing() {
    if !typing::active() {
        return;
    }
    if open_plugin().is_none() || REMOVING.load(Ordering::Relaxed) || !shown() {
        typing::stop();
        return;
    }
    let on_edit = || {
        typing::child()
            .and_then(panel_child)
            .is_some_and(|area| USER.over(&area))
    };
    if typing::run(on_edit) {
        NEXT_REFRESH.store(0, Ordering::Relaxed);
    }
}

fn continue_game_scroll(redraw: &impl Fn(i32)) {
    if !hand::apart() || !mount::mounted() {
        game_scroll::release();
        return;
    }
    let notches = USER.take_notches();
    if notches != 0 {
        if let Some((bar, _)) = game_scroll_bar_at(USER.at()) {
            run_code(game_scroll::wheel(&bar, notches), redraw);
        }
    }
    let dragged = held_scroll_bar().and_then(|bar| {
        let [_, y] = unscaled(USER.at())?;
        game_scroll::drag(&bar, y, now_ms())
    });
    if let Some(code) = dragged {
        run_code(code, redraw);
    }
    if !USER.holds() {
        game_scroll::release();
    }
}

fn continue_wheel(hand: &Hand) {
    let notches = hand.take_notches();
    if notches == 0 || open_plugin().is_none() {
        return;
    }
    let boxed = box_children()
        .into_iter()
        .find(|&(_, child)| panel_child(child).is_some_and(|area| hand.over(&area)));
    let moved = boxed.is_some_and(|(index, _)| scroll_box(index, notches))
        || scaled_content().is_some_and(|content| hand.over(&content)) && scroll_by(notches);
    if moved {
        close_list();
        NEXT_REFRESH.store(0, Ordering::Relaxed);
    }
}

pub fn on_script_mouse(message: u32, wparam: usize, at: u32) {
    if is_press(message) {
        PRESSED_AT.store(now_ms(), Ordering::Relaxed);
    }
    hand::on_script(message, wparam, at);
}

pub fn on_user_mouse(message: u32, wparam: usize, at: u32, blocked: bool) {
    if is_press(message) {
        if !blocked {
            PRESSED_AT.store(now_ms(), Ordering::Relaxed);
        }
        typing::on_mouse_down();
    }
    hand::on_user(message, wparam, at, blocked, now_ms());
}

pub fn keeps_user_drag(message: u32, wparam: usize, at: u32) -> bool {
    let kept = hand::grabs(message, wparam, || {
        !switching() && !REMOVING.load(Ordering::Relaxed) && draggable_at(unpacked(at))
    });
    if kept {
        on_user_mouse(message, wparam, at, true);
    }
    kept
}

fn draggable_at(at: [i32; 2]) -> bool {
    if !shown() {
        return false;
    }
    if open_plugin().is_none() {
        return game_scroll_bar_at(at).is_some_and(|(_, on_bar)| on_bar);
    }
    control_at(at).is_some_and(|index| {
        STRIP
            .get()
            .and_then(|strip| strip.drawn.lock().ok())
            .is_some_and(|drawn| {
                let control = drawn
                    .panel
                    .as_ref()
                    .and_then(|panel| panel.controls.get(index));
                matches!(control, Some(Control::Drag(_) | Control::Hold(_)))
            })
    })
}

fn control_at(at: [i32; 2]) -> Option<usize> {
    let at = in_content(at)?;
    let drawn = STRIP.get()?.drawn.lock().ok()?;
    let areas = &drawn.panel.as_ref()?.areas;
    areas.iter().rposition(|area| area.contains(at))
}

fn continue_user_press(redraw: &impl Fn(i32)) {
    let Some(at) = hand::take_press(now_ms()) else {
        return;
    };
    if REMOVING.load(Ordering::Relaxed) || !shown() {
        return;
    }
    let entry = popout_children(ENTRIES)
        .into_iter()
        .flatten()
        .find(|entry| entry.index >= FIRST_GAME_SLOT && !entry.hidden && inside(entry, at));
    if let Some(entry) = entry {
        let index = slot_entry(entry.index);
        if known(index) && game_entry_open() == Some(false) {
            entry_clicked(index);
            redraw(REDRAW_SCRIPT);
        }
    } else if open_plugin().is_some() {
        if let Some(index) = control_at(at) {
            control_clicked(index, &USER);
        }
    } else if let Some((bar, true)) = game_scroll_bar_at(at) {
        if let Some([_, y]) = unscaled(at) {
            game_scroll::press(&bar, y);
        }
    } else if mount::mounted() {
        match game_button_at(at) {
            Some(Button {
                press: Press::Script(id),
                ..
            }) => redraw(id),
            Some(button) => press_button([button.id, button.index], redraw),
            None => {}
        }
    }
}

fn entry_clicked(index: i32) {
    server_switch::stop();
    close_list();
    mount::soon();
    if game_entry_open() != Some(true) {
        let open = OPEN.load(Ordering::Relaxed) != index;
        OPEN.store(if open { index } else { NONE }, Ordering::Relaxed);
        return;
    }
    if now_ms() < OPENING_UNTIL.load(Ordering::Relaxed)
        && OPENING.swap(index, Ordering::Relaxed) != NONE
    {
        return;
    }
    match open_game_entry() {
        Some(entry) => {
            OPENING_UNTIL.store(now_ms() + SWITCH_TIMEOUT_MS, Ordering::Relaxed);
            OPENING.store(index, Ordering::Relaxed);
            start_click(&entry);
        }
        None => agent_log!("Plugin stays closed: the open popout entry wasn't found."),
    }
}

pub fn on_script(id: i32) {
    if STRIP.get().is_none() {
        return;
    }
    settings_link::on_script(id);
    match id {
        FIRST_ENTRY_CLICK..FIRST_CONTROL_CLICK => {
            let index = id - FIRST_ENTRY_CLICK;
            if plugin(index).is_some() {
                entry_clicked(index);
            }
        }
        FIRST_GAME_CLICK..=LAST_GAME_CLICK => entry_clicked(id - FIRST_GAME_CLICK + FIRST_GAME),
        FIRST_CONTROL_CLICK..=LAST_CONTROL_CLICK if open_plugin().is_some() => {
            control_clicked((id - FIRST_CONTROL_CLICK) as usize, hand::client_presser());
        }
        _ => {}
    }
}

fn panel_changed(strip: &Strip) -> bool {
    let now = now_ms();
    let settled = PRESSED_AT.load(Ordering::Relaxed) + CLICK_SETTLE_MS;
    if open_plugin().is_none() || now < NEXT_REFRESH.load(Ordering::Relaxed).max(settled) {
        return false;
    }
    NEXT_REFRESH.store(now + REFRESH_INTERVAL_MS, Ordering::Relaxed);
    let code = panel().code;
    let changed = strip
        .drawn
        .lock()
        .is_ok_and(|drawn| drawn.panel.as_ref().map(|panel| &panel.code) != Some(&code));
    changed && shown()
}

fn follow_external(redraw: &impl Fn(i32)) {
    if REMOVING.load(Ordering::Relaxed) {
        return;
    }
    let before = external::all();
    let refreshed = external::refresh();
    if refreshed.listing {
        follow_open(&before);
        OPENING.store(NONE, Ordering::Relaxed);
        if shown() {
            redraw(REDRAW_SCRIPT);
        }
    }
    if refreshed.drawing {
        NEXT_REFRESH.store(0, Ordering::Relaxed);
    }
    external::show(external_index(OPEN.load(Ordering::Relaxed)));
}

fn ground_items_shown() -> bool {
    let [group, child] = [
        server_switch::GROUND_ITEMS_SWITCH >> 16,
        server_switch::GROUND_ITEMS_SWITCH & 0xffff,
    ];
    layout()
        .and_then(|layout| {
            let root = root_interface(&OwnMemory, layout)?;
            find_widget(
                &OwnMemory,
                &layout.interfaces,
                root,
                group as u16,
                child as u16,
            )
        })
        .is_some_and(|switch| !switch.hidden)
}

fn continue_switch(redraw: &impl Fn(i32)) {
    match server_switch::next() {
        Some(server_switch::Next::Press(target)) => press_button(target, redraw),
        Some(server_switch::Next::Return(slot)) => {
            OPEN.store(FIRST_GAME + slot, Ordering::Relaxed);
            mount::soon();
            redraw(REDRAW_SCRIPT);
        }
        None => {}
    }
}

fn continue_mount(redraw: &impl Fn(i32)) {
    if STRIP.get().is_some() && settings_link::has_work() {
        redraw(SETTINGS_SCRIPT);
    }
    if STRIP.get().is_some() && mount::changed() && shown() && mount::take_changed() {
        redraw(REDRAW_SCRIPT);
    }
}

pub fn between_packets() {
    let open = OPEN.load(Ordering::Relaxed);
    let wanted = game_entry(open)
        .filter(|_| shown())
        .map_or(NONE, |entry| entry.panel);
    unsafe { mount::follow(CONTENT_ID, wanted) };
}

unsafe fn add(redraw: &impl Fn(i32)) {
    let now = now_ms();
    if now < NEXT_PREPARE.load(Ordering::Relaxed) {
        return;
    }
    NEXT_PREPARE.store(now + PREPARE_INTERVAL_MS, Ordering::Relaxed);
    if !shown() {
        return;
    }
    match prepare() {
        Ok(Some(strip)) => {
            let _ = STRIP.set(strip);
            WORK.store(work::NONE, Ordering::Release);
            redraw(REDRAW_SCRIPT);
            agent_log!("Plugins added to the popout.");
        }
        Ok(None) => {}
        Err(error) => {
            WORK.store(work::NONE, Ordering::Release);
            agent_log!("Plugins not added to the popout: {error}.");
        }
    }
}

pub unsafe fn after_scripts(redraw: impl Fn(i32)) {
    continue_click();
    continue_user_press(&redraw);
    continue_drag();
    continue_hold();
    continue_typing();
    continue_game_scroll(&redraw);
    continue_wheel(&USER);
    continue_wheel(&SCRIPT);
    continue_mount(&redraw);
    let switching = server_switch::running() && !REMOVING.load(Ordering::Relaxed);
    if STRIP.get().is_some() && switching && shown() {
        continue_switch(&redraw);
    }
    match WORK.load(Ordering::Acquire) {
        work::ADD => add(&redraw),
        work::REMOVE => {
            REMOVING.store(true, Ordering::Relaxed);
            name::reset();
            total_xp::fake(false);
            if shown() {
                redraw(REDRAW_SCRIPT);
            }
            WORK.store(work::NONE, Ordering::Release);
        }
        _ => {}
    }
    let Some(strip) = STRIP.get() else {
        return;
    };
    follow_external(&redraw);
    if panel_changed(strip) {
        redraw(PANEL_SCRIPT);
    }
    if let Ok(mut drawn) = strip.drawn.lock() {
        drawn.scripts.retain(|script| !script.unused());
    }
}

pub unsafe fn hook(scripts: u64, sprites: u64, panels: Option<[u64; 3]>) {
    if SCRIPTS.get().is_some() {
        return;
    }
    let (Some(scripts), Some(sprites)) = (
        detour::create::<ScriptLookup>(scripts, script_lookup, "script lookup"),
        detour::create::<SpriteLookup>(sprites, sprite_lookup, "sprite lookup"),
    ) else {
        return;
    };
    detour::enable(
        SPRITES.get_or_init(|| sprites),
        "sprite lookup hook",
        "Sprite lookup hooked",
    );
    detour::enable(
        SCRIPTS.get_or_init(|| scripts),
        "script lookup hook",
        "Script lookup hooked",
    );
    if let Some(panels) = panels {
        mount::hook(panels);
    }
    WORK.store(work::ADD, Ordering::Release);
}

fn wait_while(busy: impl Fn() -> bool) {
    let start = Instant::now();
    while busy() && start.elapsed() < REMOVE_TIMEOUT {
        sleep(Duration::from_millis(10));
    }
}

pub unsafe fn unhook() {
    if STRIP.get().is_some() {
        OPENING.store(NONE, Ordering::Relaxed);
        OPEN.store(NONE, Ordering::Relaxed);
        mount::soon();
        wait_while(mount::mounted);
        WORK.store(work::REMOVE, Ordering::Release);
        wait_while(|| WORK.load(Ordering::Acquire) != work::NONE);
        if WORK.swap(work::NONE, Ordering::AcqRel) == work::NONE {
            agent_log!("Plugins removed from the popout.");
        } else {
            agent_log!("Plugins left in the popout: no script ran to remove them.");
        }
    }
    mount::unhook();
    detour::disable(
        SCRIPTS.get(),
        "script lookup hook",
        Some("Script lookup unhooked"),
    );
    detour::disable(
        SPRITES.get(),
        "sprite lookup hook",
        Some("Sprite lookup unhooked"),
    );
}
