use crate::{
    ring::{self, SUBSCRIBER_SLOTS},
    Mapped,
};
use alloc::{format, string::String, vec::Vec};
use core::{
    ptr::addr_of_mut,
    sync::atomic::{AtomicI32, AtomicU32, Ordering},
};

pub fn script_runs_memory_name(pid: u32) -> String {
    format!("AGENT_SCRIPTS_{pid}")
}

pub fn script_wake_event_name(pid: u32, slot: u32) -> String {
    format!("AGENT_SCRIPTS_WAKE_{pid}_{slot}")
}

pub const SLOT_COUNT: usize = 32768;

pub const ARG_COUNT: usize = 16;

pub const FILTER_IDS: usize = 16;

pub type Filter = [i32; FILTER_IDS];

const NO_ID: i32 = -1;

pub mod phase {
    pub const START: u8 = 0;
    pub const END: u8 = 1;
}

pub mod arg_kind {
    pub const INT: u8 = 1;
    pub const STRING: u8 = 2;
    pub const OTHER: u8 = 0;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Body {
    time_us: u64,
    event_type: i32,
    tick: i32,
    arg_count: u16,
    depth: u8,
    stored: u8,
    phase: u8,
    kinds: [u8; ARG_COUNT],
    values: [i32; ARG_COUNT],
}

type Slot = ring::Slot<Body>;

#[repr(C)]
pub struct Log {
    header: ring::Header,
    subscribers: AtomicU32,
    reserved: [u8; 44],
    entries: [Slot; SLOT_COUNT],
    filters: [[AtomicI32; FILTER_IDS]; SUBSCRIBER_SLOTS as usize],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub sequence: u64,
    pub time_us: u64,
    pub event_type: i32,
    pub tick: Option<i32>,
    pub phase: u8,
    pub arg_count: u16,
    pub depth: u8,
    pub args: Vec<(u8, i32)>,
}

pub fn filter(ids: &[i32]) -> Option<Filter> {
    if ids.len() > FILTER_IDS || ids.iter().any(|&id| id < 0) {
        return None;
    }
    let mut filter = [NO_ID; FILTER_IDS];
    filter[..ids.len()].copy_from_slice(ids);
    Some(filter)
}

pub fn filter_has(filter: &Filter, id: i32) -> bool {
    id >= 0 && filter.contains(&id)
}

pub struct Run<'a> {
    pub phase: u8,
    pub event_type: i32,
    pub tick: Option<i32>,
    pub depth: u8,
    pub arg_count: u16,
    pub args: &'a [(u8, i32)],
}

impl ring::Log for Log {
    type Body = Body;
    type Entry = Entry;

    unsafe fn ring(log: *mut Self) -> (*mut ring::Header, *mut [Slot]) {
        (addr_of_mut!((*log).header), addr_of_mut!((*log).entries))
    }

    fn entry(sequence: u64, body: &Body) -> Entry {
        let stored = (body.stored as usize).min(ARG_COUNT);
        Entry {
            sequence,
            time_us: body.time_us,
            event_type: body.event_type,
            tick: Some(body.tick).filter(|&tick| tick >= 0),
            phase: body.phase,
            arg_count: body.arg_count,
            depth: body.depth,
            args: body.kinds[..stored]
                .iter()
                .copied()
                .zip(body.values)
                .collect(),
        }
    }
}

impl ring::Subscribed for Log {
    unsafe fn subscriber_bits<'a>(log: *mut Self) -> &'a AtomicU32 {
        &(*log).subscribers
    }

    fn clear_filter(log: Mapped<'_, Self>, slot: u32) {
        log.set_filter(slot, &[NO_ID; FILTER_IDS]);
    }
}

