use std::sync::{
    atomic::{AtomicU64, Ordering},
    OnceLock,
};

use ipc::{
    read::{self, Memory},
    state::{part, Layout},
};
use retour::{Function, GenericDetour};

use super::{
    detour,
    hider::{self, hide},
    offsets::{MinimapDraw, Scene},
    own::OwnMemory,
    unload::HookCall,
};

type Draw = unsafe extern "system" fn(u64, u64, i32, i32, u64) -> u8;
type Icons = unsafe extern "system" fn(u64, i32, i32, u64, i32, i32, i32);
type Dot = unsafe extern "system" fn(u64, i32, i32, i32, i32, i32, i32, u64, u64);
type Tile = unsafe extern "system" fn(u64, u64, i32, i32, i32, i32, i32, i32);
type Sprite = unsafe extern "system" fn(u64, u64, i32, i32, i32, i32) -> u64;

const PICTURE_BITS: u64 = hide::MINIMAP_OBJECTS | hide::MINIMAP_OVERLAYS | hide::MINIMAP_UNDERLAYS;
const HIDDEN_STATE: i32 = 2;
const NOT_DRAWN: i32 = -1;
const ITEM_DOT: i32 = 5;
const NPC_DOT: i32 = 6;
const OUT_OF_RANGE: i32 = 10_000;
const BLACK: u32 = 0xff00_0000;
const TILE_ENTRY: u64 = 0x10;
const TILE_POINTER: u64 = 8;

#[derive(Clone, Copy)]
pub struct Rule {
    pub draw: MinimapDraw,
    pub scene: Scene,
    pub tile_paint: u32,
    pub tile_model: u32,
}

static RULE: OnceLock<Rule> = OnceLock::new();
static DRAW: OnceLock<GenericDetour<Draw>> = OnceLock::new();
static ICONS: OnceLock<GenericDetour<Icons>> = OnceLock::new();
static DOT: OnceLock<GenericDetour<Dot>> = OnceLock::new();
static TILE: OnceLock<GenericDetour<Tile>> = OnceLock::new();
static SPRITE: OnceLock<GenericDetour<Sprite>> = OnceLock::new();
static OBJECT: AtomicU64 = AtomicU64::new(0);
static PICTURE: AtomicU64 = AtomicU64::new(0);

unsafe fn hook_one<T: Function>(
    slot: &OnceLock<GenericDetour<T>>,
    address: u64,
    detour: T,
    what: &str,
) {
    if let Some(created) = detour::create(address, detour, what) {
        detour::enable(
            slot.get_or_init(|| created),
            what,
            &format!("Hooked the {what}"),
        );
    }
}

pub unsafe fn hook(module_base: u64, rule: Rule) {
    let _ = RULE.set(rule);
    let at = |rva: u32| module_base + rva as u64;
    hook_one(&DRAW, at(rule.draw.draw), draw, "minimap draw");
    hook_one(&ICONS, at(rule.draw.icons), icons, "minimap icon draw");
    hook_one(&DOT, at(rule.draw.dot), dot, "minimap dot draw");
    hook_one(&TILE, at(rule.draw.tile), tile, "minimap tile draw");
    hook_one(&SPRITE, at(rule.draw.sprite), sprite, "minimap sprite draw");
}

pub unsafe fn unhook() {
    detour::disable(DRAW.get(), "minimap draw", None);
    detour::disable(ICONS.get(), "minimap icon draw", None);
    detour::disable(DOT.get(), "minimap dot draw", None);
    detour::disable(TILE.get(), "minimap tile draw", None);
    detour::disable(SPRITE.get(), "minimap sprite draw", None);
}

fn hooked<T: Function>(detour: &OnceLock<GenericDetour<T>>) -> bool {
    detour.get().is_some_and(GenericDetour::is_enabled)
}

pub fn supported() -> u64 {
    [
        (hooked(&DRAW), hide::MINIMAP),
        (hooked(&ICONS), hide::MINIMAP_ICONS),
        (
            hooked(&DOT),
            hide::MINIMAP_NPCS | hide::MINIMAP_PLAYERS | hide::MINIMAP_ITEMS,
        ),
        (hooked(&SPRITE), hide::MINIMAP_OBJECTS),
        (
            hooked(&TILE),
            hide::MINIMAP_OVERLAYS | hide::MINIMAP_UNDERLAYS,
        ),
    ]
    .into_iter()
    .filter(|(hooked, _)| *hooked)
    .fold(0, |all, (_, bits)| all | bits)
}

pub fn shows_everything() -> bool {
    PICTURE.load(Ordering::Acquire) == 0
}

pub fn on_frame(layout: &Layout, mask: u64) {
    let Some(rule) = RULE.get().filter(|_| layout.has(part::MINIMAP)) else {
        return;
    };
    let memory = OwnMemory;
    let Some(object) = read::client(&memory, layout)
        .and_then(|client| memory.ptr(client + layout.minimap.object as u64))
    else {
        return;
    };
    OBJECT.store(object, Ordering::Release);
    let wanted = mask & PICTURE_BITS;
    if PICTURE.load(Ordering::Acquire) != wanted
        && memory.write(
            object + rule.draw.drawn_plane as u64,
            &NOT_DRAWN.to_le_bytes(),
        )
    {
        PICTURE.store(wanted, Ordering::Release);
    }
}

fn hides(bit: u64) -> bool {
    hider::mask() & bit != 0
}

unsafe fn get<T>(address: u64) -> T {
    (address as *const T).read_unaligned()
}

unsafe fn with_value<T, R>(address: u64, value: T, run: impl FnOnce() -> R) -> R {
    let field = address as *mut T;
    let own = field.replace(value);
    let result = run();
    field.write(own);
    result
}

