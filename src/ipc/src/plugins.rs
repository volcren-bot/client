use alloc::{format, string::String};
use core::{
    ptr::{addr_of, addr_of_mut},
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
};

use crate::{block::Block, ring, Mapped, PROTOCOL_VERSION};

pub fn mapping_name(pid: u32) -> String {
    format!("AGENT_PLUGINS_{pid}_{PROTOCOL_VERSION}")
}

pub fn wake_event_name(pid: u32) -> String {
    format!("AGENT_PLUGINS_WAKE_{pid}_{PROTOCOL_VERSION}")
}

pub const MAX_PLUGINS: usize = 8;
pub const MAX_TEXT: usize = 64;
const PRESS_SLOTS: usize = 128;
const BLOCK_BYTES: usize = 1 << 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub generation: u32,
    pub plugin: u32,
}

impl Shown {
    fn pack(shown: Option<Self>) -> u64 {
        shown.map_or(0, |shown| {
            u64::from(shown.generation) << 32 | u64::from(shown.plugin + 1)
        })
    }

    fn unpack(packed: u64) -> Option<Self> {
        Some(Self {
            generation: (packed >> 32) as u32,
            plugin: (packed as u32).checked_sub(1)?,
        })
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    len: u32,
    bytes: [u8; MAX_TEXT],
}

impl Default for Text {
    fn default() -> Self {
        Self {
            len: 0,
            bytes: [0; MAX_TEXT],
        }
    }
}

impl Text {
    pub fn new(text: &str) -> Self {
        let mut made = Self::default();
        for (byte, letter) in made.bytes.iter_mut().zip(text.bytes()) {
            *byte = letter;
            made.len += 1;
        }
        made
    }

    pub fn read(&self) -> String {
        let len = (self.len as usize).min(MAX_TEXT);
        String::from_utf8_lossy(&self.bytes[..len]).into_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
    pub shown: Shown,
    pub drawing: u32,
    pub item: u32,
    pub value: i32,
    pub text: Text,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Body {
    shown: u64,
    drawing: u32,
    item: u32,
    value: i32,
    text: Text,
}

type Slot = ring::Slot<Body>;

pub type Bytes = Block<BLOCK_BYTES>;

#[repr(C)]
pub struct Plugins {
    agent: AtomicU32,
    host: AtomicU32,
    reloads: AtomicU32,
    shown: AtomicU64,
    presses: ring::Header,
    slots: [Slot; PRESS_SLOTS],
    listing: Bytes,
    drawing: Bytes,
    request: Bytes,
    answer: Bytes,
    run_loot: Bytes,
    account_asked: Bytes,
    account_page: Bytes,
}

pub const SIZE: usize = size_of::<Plugins>();

impl ring::Log for Plugins {
    type Body = Body;
    type Entry = Option<Press>;

    unsafe fn ring(log: *mut Self) -> (*mut ring::Header, *mut [Slot]) {
        (addr_of_mut!((*log).presses), addr_of_mut!((*log).slots))
    }

    fn entry(_sequence: u64, body: &Body) -> Option<Press> {
        Some(Press {
            shown: Shown::unpack(body.shown)?,
            drawing: body.drawing,
            item: body.item,
            value: body.value,
            text: body.text,
        })
    }
}

impl<'a> Mapped<'a, Plugins> {
    fn agent(self) -> &'a AtomicU32 {
        unsafe { &*addr_of!((*self.as_ptr()).agent) }
    }

    fn host_field(self) -> &'a AtomicU32 {
        unsafe { &*addr_of!((*self.as_ptr()).host) }
    }

    fn reloads_field(self) -> &'a AtomicU32 {
        unsafe { &*addr_of!((*self.as_ptr()).reloads) }
    }

