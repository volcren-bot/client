use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
        OnceLock,
    },
};

use decode::{state::varp, widgets::sub_interfaces};
use ipc::read;
use retour::GenericDetour;

use super::{
    super::{definitions, detour, own::OwnMemory, unload::HookCall},
    server_switch, settings_link,
    strip::{layout, now_ms, NONE},
};

const OVERLAY: i32 = 1;
const UNLOAD: u8 = 1;
const OPEN_VARBIT: u32 = 13090;
const HIDDEN_VARBIT: u32 = 13982;
const CHECK_INTERVAL_MS: u64 = 20;

type Open = unsafe extern "system" fn(*mut c_void, i32, i32, i32) -> *mut c_void;
type Close = unsafe extern "system" fn(*mut c_void, i32, i32, u8);
type SentClicks = unsafe extern "system" fn(*mut c_void, i32, i32) -> u32;

static SENT_CLICKS: OnceLock<GenericDetour<SentClicks>> = OnceLock::new();
static FUNCTIONS: OnceLock<(Open, Close)> = OnceLock::new();
static MOUNTED: AtomicI32 = AtomicI32::new(NONE);
static READY: AtomicBool = AtomicBool::new(false);
static CHANGED: AtomicBool = AtomicBool::new(false);
static NEXT_CHECK: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn sent_clicks(client: *mut c_void, component: i32, child: i32) -> u32 {
    let _call = HookCall::enter();
    if component >> 16 == MOUNTED.load(Ordering::Acquire) {
        settings_link::on_click(component);
        server_switch::on_click(component, child);
        return 0;
    }
    SENT_CLICKS.get().unwrap().call(client, component, child)
}

pub unsafe fn hook([open, close, clicks]: [u64; 3]) {
    let Some(clicks) = detour::create::<SentClicks>(clicks, sent_clicks, "sent clicks") else {
        return;
    };
    let clicks = SENT_CLICKS.get_or_init(|| clicks);
    detour::enable(clicks, "sent clicks hook", "Sent clicks hooked");
    if clicks.is_enabled() {
        FUNCTIONS.get_or_init(|| {
            (
                detour::function::<Open>(open),
                detour::function::<Close>(close),
            )
        });
    }
}

pub unsafe fn unhook() {
    detour::disable(
        SENT_CLICKS.get(),
        "sent clicks hook",
        Some("Sent clicks unhooked"),
    );
}

pub fn ready() -> bool {
    READY.load(Ordering::Acquire)
}

pub fn mounted() -> bool {
    MOUNTED.load(Ordering::Acquire) != NONE
}

pub fn changed() -> bool {
    CHANGED.load(Ordering::Acquire)
}

pub fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::AcqRel)
}

pub fn soon() {
    NEXT_CHECK.store(0, Ordering::Relaxed);
}

pub fn server_open() -> Option<i32> {
    varbit(OPEN_VARBIT)
}

pub fn popout_hidden() -> bool {
    varbit(HIDDEN_VARBIT) == Some(1)
}

fn varbit(id: u32) -> Option<i32> {
    let bits = definitions::get().ok()?.varbits.get(&id)?;
    Some(bits.value(varp(&OwnMemory, layout()?, bits.varp as usize)?))
}

fn panel_in(parent: i32) -> Option<i32> {
    let subs = sub_interfaces(&OwnMemory, &layout()?.interfaces)?;
    Some(
        subs.iter()
            .find(|sub| sub.parent == parent)
            .map_or(NONE, |sub| sub.group),
    )
}

pub fn server_owns(parent: i32) -> Option<bool> {
    let panel = panel_in(parent)?;
    let ours = panel == MOUNTED.load(Ordering::Acquire);
    Some(panel != NONE && (!ours || server_open().is_some_and(|open| open != 0)))
}

fn set(panel: i32) {
    MOUNTED.store(panel, Ordering::Release);
    CHANGED.store(true, Ordering::Release);
}

pub unsafe fn follow(parent: i32, wanted: i32) {
    let Some(&(open, close)) = FUNCTIONS.get() else {
        return;
    };
    let now = now_ms();
    if !ready() {
        if server_open().is_some() {
            READY.store(true, Ordering::Release);
            CHANGED.store(true, Ordering::Release);
        }
        return;
    }
    if wanted == NONE && !mounted() || now < NEXT_CHECK.load(Ordering::Relaxed) {
        return;
    }
    NEXT_CHECK.store(now + CHECK_INTERVAL_MS, Ordering::Relaxed);
    let Some(mut panel) = panel_in(parent) else {
        return;
    };
    let Some(client) = layout().and_then(|layout| read::client(&OwnMemory, layout)) else {
        return;
    };
    let client = client as *mut c_void;
    let mounted = MOUNTED.load(Ordering::Acquire);
    let server_open = server_open().unwrap_or(0) != 0;
    if mounted != NONE && (server_open || panel != mounted) {
        set(NONE);
    } else if mounted != NONE && mounted != wanted {
        close(client, parent, mounted, UNLOAD);
        set(NONE);
        panel = NONE;
    }
    if wanted != NONE && panel == NONE && !server_open {
        set(wanted);
        open(client, parent, wanted, OVERLAY);
    }
}
