use ipc::{
    build_id, frame_event_name, offsets_state, overlay_mode, shared_memory_name, Header,
    IMAGE_DATA_SIZE, OVERLAY_SLOTS, PROTOCOL_VERSION, VERSION_LEN,
};
use std::{
    ffi::CString,
    ptr::{
        addr_of, addr_of_mut, null_mut, read_unaligned, read_volatile, write_bytes, write_unaligned,
    },
    sync::{Mutex, MutexGuard, OnceLock},
};
use windows::{
    core::{PCSTR, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::LibraryLoader::GetModuleFileNameW,
        System::Memory::{
            CreateFileMappingA, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
            MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
        },
        System::Threading::{CreateEventW, SetEvent},
    },
};

use super::{main::module, windows::wide};

pub fn version() -> [u8; VERSION_LEN] {
    static VERSION: OnceLock<[u8; VERSION_LEN]> = OnceLock::new();
    *VERSION.get_or_init(|| {
        let mut buffer = [0u16; 1024];
        let len = unsafe { GetModuleFileNameW(Some(module()), &mut buffer) } as usize;
        let path = String::from_utf16_lossy(&buffer[..len]);
        match std::fs::read(&path) {
            Ok(dll) => build_id(&dll),
            Err(error) => {
                agent_log!("Cannot read {path} to compute the version: {error}.");
                [b'0'; VERSION_LEN]
            }
        }
    })
}

#[repr(C, packed)]
struct SharedMemory {
    header: Header,
    img: [u8; IMAGE_DATA_SIZE],
    overlay: [[u8; IMAGE_DATA_SIZE]; OVERLAY_SLOTS],
}

const BUFFER_SIZE: usize = size_of::<SharedMemory>();

pub struct MemoryManager {
    ptr: *mut SharedMemory,
    hmap: HANDLE,
    frame_event: HANDLE,
}

unsafe impl Send for MemoryManager {}
unsafe impl Sync for MemoryManager {}

fn map_view(hmap: HANDLE) -> *mut SharedMemory {
    let view = unsafe { MapViewOfFile(hmap, FILE_MAP_ALL_ACCESS, 0, 0, BUFFER_SIZE) };
    assert!(!view.Value.is_null(), "Cannot map memory.");
    view.Value.cast()
}

impl MemoryManager {
    pub fn create_map(pid: u32) -> Self {
        let version = version();
        let name = CString::new(shared_memory_name(pid)).unwrap();
        let hmap = unsafe {
            CreateFileMappingA(
                HANDLE::default(),
                None,
                PAGE_READWRITE,
                0,
                BUFFER_SIZE as u32,
                PCSTR(name.as_ptr().cast()),
            )
        }
        .expect("Cannot initialize mappings.");
        let ptr = map_view(hmap);

        let header = Header {
            flag: 1,
            version,
            protocol: PROTOCOL_VERSION,
            mouse_x: ipc::MOUSE_UNSEEN,
            mouse_y: ipc::MOUSE_UNSEEN,
            width: -1,
            height: -1,
            offset_x: 0,
            offset_y: 0,
            window_height: -1,
            overlay_mode: overlay_mode::OFF,
            offsets_state: offsets_state::PENDING,
            capture_enabled: 0,
            overlay_serial: 0,
            overlay_hash: 0,
            frame_serial: 0,
            overlay_sizes: [[0; 2]; OVERLAY_SLOTS],
            overlay_writer: 0,
            dev_options: 0,
        };
        unsafe { (*ptr).header = header };

        let event_name = wide(&frame_event_name(pid));
        let frame_event = unsafe { CreateEventW(None, false, false, PCWSTR(event_name.as_ptr())) }
            .unwrap_or_else(|error| {
                agent_log!(
                    "Cannot create the frame event ({error}); overlays fall back to polling."
                );
                HANDLE::default()
            });

        Self {
            ptr,
            hmap,
            frame_event,
        }
    }

    pub fn mark_closed(&self) {
        if !self.ptr.is_null() {
            unsafe { (*self.ptr).header.flag = 0 };
        }
    }

