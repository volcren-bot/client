use std::{
    ffi::c_void,
    mem::forget,
    ptr::{null_mut, NonNull},
    sync::atomic::{AtomicPtr, Ordering},
};

use ipc::Mapped;
use windows::{
    core::{Error, Result, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        System::Memory::{
            CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
            MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
        },
    },
};

use super::windows::wide;

pub struct SharedMemory<T> {
    view: NonNull<T>,
    mapping: HANDLE,
}

unsafe impl<T> Send for SharedMemory<T> {}
unsafe impl<T> Sync for SharedMemory<T> {}

impl<T> SharedMemory<T> {
    pub fn create(name: &str) -> Result<Self> {
        let name = wide(name);
        unsafe {
            let mapping = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size_of::<T>() as u32,
                PCWSTR(name.as_ptr()),
            )?;
            let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<T>());
            let Some(view) = NonNull::new(view.Value.cast()) else {
                let error = Error::from_thread();
                let _ = CloseHandle(mapping);
                return Err(error);
            };
            Ok(Self { view, mapping })
        }
    }

    pub fn view(&self) -> NonNull<T> {
        self.view
    }

    pub fn mapped(&self) -> Mapped<'_, T> {
        unsafe { Mapped::attach(self.view) }
    }

    pub fn keep_mapping(self) -> NonNull<T> {
        let view = self.view;
        forget(self);
        view
    }
}

impl<T> Drop for SharedMemory<T> {
    fn drop(&mut self) {
        unsafe {
            unmap(self.view);
            if let Err(error) = CloseHandle(self.mapping) {
                agent_log!("Failed to close shared memory: {error}.");
            }
        }
    }
}

pub unsafe fn unmap<T>(view: NonNull<T>) {
    let view = MEMORY_MAPPED_VIEW_ADDRESS {
        Value: view.as_ptr().cast::<c_void>(),
    };
    if let Err(error) = UnmapViewOfFile(view) {
        agent_log!("Failed to unmap shared memory: {error}.");
    }
}

pub struct SharedSlot<T>(AtomicPtr<SharedMemory<T>>);

impl<T> SharedSlot<T> {
    pub const fn new() -> Self {
        Self(AtomicPtr::new(null_mut()))
    }

    pub fn set(&self, memory: SharedMemory<T>) {
        let memory = Box::into_raw(Box::new(memory));
        let empty =
            self.0
                .compare_exchange(null_mut(), memory, Ordering::AcqRel, Ordering::Acquire);
        if empty.is_err() {
            drop(unsafe { Box::from_raw(memory) });
        }
    }

    pub fn get(&self) -> Option<&SharedMemory<T>> {
        unsafe { self.0.load(Ordering::Acquire).as_ref() }
    }

    pub unsafe fn close(&self) {
        let memory = self.0.swap(null_mut(), Ordering::AcqRel);
        if !memory.is_null() {
            drop(Box::from_raw(memory));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(what: &str) -> String {
        format!("AGENT_TEST_{what}_{}", std::process::id())
    }

    fn read(memory: &SharedMemory<u64>) -> u64 {
        unsafe { memory.view().as_ptr().read_volatile() }
    }

    #[test]
    fn a_second_map_sees_what_the_first_wrote_until_both_are_dropped() {
        let create = || SharedMemory::<u64>::create(&name("SHARED")).unwrap();
        let first = create();
        unsafe { first.view().as_ptr().write_volatile(7) };
        let second = create();
        drop(first);
        assert_eq!(read(&second), 7);
        drop(second);
        assert_eq!(read(&create()), 0);
    }

    #[test]
    fn a_kept_mapping_outlives_its_view() {
        let create = || SharedMemory::<u64>::create(&name("KEPT")).unwrap();
        let view = create().keep_mapping();
        unsafe {
            view.as_ptr().write_volatile(7);
            unmap(view);
        }
        assert_eq!(read(&create()), 7);
    }

    #[test]
    fn a_slot_keeps_its_first_memory_until_it_is_closed() {
        let slot = SharedSlot::new();
        assert!(slot.get().is_none());
        for (what, value) in [("FIRST", 1), ("SECOND", 2)] {
            let memory = SharedMemory::<u64>::create(&name(what)).unwrap();
            unsafe { memory.view().as_ptr().write_volatile(value) };
            slot.set(memory);
        }
        assert_eq!(slot.get().map(read), Some(1));
        unsafe { slot.close() };
        assert!(slot.get().is_none());
    }
}
