use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    thread::sleep,
    time::{Duration, Instant},
};

use decode::world::{self, ActorObject};
use ipc::{
    read::{self, Memory},
    state::{game_state, part, Layout},
};

use retour::GenericDetour;

use super::{
    detour,
    lower_planes::{self, LowerPlanes},
    minimap,
    offsets::{loc_kind, Hider},
    own::{OwnMemory, LAYOUT},
    plugins::{category, hidden_labels},
    saved::{Saved, Stored},
    unload::HookCall,
};

pub mod hide {
    pub const OTHERS: u64 = 1 << 0;
    pub const OTHERS_2D: u64 = 1 << 1;
    pub const FRIENDS: u64 = 1 << 2;
    pub const FRIENDS_CHAT: u64 = 1 << 3;
    pub const CLAN: u64 = 1 << 4;
    pub const IGNORED: u64 = 1 << 5;
    pub const LOCAL: u64 = 1 << 6;
    pub const LOCAL_2D: u64 = 1 << 7;
    pub const NPCS: u64 = 1 << 8;
    pub const NPCS_2D: u64 = 1 << 9;
    pub const PETS: u64 = 1 << 10;
    pub const THRALLS: u64 = 1 << 11;
    pub const DEAD_NPCS: u64 = 1 << 12;
    pub const RANDOM_EVENTS: u64 = 1 << 13;
    pub const ATTACKERS: u64 = 1 << 14;
    pub const PROJECTILES: u64 = 1 << 15;
    pub const SPOT_ANIMS: u64 = 1 << 16;
    pub const WALLS: u64 = 1 << 17;
    pub const WALL_DECORATIONS: u64 = 1 << 18;
    pub const GROUND_DECORATIONS: u64 = 1 << 19;
    pub const OBJECTS: u64 = 1 << 20;
    pub const GROUND_ITEMS: u64 = 1 << 21;
    pub const LOWER_PLANES: u64 = 1 << 22;
    pub const GROUND_DETAIL: u64 = 1 << 23;
    pub const GROUND: u64 = 1 << 24;
    pub const MINIMAP: u64 = 1 << 25;
    pub const MINIMAP_ICONS: u64 = 1 << 26;
    pub const MINIMAP_OBJECTS: u64 = 1 << 27;
    pub const MINIMAP_NPCS: u64 = 1 << 28;
    pub const MINIMAP_PLAYERS: u64 = 1 << 29;
    pub const MINIMAP_ITEMS: u64 = 1 << 30;
    pub const MINIMAP_OVERLAYS: u64 = 1 << 31;
    pub const MINIMAP_UNDERLAYS: u64 = 1 << 32;
    pub const ALL_MINIMAP: u64 = ALL & !((1 << 25) - 1);
    pub const ALL: u64 = (1 << 33) - 1;
}

const THRALLS: [i32; 18] = [
    10878, 10879, 10880, 10881, 10882, 10883, 10884, 10885, 10886, 15701, 15702, 15703, 15704,
    15705, 15706, 15707, 15708, 15709,
];
const RANDOM_EVENTS: [i32; 41] = [
    307, 312, 314, 322, 326, 327, 375, 376, 380, 390, 5426, 5429, 5430, 5431, 5432, 5436, 5437,
    5438, 5439, 5440, 5441, 5510, 6738, 6743, 6744, 6746, 6747, 6748, 6749, 6750, 6751, 6752, 6753,
    6754, 6755, 12551, 12552, 13443, 13444, 13445, 13446,
];
const PLAYER_BITS: u64 = hide::OTHERS
    | hide::OTHERS_2D
    | hide::FRIENDS
    | hide::FRIENDS_CHAT
    | hide::CLAN
    | hide::IGNORED
    | hide::LOCAL
    | hide::LOCAL_2D
    | hide::ATTACKERS;
const NPC_BITS: u64 = hide::NPCS
    | hide::NPCS_2D
    | hide::PETS
    | hide::THRALLS
    | hide::DEAD_NPCS
    | hide::RANDOM_EVENTS
    | hide::ATTACKERS;
const SCENE_BITS: u64 = hide::WALLS
    | hide::WALL_DECORATIONS
    | hide::GROUND_DECORATIONS
    | hide::GROUND_DETAIL
    | hide::OBJECTS
    | hide::GROUND_ITEMS;