    pub unsafe fn close_map(&mut self) {
        if !self.ptr.is_null() {
            if UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.ptr as _,
            })
            .is_err()
            {
                agent_log!("Failed to unmap memory map.");
            }
            self.ptr = null_mut();
        }

        if !self.hmap.is_invalid() {
            if CloseHandle(self.hmap).is_err() {
                agent_log!("Failed to close memory map handle.");
            }
            self.hmap = HANDLE::default();
        }

        if !self.frame_event.is_invalid() {
            let _ = CloseHandle(self.frame_event);
            self.frame_event = HANDLE::default();
        }
    }

    pub fn frame_presented(&self) {
        if self.ptr.is_null() {
            return;
        }
        unsafe {
            let at = addr_of_mut!((*self.ptr).header.frame_serial);
            at.write_unaligned(at.read_unaligned().wrapping_add(1));
        }
        if !self.frame_event.is_invalid() {
            let _ = unsafe { SetEvent(self.frame_event) };
        }
    }

    pub fn image_ptr(&self) -> *mut u8 {
        unsafe { addr_of_mut!((*self.ptr).img).cast() }
    }

    pub fn overlay_ptr(&self, slot: usize) -> *mut u8 {
        unsafe { addr_of_mut!((*self.ptr).overlay[slot % OVERLAY_SLOTS]).cast() }
    }

    pub fn clear_overlay(&self) {
        if !self.ptr.is_null() {
            for slot in 0..OVERLAY_SLOTS {
                unsafe { write_bytes(self.overlay_ptr(slot), 0, IMAGE_DATA_SIZE) };
            }
        }
    }

    pub fn overlay_mode(&self) -> u8 {
        unsafe { (*self.ptr).header.overlay_mode }
    }

    pub fn overlay_size(&self, slot: usize) -> [i32; 2] {
        unsafe {
            let sizes = addr_of!((*self.ptr).header.overlay_sizes).cast::<[i32; 2]>();
            read_unaligned(sizes.add(slot % OVERLAY_SLOTS))
        }
    }

    pub fn overlay_serial(&self) -> u32 {
        unsafe { read_volatile(addr_of!((*self.ptr).header.overlay_serial)) }
    }

    pub fn overlay_writer(&self) -> u32 {
        unsafe { read_unaligned(addr_of!((*self.ptr).header.overlay_writer)) }
    }

    pub fn dev_options(&self) -> u32 {
        unsafe { read_unaligned(addr_of!((*self.ptr).header.dev_options)) }
    }

    pub fn toggle_dev_option(&self, option: u32) {
        let options = self.dev_options() ^ option;
        unsafe { write_unaligned(addr_of_mut!((*self.ptr).header.dev_options), options) };
    }

    pub fn capture_enabled(&self) -> bool {
        unsafe { (*self.ptr).header.capture_enabled != 0 }
    }

    pub fn set_offsets_found(&self, found: bool) {
        let state = if found {
            offsets_state::FOUND
        } else {
            offsets_state::NOT_FOUND
        };
        unsafe { (*self.ptr).header.offsets_state = state };
    }

    pub fn get_mouse_position(&self) -> (i32, i32) {
        unsafe { ((*self.ptr).header.mouse_x, (*self.ptr).header.mouse_y) }
    }

    pub fn set_mouse_position(&self, x: i32, y: i32) {
        unsafe {
            let header = &mut (*self.ptr).header;
            header.mouse_x = x;
            header.mouse_y = y;
        }
    }

    pub fn set_viewport(
        &self,
        offset_x: i32,
        offset_y: i32,
        width: i32,
        height: i32,
        window_height: i32,
    ) {
        unsafe {
            let header = &mut (*self.ptr).header;
            header.width = width;
            header.height = height;
            header.offset_x = offset_x;
            header.offset_y = offset_y;
            header.window_height = window_height;
        }
    }
}

pub static MEMORY_MANAGER: OnceLock<Mutex<MemoryManager>> = OnceLock::new();

pub fn memory_manager() -> MutexGuard<'static, MemoryManager> {
    MEMORY_MANAGER
        .get()
        .expect("Memory manager is not initialized!")
        .lock()
        .unwrap()
}

pub fn try_memory_manager() -> Option<MutexGuard<'static, MemoryManager>> {
    Some(
        MEMORY_MANAGER
            .get()?
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
    )
}
