use crate::Mapped;
use alloc::vec::Vec;
use core::{
    ptr::{addr_of, addr_of_mut, read_volatile, write_volatile},
    sync::atomic::{fence, AtomicU32, AtomicU64, Ordering},
};

pub(crate) const SUBSCRIBER_SLOTS: u32 = 32;

#[repr(C)]
pub struct Slot<B> {
    commit: AtomicU64,
    body: B,
}

#[repr(C)]
pub struct Header {
    slots: u32,
    slot_size: u32,
    written: AtomicU64,
}

impl Header {
    unsafe fn init<B>(this: *mut Self, slots: usize) {
        write_volatile(addr_of_mut!((*this).slots), slots as u32);
        write_volatile(addr_of_mut!((*this).slot_size), size_of::<Slot<B>>() as u32);
    }

    unsafe fn is_compatible<B>(this: *const Self, slots: usize) -> bool {
        read_volatile(addr_of!((*this).slots)) == slots as u32
            && read_volatile(addr_of!((*this).slot_size)) == size_of::<Slot<B>>() as u32
    }

    fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<E> {
    pub entries: Vec<E>,
    pub next: u64,
    pub dropped: u64,
}

impl<E> Default for Page<E> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            next: 0,
            dropped: 0,
        }
    }
}

pub(crate) fn prefix<const N: usize>(data: &[u8]) -> ([u8; N], u8) {
    const { assert!(N <= u8::MAX as usize) };
    let stored = data.len().min(N);
    let mut bytes = [0; N];
    bytes[..stored].copy_from_slice(&data[..stored]);
    (bytes, stored as u8)
}

pub(crate) fn stored<const N: usize>(bytes: &[u8; N], stored: u8) -> Vec<u8> {
    bytes[..(stored as usize).min(N)].to_vec()
}

unsafe fn push<B: Copy>(header: &Header, slots: *mut [Slot<B>], body: B) {
    let sequence = header.written.fetch_add(1, Ordering::AcqRel);
    let slot = slots.cast::<Slot<B>>().add(sequence as usize % slots.len());
    let commit = &*addr_of!((*slot).commit);

    commit.store(0, Ordering::Release);
    fence(Ordering::Release);
    write_volatile(addr_of_mut!((*slot).body), body);
    commit.store(sequence + 1, Ordering::Release);
}

unsafe fn read_since<B: Copy, E>(
    header: &Header,
    slots: *const [Slot<B>],
    since: u64,
    limit: usize,
    entry: impl Fn(u64, &B) -> E,
) -> Page<E> {
    let written = header.written();
    let mut at = if since > written { 0 } else { since };
    let mut page = Page::default();

    let oldest = written.saturating_sub(slots.len() as u64);
    if at < oldest {
        page.dropped += oldest - at;
        at = oldest;
    }
    page.entries
        .reserve_exact(limit.min((written - at) as usize));

    while at < written && page.entries.len() < limit {
        let slot = slots.cast::<Slot<B>>().add(at as usize % slots.len());
        let commit = &*addr_of!((*slot).commit);
        let before = commit.load(Ordering::Acquire);
        if before < at + 1 {
            break;
        }
        let body = (before == at + 1).then(|| read_volatile(addr_of!((*slot).body)));
        fence(Ordering::Acquire);
        match body {
            Some(body) if commit.load(Ordering::Acquire) == before => {
                page.entries.push(entry(at, &body))
            }
            _ => page.dropped += 1,
        }
        at += 1;
    }
    page.next = at;
    page
}

pub trait Log: Sized {
    type Body: Copy;
    type Entry;

    unsafe fn ring(log: *mut Self) -> (*mut Header, *mut [Slot<Self::Body>]);

    fn entry(sequence: u64, body: &Self::Body) -> Self::Entry;
}

pub trait Subscribed: Log {
    unsafe fn subscriber_bits<'a>(log: *mut Self) -> &'a AtomicU32;

    fn clear_filter(_log: Mapped<'_, Self>, _slot: u32) {}
}

impl<L: Log> Mapped<'_, L> {
    pub fn init(self) {
        unsafe {
            let (header, slots) = L::ring(self.as_ptr());
            Header::init::<L::Body>(header, slots.len());
        }
    }

    pub fn is_compatible(self) -> bool {
        unsafe {
            let (header, slots) = L::ring(self.as_ptr());
            Header::is_compatible::<L::Body>(header, slots.len())
        }
    }

    pub fn written(self) -> u64 {
        unsafe { (*L::ring(self.as_ptr()).0).written() }
    }

    pub(crate) fn push_body(self, body: L::Body) {
        unsafe {
            let (header, slots) = L::ring(self.as_ptr());
            push(&*header, slots, body);
        }
    }

    pub fn read_since(self, since: u64, limit: usize) -> Page<L::Entry> {
        unsafe {
            let (header, slots) = L::ring(self.as_ptr());
            read_since(&*header, slots, since, limit, L::entry)
        }
    }
}

