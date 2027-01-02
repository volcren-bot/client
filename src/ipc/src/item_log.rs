use crate::{ring, Mapped};
use alloc::{format, string::String};
use core::{ptr::addr_of_mut, sync::atomic::AtomicU32};

pub fn item_log_memory_name(pid: u32) -> String {
    format!("AGENT_ITEMS_{pid}")
}

pub fn item_wake_event_name(pid: u32, slot: u32) -> String {
    format!("AGENT_ITEMS_WAKE_{pid}_{slot}")
}

const SLOT_COUNT: usize = 8192;

pub const NO_TICK: i32 = -1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Body {
    time_ms: u64,
    tick: i32,
    container: i32,
    slot: i32,
    old_item: i32,
    old_quantity: i32,
    new_item: i32,
    new_quantity: i32,
    old_known: u8,
}

type Slot = ring::Slot<Body>;

#[repr(C)]
pub struct Log {
    header: ring::Header,
    subscribers: AtomicU32,
    reserved: [u8; 44],
    entries: [Slot; SLOT_COUNT],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub tick: i32,
    pub container: i32,
    pub slot: i32,
    pub old_known: bool,
    pub old_item: i32,
    pub old_quantity: i32,
    pub new_item: i32,
    pub new_quantity: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub sequence: u64,
    pub time_ms: u64,
    pub change: Change,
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
            time_ms: body.time_ms,
            change: Change {
                tick: body.tick,
                container: body.container,
                slot: body.slot,
                old_known: body.old_known != 0,
                old_item: body.old_item,
                old_quantity: body.old_quantity,
                new_item: body.new_item,
                new_quantity: body.new_quantity,
            },
        }
    }
}

impl ring::Subscribed for Log {
    unsafe fn subscriber_bits<'a>(log: *mut Self) -> &'a AtomicU32 {
        &(*log).subscribers
    }
}

impl Mapped<'_, Log> {
    pub fn push(self, time_ms: u64, change: &Change) {
        self.push_body(Body {
            time_ms,
            tick: change.tick,
            container: change.container,
            slot: change.slot,
            old_item: change.old_item,
            old_quantity: change.old_quantity,
            new_item: change.new_item,
            new_quantity: change.new_quantity,
            old_known: change.old_known as u8,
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

    fn change(slot: i32, new_item: i32) -> Change {
        Change {
            tick: 100,
            container: 93,
            slot,
            old_known: true,
            old_item: -1,
            old_quantity: 0,
            new_item,
            new_quantity: 1,
        }
    }

    #[test]
    fn layout() {
        assert_eq!(size_of::<Slot>(), 48);
        assert_eq!(core::mem::offset_of!(Log, entries), 64);
        assert_eq!(size_of::<Log>(), 64 + SLOT_COUNT * 48);
    }

    #[test]
    fn reads_what_was_pushed_in_order() {
        let memory = memory();
        let log = memory.mapped();
        assert!(log.is_compatible());
        log.push(10, &change(0, 995));
        log.push(
            11,
            &Change {
                old_known: false,
                ..change(1, 1511)
            },
        );
        let page = log.read_since(0, 10);
        assert_eq!((page.next, page.dropped), (2, 0));
        assert_eq!(
            page.entries[0],
            Entry {
                sequence: 0,
                time_ms: 10,
                change: change(0, 995)
            }
        );
        assert!(!page.entries[1].change.old_known);
        assert_eq!(log.written(), 2);

        log.push(12, &change(2, 590));
        let page = log.read_since(page.next, 10);
        assert_eq!(
            (page.entries.len(), page.entries[0].sequence, page.next),
            (1, 2, 3)
        );
    }

    #[test]
    fn slot_bytes() {
        let memory = memory();
        memory.mapped().push(
            0x0102_0304_0506_0708,
            &Change {
                tick: 11,
                container: 12,
                slot: 13,
                old_known: true,
                old_item: 14,
                old_quantity: 15,
                new_item: 16,
                new_quantity: 17,
            },
        );
        let slot = memory.bytes::<48>(64);
        assert_eq!(align_of::<Slot>(), 8);
        assert_eq!(memory.bytes(0), [0, 32, 0, 0, 48, 0, 0, 0]);
        assert_eq!(memory.bytes(8), 1u64.to_le_bytes());
        assert_eq!(slot[..8], 1u64.to_le_bytes());
        assert_eq!(slot[8..16], 0x0102_0304_0506_0708u64.to_le_bytes());
        for (at, value) in (16..44).step_by(4).zip(11i32..) {
            assert_eq!(slot[at..at + 4], value.to_le_bytes());
        }
        assert_eq!(slot[44], 1);
        assert_eq!(core::mem::offset_of!(Log, subscribers), 16);
    }
}
