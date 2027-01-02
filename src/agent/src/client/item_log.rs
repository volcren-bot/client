use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::OnceLock,
};

use decode::world::{item_slot, Item};
use ipc::{
    item_log::{item_log_memory_name, item_wake_event_name, Change, Log, NO_TICK},
    state::WorldLayout,
};

use super::{
    detour::Hook,
    log::{wake, SharedLog, Tick},
    offsets::ItemContainers,
    own::OwnMemory,
    unload::HookCall,
};

type SetSlot = unsafe extern "system" fn(i32, i32, i32, i32);

static SET_SLOT: Hook<SetSlot> = Hook::new("Item container writes");
static CONTAINERS: OnceLock<WorldLayout> = OnceLock::new();
static TICK: Tick = Tick::new();
static LOG: SharedLog<Log> = SharedLog::new();

pub unsafe fn close() {
    LOG.close();
}

fn log(change: &Change) {
    let Some(log) = LOG.get() else { return };
    log.push(LOG.elapsed().as_millis() as u64, change);
    wake(log.subscribers(), item_wake_event_name, |slot| {
        log.unsubscribe(slot)
    });
}

unsafe extern "system" fn set_slot(container: i32, slot: i32, item: i32, quantity: i32) {
    let _call = HookCall::enter();
    let detour = SET_SLOT.original();
    let old = catch_unwind(AssertUnwindSafe(|| {
        CONTAINERS
            .get()
            .map(|layout| item_slot(&OwnMemory, layout, container, slot))
    }))
    .ok()
    .flatten();
    detour.call(container, slot, item, quantity);
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(old) = old else { return };
        if old.is_some_and(|old| old.id == item && old.quantity == quantity) {
            return;
        }
        let old_known = old.is_some();
        let old = old.unwrap_or(Item {
            slot,
            id: -1,
            quantity: 0,
        });
        log(&Change {
            tick: TICK.read().unwrap_or(NO_TICK),
            container,
            slot,
            old_known,
            old_item: old.id,
            old_quantity: old.quantity,
            new_item: item,
            new_quantity: quantity,
        });
    }));
}

pub unsafe fn hook(
    module_base: u64,
    rule: u32,
    containers: ItemContainers,
    tick: Option<(u32, u32)>,
) {
    if SET_SLOT.get().is_some() || !LOG.open(item_log_memory_name, "item", |log| log.init()) {
        return;
    }
    let _ = CONTAINERS.set(WorldLayout {
        module_base,
        containers: containers.table,
        container_ids: containers.ids,
        container_quantities: containers.quantities,
        container_next: containers.next,
        ..Default::default()
    });
    TICK.set(module_base, tick);
    SET_SLOT.install(module_base + rule as u64, set_slot, ());
}

pub unsafe fn unhook() {
    SET_SLOT.disable();
}
