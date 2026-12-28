use std::{
    panic::catch_unwind,
    sync::{
        atomic::{AtomicI32, Ordering},
        OnceLock,
    },
};

use retour::GenericDetour;

use super::{detour, unload::HookCall};

type Paint = unsafe extern "system" fn(u64, u64, u32, u32, u32);

static PAINT: OnceLock<GenericDetour<Paint>> = OnceLock::new();
static VIEWPORT: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];

pub fn hooked() -> bool {
    PAINT.get().is_some_and(GenericDetour::is_enabled)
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
        .get()
        .unwrap()
        .call(painter, context, width, height, scaling);
}

pub unsafe fn hook(address: u64) {
    if PAINT.get().is_some() {
        return;
    }
    let Some(detour) = detour::create::<Paint>(address, paint, "interface paint") else {
        return;
    };
    detour::enable(
        PAINT.get_or_init(|| detour),
        "interface paint hook",
        "Interface paint hooked",
    );
}

pub unsafe fn unhook() {
    detour::disable(
        PAINT.get(),
        "interface paint hook",
        Some("Interface paint unhooked"),
    );
}