impl<L: Subscribed> Mapped<'_, L> {
    pub fn subscribers(self) -> u32 {
        unsafe { L::subscriber_bits(self.as_ptr()) }.load(Ordering::Acquire)
    }

    pub(crate) fn subscribers_where(self, wants: impl Fn(usize) -> bool) -> u32 {
        let mut wanted = 0;
        let mut rest = self.subscribers();
        while rest != 0 {
            let slot = rest.trailing_zeros();
            rest &= rest - 1;
            if wants(slot as usize) {
                wanted |= 1 << slot;
            }
        }
        wanted
    }

    pub fn subscribe(self, mut create_event: impl FnMut(u32) -> bool) -> Option<u32> {
        let subscribers = unsafe { L::subscriber_bits(self.as_ptr()) };
        for slot in 0..SUBSCRIBER_SLOTS {
            let bit = 1u32 << slot;
            if subscribers.load(Ordering::Acquire) & bit != 0 || !create_event(slot) {
                continue;
            }
            L::clear_filter(self, slot);
            if subscribers.fetch_or(bit, Ordering::AcqRel) & bit == 0 {
                return Some(slot);
            }
        }
        None
    }

    pub fn unsubscribe(self, slot: u32) {
        unsafe { L::subscriber_bits(self.as_ptr()) }.fetch_and(!(1u32 << slot), Ordering::AcqRel);
    }
}

#[cfg(test)]
pub(crate) struct Zeroed<T>(pub *mut T);

#[cfg(test)]
impl<T> Zeroed<T> {
    pub(crate) fn new() -> Self {
        Self(unsafe { alloc::alloc::alloc_zeroed(alloc::alloc::Layout::new::<T>()) }.cast())
    }

    pub(crate) fn init(init: fn(crate::Mapped<'_, T>)) -> Self {
        let memory = Self::new();
        init(memory.mapped());
        memory
    }

    pub(crate) fn mapped(&self) -> crate::Mapped<'_, T> {
        unsafe { crate::Mapped::attach(core::ptr::NonNull::new(self.0).unwrap()) }
    }

    pub(crate) fn bytes<const N: usize>(&self, at: usize) -> [u8; N] {
        assert!(at + N <= size_of::<T>());
        unsafe {
            self.0
                .cast::<u8>()
                .add(at)
                .cast::<[u8; N]>()
                .read_volatile()
        }
    }
}

#[cfg(test)]
impl<T> Drop for Zeroed<T> {
    fn drop(&mut self) {
        unsafe { alloc::alloc::dealloc(self.0.cast(), alloc::alloc::Layout::new::<T>()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    const COUNT: usize = 8;

    struct Ring {
        header: Header,
        slots: Zeroed<[Slot<u64>; COUNT]>,
    }

    impl Ring {
        fn new() -> Self {
            Self {
                header: Header {
                    slots: 0,
                    slot_size: 0,
                    written: AtomicU64::new(0),
                },
                slots: Zeroed::new(),
            }
        }

        unsafe fn push(&self, value: u64) {
            push(&self.header, self.slots.0, value);
        }

        unsafe fn read(&self, since: u64, limit: usize) -> Page<(u64, u64)> {
            read_since(&self.header, self.slots.0, since, limit, |at, &value| {
                (at, value)
            })
        }
    }

    #[test]
    fn reads_what_was_pushed_in_order_and_on_from_next() {
        let ring = Ring::new();
        unsafe {
            ring.push(10);
            ring.push(11);
            let page = ring.read(0, 10);
            assert_eq!(
                (page.entries, page.next, page.dropped),
                (vec![(0, 10), (1, 11)], 2, 0)
            );

            ring.push(12);
            let page = ring.read(page.next, 10);
            assert_eq!((page.entries, page.next), (vec![(2, 12)], 3));
        }
    }

    #[test]
    fn overwritten_entries_are_counted_and_an_old_since_starts_over() {
        let ring = Ring::new();
        unsafe {
            for i in 0..(COUNT as u64 + 3) {
                ring.push(i);
            }
            let page = ring.read(0, 5);
            assert_eq!(
                (
                    page.dropped,
                    page.entries[0].0,
                    page.entries.len(),
                    page.next
                ),
                (3, 3, 5, 8)
            );
            let page = ring.read(90_000, 1);
            assert_eq!((page.dropped, page.entries[0].0), (3, 3));
        }
    }

    #[test]
    fn a_since_from_a_previous_agent_starts_over() {
        let ring = Ring::new();
        unsafe {
            ring.push(1);
            let page = ring.read(5000, 10);
            assert_eq!((page.entries.len(), page.next, page.dropped), (1, 1, 0));
        }
    }

    #[test]
    fn an_unpublished_slot_ends_the_page() {
        let ring = Ring::new();
        unsafe {
            ring.push(1);
            ring.header.written.store(2, Ordering::Release);
            let page = ring.read(0, 10);
            assert_eq!((page.entries.len(), page.next), (1, 1));
        }
    }

    #[test]
    fn layout_is_stamped_and_checked() {
        let header = Zeroed::<Header>::new();
        unsafe {
            assert!(!Header::is_compatible::<u64>(header.0, COUNT));
            Header::init::<u64>(header.0, COUNT);
            assert!(Header::is_compatible::<u64>(header.0, COUNT));
            assert!(!Header::is_compatible::<u64>(header.0, 16));
            assert!(!Header::is_compatible::<[u64; 2]>(header.0, COUNT));
        }
    }

    #[test]
    fn prefix_keeps_the_first_bytes_and_says_how_many() {
        assert_eq!(prefix::<4>(b"ab"), (*b"ab\0\0", 2));
        assert_eq!(prefix::<4>(b"abcdef"), (*b"abcd", 4));
    }
}
