use crate::{ring, Mapped};
use alloc::{format, string::String, vec::Vec};
use core::{
    ptr::{addr_of, addr_of_mut, read_volatile, write_volatile},
    sync::atomic::AtomicU64,
};

pub fn agent_log_memory_name(pid: u32) -> String {
    format!("AGENT_LOG_{pid}")
}

const SLOT_COUNT: usize = 2048;

pub const TEXT_SIZE: usize = 240;

#[repr(C)]
pub(crate) struct Slot {
    commit: AtomicU64,
    length: u32,
    stored: u8,
    text: [u8; TEXT_SIZE],
}

impl ring::Slot for Slot {
    unsafe fn commit<'a>(slot: *const Self) -> &'a AtomicU64 {
        &*addr_of!((*slot).commit)
    }
}

#[repr(C)]
pub struct Log {
    header: ring::Header,
    reserved: [u8; 48],
    entries: [Slot; SLOT_COUNT],
}

pub const LOG_SIZE: usize = size_of::<Log>();

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub sequence: u64,
    pub length: u32,
    pub text: Vec<u8>,
}

pub type Page = ring::Page<Entry>;

impl Mapped<'_, Log> {
    pub fn init(self) {
        unsafe { ring::Header::init::<Slot, SLOT_COUNT>(addr_of_mut!((*self.as_ptr()).header)) }
    }

    pub fn is_compatible(self) -> bool {
        unsafe {
            ring::Header::is_compatible::<Slot, SLOT_COUNT>(addr_of!((*self.as_ptr()).header))
        }
    }

    pub fn push(self, text: &[u8]) {
        let (bytes, stored) = ring::prefix::<TEXT_SIZE>(text);
        let log = self.as_ptr();
        unsafe {
            ring::push(&(*log).header, addr_of!((*log).entries), |slot| {
                write_volatile(addr_of_mut!((*slot).length), text.len() as u32);
                write_volatile(addr_of_mut!((*slot).text), bytes);
                write_volatile(addr_of_mut!((*slot).stored), stored);
            });
        }
    }

    pub fn read_since(self, since: u64, limit: usize) -> Page {
        let log = self.as_ptr();
        unsafe {
            ring::read_since(
                &(*log).header,
                addr_of!((*log).entries),
                since,
                limit,
                |at, slot| Entry {
                    sequence: at,
                    length: read_volatile(addr_of!((*slot).length)),
                    text: ring::read_prefix(
                        addr_of!((*slot).text),
                        read_volatile(addr_of!((*slot).stored)),
                    ),
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::Zeroed;

    fn memory() -> Zeroed<Log> {
        Zeroed::<Log>::init(|log| log.init())
    }

    #[test]
    fn layout() {
        assert_eq!(size_of::<Slot>(), 256);
        assert_eq!(core::mem::offset_of!(Log, entries), 64);
        assert_eq!(LOG_SIZE, 64 + SLOT_COUNT * 256);
    }

    #[test]
    fn reads_lines_in_order_and_keeps_the_start_of_a_long_one() {
        let memory = memory();
        let log = memory.mapped();
        assert!(log.is_compatible());
        log.push(b"first");
        log.push(&[b'x'; 300]);
        let page = log.read_since(0, 10);
        assert_eq!((page.next, page.dropped), (2, 0));
        assert_eq!(page.entries[0].text.as_slice(), b"first");
        assert_eq!(
            (page.entries[1].length, page.entries[1].text.len()),
            (300, TEXT_SIZE)
        );
    }
}
