use crate::{ring, Mapped};
use alloc::{format, string::String, vec::Vec};
use core::ptr::addr_of_mut;

pub fn varc_log_memory_name(pid: u32) -> String {
    format!("AGENT_VARCS_{pid}")
}

const SLOT_COUNT: usize = 4096;

pub const TEXT_SIZE: usize = 60;

pub mod kind {
    pub const INT: u8 = 1;
    pub const STRING: u8 = 2;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Body {
    time_ms: u64,
    index: i32,
    old_int: i32,
    new_int: i32,
    kind: u8,
    old_known: u8,
    new_stored: u8,
    old_stored: u8,
    new_length: u32,
    old_length: u32,
    new_text: [u8; TEXT_SIZE],
    old_text: [u8; TEXT_SIZE],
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
    pub time_ms: u64,
    pub index: i32,
    pub kind: u8,
    pub old_known: bool,
    pub old_int: i32,
    pub new_int: i32,
    pub old_length: u32,
    pub new_length: u32,
    pub old_text: Vec<u8>,
    pub new_text: Vec<u8>,
}

pub struct Change<'a> {
    pub index: i32,
    pub kind: u8,
    pub old_known: bool,
    pub old_int: i32,
    pub new_int: i32,
    pub old_text: &'a [u8],
    pub old_length: u32,
    pub new_text: &'a [u8],
    pub new_length: u32,
}

impl ring::Log for Log {
    type Body = Body;
    type Entry = Entry;

    unsafe fn ring(log: *mut Self) -> (*mut ring::Header, *mut [Slot]) {
        (addr_of_mut!((*log).header), addr_of_mut!((*log).entries))
    }

    fn entry(sequence: u64, body: &Body) -> Entry {
        Entry {
            sequence,
            time_ms: body.time_ms,
            index: body.index,
            kind: body.kind,
            old_known: body.old_known != 0,
            old_int: body.old_int,
            new_int: body.new_int,
            old_length: body.old_length,
            new_length: body.new_length,
            old_text: ring::stored(&body.old_text, body.old_stored),
            new_text: ring::stored(&body.new_text, body.new_stored),
        }
    }
}

impl Mapped<'_, Log> {
    pub fn push(self, time_ms: u64, change: &Change) {
        let (old_text, old_stored) = ring::prefix(change.old_text);
        let (new_text, new_stored) = ring::prefix(change.new_text);
        self.push_body(Body {
            time_ms,
            index: change.index,
            old_int: change.old_int,
            new_int: change.new_int,
            kind: change.kind,
            old_known: change.old_known as u8,
            new_stored,
            old_stored,
            new_length: change.new_length,
            old_length: change.old_length,
            new_text,
            old_text,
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

    fn int(index: i32, old: i32, new: i32) -> Change<'static> {
        Change {
            index,
            kind: kind::INT,
            old_known: true,
            old_int: old,
            new_int: new,
            old_text: &[],
            old_length: 0,
            new_text: &[],
            new_length: 0,
        }
    }

    fn string<'a>(index: i32, old: &'a [u8], new: &'a [u8]) -> Change<'a> {
        Change {
            index,
            kind: kind::STRING,
            old_known: true,
            old_int: 0,
            new_int: 0,
            old_text: old,
            old_length: old.len() as u32,
            new_text: new,
            new_length: new.len() as u32,
        }
    }

    #[test]
    fn layout() {
        assert_eq!(size_of::<Slot>(), 160);
        assert_eq!(core::mem::offset_of!(Log, entries), 64);
        assert_eq!(size_of::<Log>(), 64 + SLOT_COUNT * 160);
    }

    #[test]
    fn reads_what_was_pushed_in_order() {
        let memory = memory();
        let log = memory.mapped();
        assert!(log.is_compatible());
        log.push(10, &int(5, 0, 7));
        log.push(
            11,
            &Change {
                old_known: false,
                ..string(6, &[], b"hello")
            },
        );
        let page = log.read_since(0, 10);
        assert_eq!((page.next, page.dropped), (2, 0));
        let first = &page.entries[0];
        assert_eq!(
            (
                first.sequence,
                first.time_ms,
                first.index,
                first.kind,
                first.old_known,
                first.old_int,
                first.new_int
            ),
            (0, 10, 5, kind::INT, true, 0, 7)
        );
        let second = &page.entries[1];
        assert_eq!(
            (
                second.kind,
                second.old_known,
                second.new_text.as_slice(),
                second.new_length
            ),
            (kind::STRING, false, b"hello".as_slice(), 5)
        );

        log.push(12, &int(5, 7, 8));
        let page = log.read_since(page.next, 10);
        assert_eq!(
            (page.entries.len(), page.entries[0].sequence, page.next),
            (1, 2, 3)
        );
    }

    #[test]
    fn keeps_the_start_of_a_long_string_but_its_whole_length() {
        let memory = memory();
        let log = memory.mapped();
        let text = [b'x'; 200];
        log.push(0, &string(1, b"old", &text));
        let entry = &log.read_since(0, 1).entries[0];
        assert_eq!(
            (
                entry.new_length,
                entry.new_text.len(),
                entry.old_text.as_slice()
            ),
            (200, TEXT_SIZE, b"old".as_slice())
        );
    }

    #[test]
    fn slot_bytes() {
        let memory = memory();
        memory.mapped().push(
            0x0102_0304_0506_0708,
            &Change {
                index: 11,
                kind: kind::STRING,
                old_known: true,
                old_int: 12,
                new_int: 13,
                old_text: b"old",
                old_length: 14,
                new_text: b"newer",
                new_length: 15,
            },
        );
        let slot = memory.bytes::<160>(64);
        assert_eq!(align_of::<Slot>(), 8);
        assert_eq!(memory.bytes(0), [0, 16, 0, 0, 160, 0, 0, 0]);
        assert_eq!(memory.bytes(8), 1u64.to_le_bytes());
        assert_eq!(slot[..8], 1u64.to_le_bytes());
        assert_eq!(slot[8..16], 0x0102_0304_0506_0708u64.to_le_bytes());
        assert_eq!(slot[16..20], 11i32.to_le_bytes());
        assert_eq!(slot[20..24], 12i32.to_le_bytes());
        assert_eq!(slot[24..28], 13i32.to_le_bytes());
        assert_eq!(slot[28..32], [kind::STRING, 1, 5, 3]);
        assert_eq!(slot[32..36], 15u32.to_le_bytes());
        assert_eq!(slot[36..40], 14u32.to_le_bytes());
        assert_eq!(slot[40..45], *b"newer");
        assert_eq!(slot[45..100], [0; 55]);
        assert_eq!(slot[100..103], *b"old");
        assert_eq!(slot[103..160], [0; 57]);
    }
}