impl<'a> Mapped<'a, Log> {
    fn filter_words(self, slot: usize) -> &'a [AtomicI32; FILTER_IDS] {
        unsafe { &(*self.as_ptr()).filters[slot] }
    }

    pub fn subscribers_for(self, id: i32) -> u32 {
        if id < 0 {
            return 0;
        }
        self.subscribers_where(|slot| {
            self.filter_words(slot)
                .iter()
                .any(|wanted| wanted.load(Ordering::Acquire) == id)
        })
    }

    pub fn set_filter(self, slot: u32, filter: &Filter) {
        for (word, &id) in self.filter_words(slot as usize).iter().zip(filter) {
            word.store(id, Ordering::Release);
        }
    }

    pub fn push(self, time_us: u64, run: &Run) {
        let stored = run.args.len().min(ARG_COUNT);
        let mut kinds = [0; ARG_COUNT];
        let mut values = [0; ARG_COUNT];
        for (i, &(kind, value)) in run.args[..stored].iter().enumerate() {
            kinds[i] = kind;
            values[i] = value;
        }
        self.push_body(Body {
            time_us,
            event_type: run.event_type,
            tick: run.tick.unwrap_or(-1),
            arg_count: run.arg_count,
            depth: run.depth,
            stored: stored as u8,
            phase: run.phase,
            kinds,
            values,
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

    fn run<'a>(
        phase: u8,
        event_type: i32,
        depth: u8,
        arg_count: u16,
        args: &'a [(u8, i32)],
    ) -> Run<'a> {
        Run {
            phase,
            event_type,
            tick: Some(100),
            depth,
            arg_count,
            args,
        }
    }

    #[test]
    fn layout() {
        assert_eq!(size_of::<Slot>(), 112);
        assert_eq!(core::mem::offset_of!(Log, entries), 64);
        assert_eq!(
            size_of::<Log>(),
            64 + SLOT_COUNT * 112 + SUBSCRIBER_SLOTS as usize * FILTER_IDS * 4
        );
    }

    #[test]
    fn reads_what_was_pushed_in_order() {
        let memory = memory();
        let log = memory.mapped();
        assert!(log.is_compatible());
        log.push(
            10,
            &run(
                phase::START,
                76,
                0,
                3,
                &[
                    (arg_kind::INT, 6697),
                    (arg_kind::STRING, 0),
                    (arg_kind::INT, -1),
                ],
            ),
        );
        log.push(25, &run(phase::END, 76, 0, 3, &[(arg_kind::INT, 6697)]));
        let page = log.read_since(0, 10);
        assert_eq!((page.next, page.dropped), (2, 0));
        assert_eq!(
            page.entries[0],
            Entry {
                sequence: 0,
                time_us: 10,
                event_type: 76,
                tick: Some(100),
                phase: phase::START,
                arg_count: 3,
                depth: 0,
                args: alloc::vec![(1, 6697), (2, 0), (1, -1)]
            }
        );
        assert_eq!(
            (
                page.entries[1].phase,
                page.entries[1].time_us,
                page.entries[1].args.len()
            ),
            (phase::END, 25, 1)
        );

        log.push(
            30,
            &Run {
                tick: None,
                ..run(phase::START, 12, 1, 1, &[(arg_kind::INT, 5)])
            },
        );
        let page = log.read_since(page.next, 10);
        assert_eq!(
            (
                page.entries.len(),
                page.entries[0].sequence,
                page.entries[0].tick,
                page.entries[0].depth,
                page.next
            ),
            (1, 2, None, 1, 3)
        );
    }

    #[test]
    fn keeps_only_the_first_arguments_but_the_whole_count() {
        let memory = memory();
        let log = memory.mapped();
        let args: Vec<(u8, i32)> = (0..20).map(|i| (arg_kind::INT, i)).collect();
        log.push(0, &run(phase::START, 76, 0, 20, &args));
        let entry = &log.read_since(0, 1).entries[0];
        assert_eq!(entry.arg_count, 20);
        assert_eq!(entry.args, args[..ARG_COUNT]);
    }

    #[test]
    fn subscribers_are_woken_only_for_their_script_ids() {
        let memory = memory();
        let log = memory.mapped();
        assert_eq!(log.subscribers_for(5980), 0);
        let first = log.subscribe(|_| true).unwrap();
        let second = log.subscribe(|_| true).unwrap();
        assert_eq!(log.subscribers_for(5980), 0);
        log.set_filter(first, &filter(&[5980, 6697]).unwrap());
        log.set_filter(second, &filter(&[6697]).unwrap());
        assert_eq!(log.subscribers_for(5980), 1 << first);
        assert_eq!(log.subscribers_for(6697), (1 << first) | (1 << second));
        assert_eq!(log.subscribers_for(-1), 0);
        log.unsubscribe(first);
        assert_eq!(log.subscribers_for(5980), 0);
        assert!(filter(&[-3]).is_none());
        assert!(filter(&[1; FILTER_IDS + 1]).is_none());
        assert!(filter_has(&filter(&[7]).unwrap(), 7));
        assert!(!filter_has(&filter(&[]).unwrap(), -1));
    }

    #[test]
    fn slot_bytes() {
        let memory = memory();
        let log = memory.mapped();
        let args: [(u8, i32); ARG_COUNT] = core::array::from_fn(|i| (i as u8 + 1, i as i32 + 100));
        log.push(
            0x0102_0304_0506_0708,
            &run(phase::END, 76, 7, 0x1122, &args),
        );
        let slot = memory.bytes::<112>(64);
        assert_eq!(align_of::<Slot>(), 8);
        assert_eq!(memory.bytes(0), [0, 128, 0, 0, 112, 0, 0, 0]);
        assert_eq!(memory.bytes(8), 1u64.to_le_bytes());
        assert_eq!(slot[..8], 1u64.to_le_bytes());
        assert_eq!(slot[8..16], 0x0102_0304_0506_0708u64.to_le_bytes());
        assert_eq!(slot[16..20], 76i32.to_le_bytes());
        assert_eq!(slot[20..24], 100i32.to_le_bytes());
        assert_eq!(slot[24..26], 0x1122u16.to_le_bytes());
        assert_eq!(slot[26..29], [7, ARG_COUNT as u8, phase::END]);
        for (i, (kind, value)) in args.into_iter().enumerate() {
            assert_eq!(slot[29 + i], kind);
            assert_eq!(slot[48 + i * 4..52 + i * 4], value.to_le_bytes());
        }
        assert_eq!(core::mem::offset_of!(Log, subscribers), 16);
        assert_eq!(core::mem::offset_of!(Log, filters), 64 + SLOT_COUNT * 112);

        log.push(
            0,
            &Run {
                tick: None,
                ..run(phase::START, 76, 0, 0, &[])
            },
        );
        assert_eq!(memory.bytes(64 + 112 + 20), (-1i32).to_le_bytes());
    }
}
