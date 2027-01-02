use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering},
        OnceLock,
    },
};

use ipc::read::Memory;

use super::{
    detour::Hook,
    offsets::Frame,
    own::{note_game_thread, OwnMemory},
    unload::HookCall,
};

type Step = unsafe extern "system" fn(u64, f32);

static TICK: Hook<Step> = Hook::new("Frame tick");
static DRAW: Hook<Step> = Hook::new("Frame draw step");
static DRAW_SLOT: AtomicU32 = AtomicU32::new(0);
static IMAGE: OnceLock<(u64, u64)> = OnceLock::new();
static DRAW_TRIED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static OFFSET_X: AtomicI32 = AtomicI32::new(0);
static OFFSET_Y: AtomicI32 = AtomicI32::new(0);

pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub fn set_viewport_offset(x: i32, y: i32) {
    OFFSET_X.store(x, Ordering::Relaxed);
    OFFSET_Y.store(y, Ordering::Relaxed);
}

pub fn on_frame(offset: (i32, i32)) {
    let _ = catch_unwind(super::drawn::on_frame);
    let _ = catch_unwind(|| super::act::on_frame(offset));
    let _ = catch_unwind(super::menu::capture);
}

unsafe extern "system" fn draw(app: u64, delta: f32) {
    let _call = HookCall::enter();
    note_game_thread();
    let _ = catch_unwind(super::hider::on_frame);
    DRAW.original().call(app, delta);
    let offset = (
        OFFSET_X.load(Ordering::Relaxed),
        OFFSET_Y.load(Ordering::Relaxed),
    );
    on_frame(offset);
}

unsafe fn hook_draw(app: u64) {
    let memory = OwnMemory;
    let slot = DRAW_SLOT.load(Ordering::Relaxed) as u64;
    let Some(&(base, end)) = IMAGE.get() else {
        return;
    };
    let Some(address) = memory
        .ptr(app)
        .and_then(|vtable| memory.ptr(vtable + slot))
        .filter(|&address| (base..end).contains(&address))
    else {
        agent_log!("The frame's draw step isn't in the client image.");
        return;
    };
    if DRAW.install(address, draw, ()) {
        ACTIVE.store(true, Ordering::Release);
        agent_log!("The frame's draw step is at +{:#x}.", address - base);
    }
}

unsafe extern "system" fn tick(app: u64, delta: f32) {
    let _call = HookCall::enter();
    if !DRAW_TRIED.swap(true, Ordering::AcqRel) {
        let _ = catch_unwind(AssertUnwindSafe(|| hook_draw(app)));
    }
    TICK.original().call(app, delta)
}

pub unsafe fn hook(module_base: u64, image_size: u64, rule: Frame) {
    let _ = IMAGE.set((module_base, module_base + image_size));
    DRAW_SLOT.store(rule.draw_slot, Ordering::Relaxed);
    TICK.install(module_base + rule.tick as u64, tick, ());
}

pub unsafe fn unhook() {
    DRAW.disable();
    TICK.disable();
}