const ENTITY_SIZE: usize = 32;
const STOP_TIMEOUT: Duration = Duration::from_secs(1);

type Predicate = unsafe extern "system" fn(*const u8) -> u8;
type QueueText = unsafe extern "system" fn(u64, u64, u64, u8);
type DrawSpotAnims = unsafe extern "system" fn(u64, u64, u64, u64, i32, u64);

struct Rule {
    hider: Hider,
    friend: Predicate,
    friends_chat: Predicate,
    clan: Predicate,
    ignored: Predicate,
    follower: Predicate,
    local_follower: Predicate,
    dead: Predicate,
}

#[derive(Default)]
struct Tracked {
    hidden: HashMap<u64, u64>,
    hidden_2d: HashMap<u64, u64>,
    lower_planes: LowerPlanes,
}

impl Tracked {
    fn shows_everything(&self) -> bool {
        self.hidden.is_empty() && self.hidden_2d.is_empty() && self.lower_planes.shown()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Choice(u64);

impl Stored for Choice {
    const FILE: &'static str = "renderer.txt";
    const DEFAULT: Self = Self(0);

    fn to_text(self) -> String {
        hidden_labels(self.0)
            .map(|label| format!("{label}\n"))
            .collect()
    }

    fn from_text(text: &str) -> Option<Self> {
        Some(Self(
            text.lines()
                .filter_map(category)
                .fold(0, |all, bit| all | bit),
        ))
    }
}

static RULE: OnceLock<Rule> = OnceLock::new();
static MASK: AtomicU64 = AtomicU64::new(0);
static CHOICE: Saved<Choice> = Saved::new();
static TRACKED: Mutex<Option<Tracked>> = Mutex::new(None);
static STOPPING: AtomicBool = AtomicBool::new(false);
static STOPPED: AtomicBool = AtomicBool::new(false);
static QUEUE_TEXT: OnceLock<GenericDetour<QueueText>> = OnceLock::new();
static DRAW_SPOT_ANIMS: OnceLock<GenericDetour<DrawSpotAnims>> = OnceLock::new();

pub fn set_rule(module_base: u64, hider: Hider) {
    let at = |rva: u32| unsafe { std::mem::transmute::<u64, Predicate>(module_base + rva as u64) };
    let _ = RULE.set(Rule {
        hider,
        friend: at(hider.friend),
        friends_chat: at(hider.friends_chat),
        clan: at(hider.clan),
        ignored: at(hider.ignored),
        follower: at(hider.follower),
        local_follower: at(hider.local_follower),
        dead: at(hider.dead),
    });
}

pub unsafe fn hook_overhead_text(module_base: u64, queue: u32) {
    let Some(detour) = detour::create::<QueueText>(
        module_base + queue as u64,
        queue_text,
        "overhead text queue",
    ) else {
        return;
    };
    detour::enable(
        QUEUE_TEXT.get_or_init(|| detour),
        "overhead text hook",
        "Overhead text hooked",
    );
}

pub unsafe fn unhook() {
    detour::disable(QUEUE_TEXT.get(), "overhead text hook", None);
    detour::disable(DRAW_SPOT_ANIMS.get(), "actor spot animation hook", None);
}

pub unsafe fn hook_actor_spot_anims(module_base: u64, draw: u32) {
    let Some(detour) = detour::create::<DrawSpotAnims>(
        module_base + draw as u64,
        draw_spot_anims,
        "actor spot animation draw",
    ) else {
        return;
    };
    detour::enable(
        DRAW_SPOT_ANIMS.get_or_init(|| detour),
        "actor spot animation hook",
        "Actor spot animations hooked",
    );
}

unsafe extern "system" fn draw_spot_anims(
    client: u64,
    view: u64,
    actor: u64,
    tint: u64,
    height: i32,
    tag: u64,
) {
    let _call = HookCall::enter();
    let hidden = mask() & hide::SPOT_ANIMS != 0
        || RULE
            .get()
            .is_some_and(|rule| *((actor + rule.hider.hidden as u64) as *const u8) != 0);
    if !hidden {
        DRAW_SPOT_ANIMS
            .get()
            .unwrap()
            .call(client, view, actor, tint, height, tag);
    }
}

unsafe extern "system" fn queue_text(client: u64, actor: u64, point: u64, player: u8) {
    let _call = HookCall::enter();
    let shown = RULE
        .get()
        .is_none_or(|rule| *((actor + rule.hider.shows_2d as u64) as *const u8) != 0);
    if shown {
        QUEUE_TEXT.get().unwrap().call(client, actor, point, player);
    }
}

fn ask(rule: &Rule, predicate: Predicate, index: i32) -> bool {
    let mut entity = [0u8; ENTITY_SIZE];
    let at = rule.hider.entity_index as usize;
    entity[at..at + 4].copy_from_slice(&index.to_le_bytes());
    unsafe { predicate(entity.as_ptr()) != 0 }
}

fn when(mask: u64, bit: u64) -> u64 {
    mask & bit
}

fn player_reasons(rule: &Rule, mask: u64, local: i32, player: &ActorObject) -> (u64, u64) {
    if mask & PLAYER_BITS == 0 {
        return (0, 0);
    }
    if player.index == local {
        return (when(mask, hide::LOCAL), when(mask, hide::LOCAL_2D));
    }
    if mask & hide::ATTACKERS != 0 && player.interacting_player == local {
        return (hide::ATTACKERS, hide::ATTACKERS);
    }
    let groups = [
        (rule.friend, hide::FRIENDS),
        (rule.friends_chat, hide::FRIENDS_CHAT),
        (rule.clan, hide::CLAN),
        (rule.ignored, hide::IGNORED),
    ];
    for (predicate, bit) in groups {
        if ask(rule, predicate, player.index) {
            return (when(mask, bit), when(mask, bit));
        }
    }
    (when(mask, hide::OTHERS), when(mask, hide::OTHERS_2D))
}

fn npc_reasons(rule: &Rule, mask: u64, local: i32, npc: &ActorObject) -> (u64, u64) {
    if mask & NPC_BITS == 0 {
        return (0, 0);
    }
    if ask(rule, rule.follower, npc.index) && !ask(rule, rule.local_follower, npc.index) {
        return (when(mask, hide::PETS), when(mask, hide::PETS));
    }
    if mask & hide::DEAD_NPCS != 0 && ask(rule, rule.dead, npc.index) {
        return (hide::DEAD_NPCS, hide::DEAD_NPCS);
    }
    if npc.interacting_player == local {
        let attackers = when(mask, hide::ATTACKERS);
        if mask & (hide::NPCS | hide::NPCS_2D) == 0 {
            return (attackers, attackers);
        }
        let only = |bit: u64| if mask & bit != 0 { attackers } else { 0 };
        return (only(hide::NPCS), only(hide::NPCS_2D));
    }
    if THRALLS.contains(&npc.id) {
        return (when(mask, hide::THRALLS), when(mask, hide::THRALLS));
    }
    if RANDOM_EVENTS.contains(&npc.id) {
        return (
            when(mask, hide::RANDOM_EVENTS),
            when(mask, hide::RANDOM_EVENTS),
        );
    }
    (when(mask, hide::NPCS), when(mask, hide::NPCS_2D))
}

fn scene_bit(kind: u8) -> u64 {
    match kind {
        loc_kind::WALL => hide::WALLS,
        loc_kind::WALL_DECORATION => hide::WALL_DECORATIONS,
        loc_kind::GROUND_DECORATION => hide::GROUND_DECORATIONS,
        loc_kind::GAME => hide::OBJECTS,
        _ => hide::GROUND_ITEMS,
    }
}

#[derive(Default)]
struct Wanted {
    hidden: HashMap<u64, u64>,
    hidden_2d: HashMap<u64, u64>,
}

impl Wanted {
    fn add(map: &mut HashMap<u64, u64>, address: u64, reason: u64) {
        let entry = map.entry(address).or_insert(0);
        if *entry == 0 {
            *entry = reason;
        }
    }

    fn hide(&mut self, address: u64, reason: u64) {
        Self::add(&mut self.hidden, address, reason);
    }

    fn hide_2d(&mut self, address: u64, reason: u64) {
        Self::add(&mut self.hidden_2d, address, reason);
    }
}

fn actors(rule: &Rule, layout: &Layout, mask: u64, wanted: &mut Wanted) {
    let memory = OwnMemory;
    let Some(local) = read::client(&memory, layout)
        .and_then(|client| memory.i32(client + layout.player.player_index as u64))
    else {
        return;
    };
    let players = world::player_objects(&memory, &layout.world).unwrap_or_default();
    for player in &players {
        let (reason, reason_2d) = player_reasons(rule, mask, local, player);
        wanted.hide(player.address, reason);
        wanted.hide_2d(player.address, reason_2d);
    }
    let npcs = world::npc_objects(&memory, &layout.world).unwrap_or_default();
    for npc in &npcs {
        let (reason, reason_2d) = npc_reasons(rule, mask, local, npc);
        wanted.hide(npc.address, reason);
        wanted.hide_2d(npc.address, reason_2d);
    }
}

fn walked(mask: u64, tracked: &Tracked) -> u64 {
    let reasons = tracked
        .hidden
        .values()
        .chain(tracked.hidden_2d.values())
        .fold(mask, |all, &reason| all | reason);
    let mut kinds = 0;
    for bits in [
        PLAYER_BITS | NPC_BITS,
        hide::PROJECTILES,
        hide::SPOT_ANIMS,
        SCENE_BITS,
    ] {
        if reasons & bits != 0 {
            kinds |= bits;
        }
    }
    kinds
}

fn collect(rule: &Rule, layout: &Layout, mask: u64, walk: u64) -> Wanted {
    let memory = OwnMemory;
    let mut wanted = Wanted::default();
    if walk & (PLAYER_BITS | NPC_BITS) != 0 && layout.has(part::WORLD) {
        actors(rule, layout, mask, &mut wanted);
    }
    if walk & hide::PROJECTILES != 0 && layout.has(part::PROJECTILES) {
        for projectile in world::projectile_objects(&memory, layout).unwrap_or_default() {
            wanted.hide(projectile, when(mask, hide::PROJECTILES));
        }
    }
    if walk & hide::SPOT_ANIMS != 0 && layout.has(part::SPOT_ANIMS) {
        for spot in world::spot_anim_objects(&memory, layout).unwrap_or_default() {
            wanted.hide(spot, when(mask, hide::SPOT_ANIMS));
        }
    }
    if walk & SCENE_BITS != 0 {
        super::scene::visit_renderables(|kind, detail, renderable| {
            wanted.hide(renderable, when(mask, scene_bit(kind)));
            if detail {
                wanted.hide(renderable, when(mask, hide::GROUND_DETAIL));
            }
        });
    }
    wanted
}

fn apply(
    tracked: &mut HashMap<u64, u64>,
    wanted: &HashMap<u64, u64>,
    field: u32,
    hidden_value: u8,
    walk: u64,
) {
    let memory = OwnMemory;
    let shown_value = hidden_value ^ 1;
    tracked.retain(|address, reason| *reason & walk == 0 || wanted.contains_key(address));
    for (&address, &reason) in wanted {
        let flag = address + field as u64;
        match (reason != 0, tracked.contains_key(&address)) {
            (true, ours) => {
                let mut current = [0];
                if !memory.read(flag, &mut current) {
                    continue;
                }
                let written = current[0] == shown_value && memory.write(flag, &[hidden_value]);
                if ours || written {
                    tracked.insert(address, reason);
                }
            }
            (false, true) => {
                memory.write(flag, &[shown_value]);
                tracked.remove(&address);
            }
            (false, false) => {}
        }
    }
}

pub fn available() -> bool {
    RULE.get().is_some()
}

pub fn supported() -> u64 {
    let optional = [
        (
            LAYOUT.get().is_some_and(lower_planes::available),
            hide::LOWER_PLANES,
        ),
        (super::ground::available(), hide::GROUND),
    ];
    let minimap = hide::ALL_MINIMAP & !minimap::supported();
    optional
        .into_iter()
        .filter(|(available, _)| !available)
        .fold(hide::ALL & !minimap, |all, (_, bit)| all & !bit)
}

pub fn mask() -> u64 {
    if STOPPING.load(Ordering::Acquire) {
        0
    } else {
        MASK.load(Ordering::Acquire)
    }
}

pub fn toggle(bit: u64) {
    let bit = bit & hide::ALL;
    let hidden = MASK.fetch_xor(bit, Ordering::AcqRel) & bit == 0;
    CHOICE.change(|choice| {
        choice.0 = if hidden {
            choice.0 | bit
        } else {
            choice.0 & !bit
        }
    });
}

pub fn load() {
    CHOICE.load();
    MASK.store(CHOICE.get().0, Ordering::Release);
}

pub fn save_when_settled() {
    CHOICE.save_when_settled();
}

pub fn save() {
    CHOICE.save();
}

pub fn on_frame() {
    let stopping = STOPPING.load(Ordering::Acquire);
    let mask = self::mask();
    if let Some(layout) = LAYOUT.get() {
        minimap::on_frame(layout, mask);
    }
    let Some(rule) = RULE.get() else {
        return;
    };
    let Ok(mut tracked) = TRACKED.lock() else {
        return;
    };
    let tracked = tracked.get_or_insert_with(Tracked::default);
    let memory = OwnMemory;
    let layout = LAYOUT
        .get()
        .filter(|layout| read::current_game_state(&memory, layout) == Some(game_state::LOGGED_IN));
    if let Some(layout) = layout {
        tracked
            .lower_planes
            .apply(layout, mask & hide::LOWER_PLANES != 0);
    } else if stopping {
        tracked.lower_planes.forget();
    }
    let walk = walked(mask, tracked);
    match layout {
        Some(layout) if walk != 0 => {
            let wanted = collect(rule, layout, mask, walk);
            apply(
                &mut tracked.hidden,
                &wanted.hidden,
                rule.hider.hidden,
                1,
                walk,
            );
            apply(
                &mut tracked.hidden_2d,
                &wanted.hidden_2d,
                rule.hider.shows_2d,
                0,
                walk,
            );
        }
        Some(_) => {}
        None => {
            tracked.hidden.clear();
            tracked.hidden_2d.clear();
        }
    }
    if stopping {
        STOPPED.store(
            tracked.shows_everything() && minimap::shows_everything(),
            Ordering::Release,
        );
    }
}

pub fn reveal(addresses: &[u64]) {
    let Ok(tracked) = TRACKED.lock() else {
        return;
    };
    let Some(tracked) = tracked.as_ref() else {
        return;
    };
    let reasons = addresses
        .iter()
        .filter_map(|address| tracked.hidden.get(address))
        .fold(0, |all, &reason| all | reason);
    let shown = reasons & MASK.fetch_and(!reasons, Ordering::AcqRel);
    if shown != 0 {
        agent_log!(
            "Renderer shows {} again, because a script reached for something hidden.",
            super::plugins::hidden_names(shown)
        );
    }
}

pub fn stop() {
    let idle = TRACKED
        .lock()
        .map(|tracked| tracked.as_ref().is_none_or(Tracked::shows_everything))
        .unwrap_or(true)
        && minimap::shows_everything();
    if idle || !super::frame::active() {
        return;
    }
    STOPPING.store(true, Ordering::Release);
    let start = Instant::now();
    while !STOPPED.load(Ordering::Acquire) {
        if start.elapsed() > STOP_TIMEOUT {
            agent_log!("No frame was drawn to show hidden entities again, leaving them hidden.");
            return;
        }
        sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU8;

    use super::*;

    #[test]
    fn a_flag_the_client_reset_is_hidden_again_and_restored() {
        let flag = Box::new(AtomicU8::new(0));
        let address = flag.as_ptr() as u64;
        let mut tracked = HashMap::new();
        let mut frame = |reason: u64| {
            let wanted = HashMap::from([(address, reason)]);
            apply(&mut tracked, &wanted, 0, 1, hide::OTHERS);
            flag.load(Ordering::Relaxed)
        };
        assert_eq!(frame(hide::OTHERS), 1);
        flag.store(0, Ordering::Relaxed);
        assert_eq!(frame(hide::OTHERS), 1);
        assert_eq!(frame(0), 0);
    }

    #[test]
    fn every_choice_survives_a_save() {
        for mask in [0, hide::OTHERS_2D | hide::GROUND, hide::ALL] {
            let choice = Choice(mask);
            assert_eq!(Choice::from_text(&choice.to_text()), Some(choice));
        }
        assert_eq!(
            Choice::from_text("Others\nGone box\n"),
            Some(Choice(hide::OTHERS))
        );
    }

    #[test]
    fn a_flag_the_client_hid_itself_is_left_alone() {
        let flag = Box::new(AtomicU8::new(1));
        let address = flag.as_ptr() as u64;
        let mut tracked = HashMap::new();
        for reason in [hide::OTHERS, 0] {
            let wanted = HashMap::from([(address, reason)]);
            apply(&mut tracked, &wanted, 0, 1, hide::OTHERS);
        }
        assert_eq!(flag.load(Ordering::Relaxed), 1);
    }
}