    fn shown_field(self) -> &'a AtomicU64 {
        unsafe { &*addr_of!((*self.as_ptr()).shown) }
    }

    pub fn start(self) {
        self.host_field().store(0, Ordering::Release);
        self.show(None);
        self.init();
        self.agent().store(1, Ordering::Release);
    }

    pub fn stop(self) {
        self.agent().store(0, Ordering::Release);
    }

    pub fn agent_loaded(self) -> bool {
        self.agent().load(Ordering::Acquire) != 0
    }

    pub fn host(self) -> u32 {
        self.host_field().load(Ordering::Acquire)
    }

    pub fn claim(self, host: u32) {
        self.host_field().store(host, Ordering::Release);
    }

    pub fn reload(self) {
        self.reloads_field().fetch_add(1, Ordering::AcqRel);
    }

    pub fn reloads(self) -> u32 {
        self.reloads_field().load(Ordering::Acquire)
    }

    pub fn show(self, shown: Option<Shown>) {
        self.shown_field()
            .store(Shown::pack(shown), Ordering::Release);
    }

    pub fn shown(self) -> Option<Shown> {
        Shown::unpack(self.shown_field().load(Ordering::Acquire))
    }

    pub fn press(self, press: Press) {
        self.push_body(Body {
            shown: Shown::pack(Some(press.shown)),
            drawing: press.drawing,
            item: press.item,
            value: press.value,
            text: press.text,
        });
    }

    pub fn pressed(self) -> u64 {
        self.written()
    }

    pub fn presses(self, since: u64) -> ring::Page<Option<Press>> {
        self.read_since(since, PRESS_SLOTS)
    }

    pub fn listing(self) -> Mapped<'a, Bytes> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).listing)) }
    }

    pub fn drawing(self) -> Mapped<'a, Bytes> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).drawing)) }
    }

    pub fn request(self) -> Mapped<'a, Bytes> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).request)) }
    }

    pub fn answer(self) -> Mapped<'a, Bytes> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).answer)) }
    }

    pub fn run_loot(self) -> Mapped<'a, Bytes> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).run_loot)) }
    }

    pub fn account_asked(self) -> Mapped<'a, Bytes> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).account_asked)) }
    }

    pub fn account_page(self) -> Mapped<'a, Bytes> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).account_page)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::Zeroed;

    #[test]
    fn presses_arrive_in_order_with_what_was_shown() {
        let memory = Zeroed::<Plugins>::new();
        let plugins = memory.mapped();
        plugins.start();
        let press = |value| Press {
            shown: Shown {
                generation: 9,
                plugin: 0,
            },
            drawing: 4,
            item: 2,
            value,
            text: Text::new("ore"),
        };
        let since = plugins.pressed();
        plugins.press(press(-1));
        plugins.press(press(7));
        let page = plugins.presses(since);
        assert_eq!(page.entries, [Some(press(-1)), Some(press(7))]);
        assert!(plugins.presses(page.next).entries.is_empty());
        assert_eq!(press(0).text.read(), "ore");
        assert_eq!(Text::new(&"x".repeat(200)).read(), "x".repeat(MAX_TEXT));
    }

    #[test]
    fn a_new_agent_starts_without_a_host_or_an_open_plugin() {
        let memory = Zeroed::<Plugins>::new();
        let plugins = memory.mapped();
        let shown = Shown {
            generation: u32::MAX,
            plugin: 7,
        };
        plugins.claim(12);
        plugins.show(Some(shown));
        assert_eq!((plugins.host(), plugins.shown()), (12, Some(shown)));
        plugins.start();
        assert!(plugins.agent_loaded());
        assert_eq!((plugins.host(), plugins.shown()), (0, None));
        plugins.stop();
        assert!(!plugins.agent_loaded());
    }

    #[test]
    fn slot_bytes() {
        let memory = Zeroed::<Plugins>::new();
        let plugins = memory.mapped();
        plugins.start();
        plugins.press(Press {
            shown: Shown {
                generation: 11,
                plugin: 2,
            },
            drawing: 12,
            item: 13,
            value: 14,
            text: Text::new("ore"),
        });
        let slot = memory.bytes::<96>(40);
        assert_eq!((size_of::<Slot>(), align_of::<Slot>()), (96, 8));
        assert_eq!(memory.bytes(24), [128, 0, 0, 0, 96, 0, 0, 0]);
        assert_eq!(memory.bytes(32), 1u64.to_le_bytes());
        assert_eq!(slot[..8], 1u64.to_le_bytes());
        assert_eq!(
            slot[8..16],
            Shown::pack(Some(Shown {
                generation: 11,
                plugin: 2
            }))
            .to_le_bytes()
        );
        assert_eq!(slot[16..20], 12u32.to_le_bytes());
        assert_eq!(slot[20..24], 13u32.to_le_bytes());
        assert_eq!(slot[24..28], 14i32.to_le_bytes());
        assert_eq!(slot[28..32], 3u32.to_le_bytes());
        assert_eq!(slot[32..35], *b"ore");
        assert_eq!(slot[35..96], [0; 61]);
        assert_eq!(core::mem::offset_of!(Plugins, shown), 16);
        assert_eq!(core::mem::offset_of!(Plugins, slots), 40);
        assert_eq!(core::mem::offset_of!(Plugins, listing), 40 + 128 * 96);
    }
}
