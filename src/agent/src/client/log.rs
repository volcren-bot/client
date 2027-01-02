use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use ipc::{read::Memory, Mapped};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE},
    },
};

use super::own::OwnMemory;
use crate::shared::{
    mapping::{SharedMemory, SharedSlot},
    windows::wide,
};

pub struct SharedLog<T> {
    memory: SharedSlot<T>,
    start: OnceLock<Instant>,
}

impl<T> SharedLog<T> {
    pub const fn new() -> Self {
        Self {
            memory: SharedSlot::new(),
            start: OnceLock::new(),
        }
    }

    pub fn open(&self, name: fn(u32) -> String, what: &str, init: fn(Mapped<'_, T>)) -> bool {
        if self.get().is_some() {
            return true;
        }
        let memory = match SharedMemory::create(&name(std::process::id())) {
            Ok(memory) => memory,
            Err(error) => {
                agent_log!("Cannot create the {what} log shared memory: {error}.");
                return false;
            }
        };
        init(memory.mapped());
        self.memory.set(memory);
        self.start.get_or_init(Instant::now);
        true
    }

    pub fn get(&self) -> Option<Mapped<'_, T>> {
        self.memory.get().map(SharedMemory::mapped)
    }

    pub fn elapsed(&self) -> Duration {
        self.start.get().map_or(Duration::ZERO, Instant::elapsed)
    }

    pub unsafe fn close(&self) {
        self.memory.close();
    }
}

pub fn wake(mut mask: u32, event_name: fn(u32, u32) -> String, mut gone: impl FnMut(u32)) {
    let pid = std::process::id();
    while mask != 0 {
        let slot = mask.trailing_zeros();
        mask &= mask - 1;
        let name = wide(&event_name(pid, slot));
        match unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) } {
            Ok(event) => {
                let _ = unsafe { SetEvent(event) };
                let _ = unsafe { CloseHandle(event) };
            }
            Err(_) => gone(slot),
        }
    }
}

pub struct Tick(OnceLock<(u64, u32)>);

impl Tick {
    pub const fn new() -> Self {
        Self(OnceLock::new())
    }

    pub fn set(&self, module_base: u64, tick: Option<(u32, u32)>) {
        if let Some((client, offset)) = tick {
            let _ = self.0.set((module_base + client as u64, offset));
        }
    }

    pub fn read(&self) -> Option<i32> {
        let &(client, offset) = self.0.get()?;
        let memory = OwnMemory;
        memory
            .ptr(client)
            .and_then(|client| memory.i32(client + offset as u64))
    }
}
