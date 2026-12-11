use std::{
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};

use ipc::read::Memory;

use windows::Win32::{
    Foundation::HWND,
    System::{
        LibraryLoader::GetModuleHandleW,
        Memory::{VirtualProtect, PAGE_PROTECTION_FLAGS, PAGE_READWRITE},
    },
};

use super::own::OwnMemory;

type GetFocus = unsafe extern "system" fn() -> HWND;

static SLOT: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn focused() -> HWND {
    let window = super::hooks::hooked_window();
    if window != 0 {
        return HWND(window as *mut c_void);
    }
    match ORIGINAL.load(Ordering::SeqCst) {
        0 => HWND(std::ptr::null_mut()),
        original => unsafe { std::mem::transmute::<usize, GetFocus>(original)() },
    }
}

fn name_is(at: u64, name: &str, same: fn(&[u8], &[u8]) -> bool) -> bool {
    let mut bytes = vec![0u8; name.len() + 1];
    OwnMemory.read(at, &mut bytes)
        && bytes[name.len()] == 0
        && same(&bytes[..name.len()], name.as_bytes())
}

fn import_slot(dll: &str, function: &str) -> Option<usize> {
    let memory = OwnMemory;
    let base = unsafe { GetModuleHandleW(None) }.ok()?.0 as u64;
    let read32 = |at: u64| memory.i32(at).map(|value| value as u32 as u64);
    let nt = base + read32(base + 0x3c)?;
    let imports = read32(nt + 0x18 + 112 + 8)?;
    if imports == 0 {
        return None;
    }
    let mut descriptor = base + imports;
    loop {
        let names = read32(descriptor)?;
        let name = read32(descriptor + 12)?;
        let slots = read32(descriptor + 16)?;
        if name == 0 {
            return None;
        }
        if names != 0 && name_is(base + name, dll, <[u8]>::eq_ignore_ascii_case) {
            let mut i = 0;
            loop {
                let thunk = memory.u64(base + names + i * 8)?;
                if thunk == 0 {
                    break;
                }
                if thunk >> 63 == 0 && name_is(base + thunk + 2, function, |a, b| a == b) {
                    return Some((base + slots + i * 8) as usize);
                }
                i += 1;
            }
        }
        descriptor += 20;
    }
}

unsafe fn write_slot(slot: usize, value: usize) -> bool {
    unsafe {
        let mut old = PAGE_PROTECTION_FLAGS(0);
        if VirtualProtect(slot as *const c_void, 8, PAGE_READWRITE, &mut old).is_err() {
            return false;
        }
        (slot as *mut usize).write_volatile(value);
        let mut ignored = PAGE_PROTECTION_FLAGS(0);
        let _ = VirtualProtect(slot as *const c_void, 8, old, &mut ignored);
        true
    }
}

pub fn hook() {
    if SLOT.load(Ordering::SeqCst) != 0 {
        return;
    }
    let Some(slot) = import_slot("USER32.dll", "GetFocus") else {
        agent_log!("GetFocus import not found, keys need the client focused.");
        return;
    };
    unsafe {
        let original = (slot as *const usize).read_volatile();
        ORIGINAL.store(original, Ordering::SeqCst);
        if write_slot(slot, focused as *const () as usize) {
            SLOT.store(slot, Ordering::SeqCst);
            agent_log!("GetFocus import hooked.");
        }
    }
}

pub fn is_hooked() -> bool {
    match SLOT.load(Ordering::SeqCst) {
        0 => false,
        slot => unsafe { (slot as *const usize).read_volatile() == focused as *const () as usize },
    }
}

pub fn unhook() {
    let slot = SLOT.swap(0, Ordering::SeqCst);
    if slot != 0 {
        unsafe {
            write_slot(slot, ORIGINAL.load(Ordering::SeqCst));
        }
    }
}
