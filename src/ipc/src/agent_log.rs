use crate::{ring, Mapped};
use alloc::{format, string::String, vec::Vec};
use core::ptr::addr_of_mut;

pub fn agent_log_memory_name(pid: u32) -> String {
    format!("AGENT_LOG_{pid}")
}

const SLOT_COUNT: usize = 2048;

pub const TEXT_SIZE: usize = 240;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Body {
    length: u32,
    stored: u8,
    text: [u8; TEXT_SIZE],
}

type Slot = ring::Slot<Body>;

#[repr(C)]
pub struct Log {
    header: ring::Header,
    reserved: [u8; 48],
    entries: [Slot; SLOT_COUNT],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub sequence: u64,
    pub length: u32,
    pub text: Vec<u8>,
}

pub type Page = ring::Page<Entry>;

impl ring::Log for Log {
    type Body = Body;
    type Entry = Entry;

    unsafe fn ring(log: *mut Self) -> (*mut ring::Header, *mut [Slot]) {
        (addr_of_mut!((*log).header), addr_of_mut!((*log).entries))
    }

    fn entry(sequence: u64, body: &Body) -> Entry {
        Entry {
            sequence,
            length: body.length,
            text: ring::stored(&body.text, body.stored),
        }
    }
}

impl Mapped<'_, Log> {
    pub fn push(self, text: &[u8]) {
        let (bytes, stored) = ring::prefix(text);
        self.push_body(Body {
            length: text.len() as u32,
            stored,
            text: bytes,
        });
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
        assert_eq!(size_of::<Log>(), 64 + SLOT_COUNT * 256);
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

    #[test]
    fn slot_bytes() {
        let memory = memory();
        memory.mapped().push(b"first");
        let slot = memory.bytes::<256>(64);
        assert_eq!(align_of::<Slot>(), 8);
        assert_eq!(memory.bytes(0), [0, 8, 0, 0, 0, 1, 0, 0]);
        assert_eq!(memory.bytes(8), 1u64.to_le_bytes());
        assert_eq!(slot[..8], 1u64.to_le_bytes());
        assert_eq!(slot[8..12], 5u32.to_le_bytes());
        assert_eq!(slot[12], 5);
        assert_eq!(slot[13..18], *b"first");
        assert_eq!(slot[18..253], [0; 235]);
    }
}
