use std::{
    panic::catch_unwind,
    sync::atomic::{AtomicI32, Ordering},
};

use super::{detour::Hook, unload::HookCall};

type Paint = unsafe extern "system" fn(u64, u64, u32, u32, u32);

static PAINT: Hook<Paint> = Hook::new("Interface paint");
static VIEWPORT: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];

pub fn hooked() -> bool {
    PAINT.is_enabled()
}

pub fn set_viewport(viewport: [i32; 4]) {
    for (kept, value) in VIEWPORT.iter().zip(viewport) {
        kept.store(value, Ordering::Relaxed);
    }
}

unsafe extern "system" fn paint(painter: u64, context: u64, width: u32, height: u32, scaling: u32) {
    let _call = HookCall::enter();
    let _ = catch_unwind(|| {
        let viewport = VIEWPORT.each_ref().map(|v| v.load(Ordering::Relaxed));
        super::hooks::paint_world_layer(viewport);
    });
    PAINT
        .original()
        .call(painter, context, width, height, scaling);
}

pub unsafe fn hook(address: u64) {
    PAINT.install(address, paint, ());
}

pub unsafe fn unhook() {
    PAINT.disable();
}
