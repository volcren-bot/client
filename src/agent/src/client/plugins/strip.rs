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
    widgets::{find_children, find_widget, sub_interfaces, Widget},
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
    external,
    hand::{self, inside, is_press, packed, Hand, SCRIPT, USER},
    panel::{
        box_children, close_list, scroll_box, scroll_by, scroll_to_top, scrolled, Drawing, Panel,
    },
    raised::Sign,
    script::{op, Built, Code, Script, Shared},
    typing, Icon, Plugin,
};

const POPOUT: i32 = 728;
const ENTRIES: u16 = 6;
const ENTRIES_ID: i32 = POPOUT << 16 | ENTRIES as i32;
const CONTENT: u16 = 9;
const CONTENT_ID: i32 = POPOUT << 16 | CONTENT as i32;
pub const CONTENT_SIZE: [i32; 2] = [264, 490];

const REDRAW_SCRIPT: i32 = 5354;
const STRIP_SCRIPT: i32 = 5355;
const ENTRIES_SCRIPT: i32 = 5356;
const HOVER_SCRIPT: i32 = 244;
const STRIP_MOUNTED_CHECK: usize = 116;
const ENTRIES_END: usize = 96;
const ENTRIES_TOP_LOCAL: i32 = 2;
const ENTRY_SIZE: i32 = 30;
const ENTRY_STEP: i32 = 36;

const FIRST_SLOT: i32 = 100;
const FIRST_SPRITE: i32 = 60_000;
const PANEL_SCRIPT: i32 = 60_000;
const FIRST_ENTRY_CLICK: i32 = 60_100;
const FIRST_CONTROL_CLICK: i32 = 61_000;
const LAST_CONTROL_CLICK: i32 = FIRST_CONTROL_CLICK + u16::MAX as i32;

const NONE: i32 = -1;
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
static DRAG: Mutex<Option<Dragging>> = Mutex::new(None);
static HOLD: Mutex<Option<Holding>> = Mutex::new(None);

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

fn now_ms() -> u64 {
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

fn external_index(index: i32) -> Option<usize> {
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

fn entries(open: i32, removing: bool) -> Code {
    let mut code = Code::default();
    let plugins = if removing { Vec::new() } else { plugins() };
    for index in plugins.len()..built_in().len() + MAX_PLUGINS {
        code.create(ENTRIES_ID, op::GRAPHIC, FIRST_SLOT + index as i32)
            .run(op::DELETE);
    }
    for (index, plugin) in (0..).zip(&plugins) {
        code.create(ENTRIES_ID, op::GRAPHIC, FIRST_SLOT + index);
        code.name(plugin.name())
            .action(if index == open { "Close" } else { "Open" })
            .size([ENTRY_SIZE; 2], [0, 0])
            .int(0)
            .op(op::LOAD_LOCAL, ENTRIES_TOP_LOCAL)
            .ints(&[1, 0])
            .run(op::SET_POSITION)
            .int(icon_sprite(plugin.icon()))
            .run(op::SET_GRAPHIC);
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
        code.on_click(FIRST_ENTRY_CLICK + index)
            .op(op::LOAD_LOCAL, ENTRIES_TOP_LOCAL)
            .int(ENTRY_STEP)
            .run(op::ADD)
            .op(op::STORE_LOCAL, ENTRIES_TOP_LOCAL);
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

fn in_content(at: [i32; 2]) -> Option<[i32; 2]> {
    let content = content().filter(|content| !content.hidden)?;
    let scale = ui_scale(&OwnMemory, layout()?)?;
    let place = |at: i32, start: i32| ((at as f32 + 0.5) / scale).floor() as i32 - start;
    Some([place(at[0], content.x), place(at[1], content.y)])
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
    let (Some(redraw), Some(strip), Some(entries)) = (
        load(REDRAW_SCRIPT, 0xc52_efd8_b4d1_a482)?,
        load(STRIP_SCRIPT, 0xf0f4_4dde_769c_c9f6)?,
        load(ENTRIES_SCRIPT, 0x158e_2ca2_c4f4_27aa)?,
    ) else {
        return Ok(None);
    };
    if !entries.ends_at(ENTRIES_END) {
        return Err("the entries script doesn't end in a return".into());
    }
    let mut open = strip;
    open.set(STRIP_MOUNTED_CHECK, op::INT, 1);
    open.set(STRIP_MOUNTED_CHECK + 1, op::JUMP, 0);
    Ok(Some(Strip {
        click: redraw.share(),
        open: open.share(),
        redraw,
        entries,
        drawn: Mutex::default(),
    }))
}

fn layout() -> Option<&'static Layout> {
    LAYOUT.get().filter(|layout| layout.has(part::INTERFACES))
}

fn game_entry_open() -> Option<bool> {
    let subs = sub_interfaces(&OwnMemory, &layout()?.interfaces)?;
    Some(subs.iter().any(|sub| sub.parent == CONTENT_ID))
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
    if taken {
        OPEN.store(NONE, Ordering::Relaxed);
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
            (!removing && open_plugin().is_some()).then(|| strip.open.pair())
        }
        ENTRIES_SCRIPT => {
            let code = entries(OPEN.load(Ordering::Relaxed), removing);
            let script = strip.entries.with(&code);
            Some(strip.drawn.lock().ok()?.keep(script))
        }
        FIRST_ENTRY_CLICK..FIRST_CONTROL_CLICK => Some(strip.click.pair()),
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
        STRIP_SCRIPT | ENTRIES_SCRIPT | PANEL_SCRIPT | FIRST_ENTRY_CLICK..=LAST_CONTROL_CLICK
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
        entry.index < FIRST_SLOT && !entry.hidden && entry.action.as_deref() == Some("Close")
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
        .find(|entry| entry.index >= FIRST_SLOT && !entry.hidden && inside(entry, at));
    if let Some(entry) = entry {
        let index = entry.index - FIRST_SLOT;
        if plugin(index).is_some() && game_entry_open() == Some(false) {
            entry_clicked(index);
            redraw(REDRAW_SCRIPT);
        }
    } else if open_plugin().is_some() {
        if let Some(index) = control_at(at) {
            control_clicked(index, &USER);
        }
    }
}

fn entry_clicked(index: i32) {
    close_list();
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
    match id {
        FIRST_ENTRY_CLICK..FIRST_CONTROL_CLICK => {
            let index = id - FIRST_ENTRY_CLICK;
            if plugin(index).is_some() {
                entry_clicked(index);
            }
        }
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
    continue_wheel(&USER);
    continue_wheel(&SCRIPT);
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

pub unsafe fn hook(scripts: u64, sprites: u64) {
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
    WORK.store(work::ADD, Ordering::Release);
}

pub unsafe fn unhook() {
    if STRIP.get().is_some() {
        WORK.store(work::REMOVE, Ordering::Release);
        let start = Instant::now();
        while WORK.load(Ordering::Acquire) != work::NONE && start.elapsed() < REMOVE_TIMEOUT {
            sleep(Duration::from_millis(10));
        }
        if WORK.swap(work::NONE, Ordering::AcqRel) == work::NONE {
            agent_log!("Plugins removed from the popout.");
        } else {
            agent_log!("Plugins left in the popout: no script ran to remove them.");
        }
    }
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