unsafe extern "system" fn draw(map: u64, component: u64, x: i32, y: i32, cycle: u64) -> u8 {
    let _call = HookCall::enter();
    let run = || DRAW.get().unwrap().call(map, component, x, y, cycle);
    match RULE.get().filter(|_| hides(hide::MINIMAP)) {
        Some(rule) => with_value(map + rule.draw.state as u64, HIDDEN_STATE, run),
        None => run(),
    }
}

unsafe extern "system" fn icons(
    map: u64,
    x: i32,
    y: i32,
    mask: u64,
    half_tile: i32,
    focal_x: i32,
    focal_y: i32,
) {
    let _call = HookCall::enter();
    if !hides(hide::MINIMAP_ICONS) {
        ICONS
            .get()
            .unwrap()
            .call(map, x, y, mask, half_tile, focal_x, focal_y);
    }
}

fn dot_bit(kind: i32) -> u64 {
    match kind {
        ITEM_DOT => hide::MINIMAP_ITEMS,
        NPC_DOT => hide::MINIMAP_NPCS,
        _ => hide::MINIMAP_PLAYERS,
    }
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn dot(
    map: u64,
    x: i32,
    y: i32,
    from_x: i32,
    from_y: i32,
    angle: i32,
    kind: i32,
    name: u64,
    mask: u64,
) {
    let _call = HookCall::enter();
    let from_x = if hides(dot_bit(kind)) {
        OUT_OF_RANGE
    } else {
        from_x
    };
    DOT.get()
        .unwrap()
        .call(map, x, y, from_x, from_y, angle, kind, name, mask);
}

unsafe extern "system" fn sprite(
    canvas: u64,
    image: u64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> u64 {
    let _call = HookCall::enter();
    let on_minimap = RULE
        .get()
        .is_some_and(|rule| canvas == OBJECT.load(Ordering::Acquire) + rule.draw.canvas as u64);
    if on_minimap && hides(hide::MINIMAP_OBJECTS) {
        return 0;
    }
    SPRITE
        .get()
        .unwrap()
        .call(canvas, image, x, y, width, height)
}

unsafe fn tile_at(scene: u64, rule: &Scene, plane: i32, x: i32, y: i32) -> u64 {
    let size = |field: u32| get::<i32>(scene + field as u64);
    let index = (plane * size(rule.size_x) + x) * size(rule.size_y) + y;
    let entry = get::<u64>(scene + rule.tiles as u64) + index as u64 * TILE_ENTRY;
    get(entry + TILE_POINTER)
}

#[derive(Debug, PartialEq, Eq)]
enum Ground {
    AsIs,
    Skipped,
    Blackened(u32),
}

fn ground(draw: &MinimapDraw, mask: u64, flat: bool, has_overlay: bool) -> Ground {
    let overlays = mask & hide::MINIMAP_OVERLAYS != 0;
    let underlays = mask & hide::MINIMAP_UNDERLAYS != 0;
    match (overlays, underlays) {
        (false, false) => Ground::AsIs,
        (true, true) => Ground::Skipped,
        _ if flat && has_overlay == overlays => Ground::Skipped,
        _ if flat => Ground::AsIs,
        (true, false) => Ground::Blackened(draw.overlay_colour),
        (false, true) => Ground::Blackened(draw.underlay_colour),
    }
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn tile(
    scene: u64,
    image: u64,
    offset: i32,
    stride: i32,
    size: i32,
    plane: i32,
    x: i32,
    y: i32,
) {
    let _call = HookCall::enter();
    let run = || {
        TILE.get()
            .unwrap()
            .call(scene, image, offset, stride, size, plane, x, y)
    };
    let mask = hider::mask();
    let Some(rule) = RULE
        .get()
        .filter(|_| plane >= 0 && mask & (hide::MINIMAP_OVERLAYS | hide::MINIMAP_UNDERLAYS) != 0)
    else {
        return run();
    };
    let tile = tile_at(scene, &rule.scene, plane, x, y);
    if tile == 0 {
        return run();
    }
    let flat = get::<u64>(tile + rule.tile_paint as u64) != 0;
    let has_overlay = get::<i32>(tile + rule.draw.overlay_id as u64) != 0;
    let model = get::<u64>(tile + rule.tile_model as u64);
    match ground(&rule.draw, mask, flat, has_overlay) {
        Ground::Skipped => {}
        Ground::Blackened(colour) if model != 0 => with_value(model + colour as u64, BLACK, run),
        _ => run(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAW: MinimapDraw = MinimapDraw {
        draw: 0,
        state: 0,
        icons: 0,
        dot: 0,
        tile: 0,
        sprite: 0,
        canvas: 0,
        drawn_plane: 0,
        overlay_id: 0,
        underlay_colour: 0x74,
        overlay_colour: 0x78,
    };

    #[test]
    fn each_ground_box_leaves_the_other_ground_alone() {
        let ground = |mask, flat, has_overlay| ground(&DRAW, mask, flat, has_overlay);
        let (overlays, underlays) = (hide::MINIMAP_OVERLAYS, hide::MINIMAP_UNDERLAYS);
        assert_eq!(ground(0, true, true), Ground::AsIs);
        assert_eq!(ground(overlays | underlays, false, true), Ground::Skipped);

        assert_eq!(ground(overlays, true, true), Ground::Skipped);
        assert_eq!(ground(overlays, true, false), Ground::AsIs);
        assert_eq!(ground(overlays, false, true), Ground::Blackened(0x78));

        assert_eq!(ground(underlays, true, false), Ground::Skipped);
        assert_eq!(ground(underlays, true, true), Ground::AsIs);
        assert_eq!(ground(underlays, false, true), Ground::Blackened(0x74));
    }
}
