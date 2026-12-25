#![no_std]
#![allow(clippy::missing_safety_doc)]

extern crate alloc;

use alloc::{format, string::String};
use core::{
    marker::PhantomData,
    ptr::{addr_of, addr_of_mut, copy_nonoverlapping, write_bytes, NonNull},
    sync::atomic::{fence, Ordering},
};

pub mod agent_log;
pub mod block;
pub mod item_log;
pub mod packets;
pub mod plugins;
pub mod proxy;
pub mod read;
pub mod ring;
pub mod script_runs;
pub mod state;
pub mod varc_log;
pub mod world_shapes;

pub const PROTOCOL_VERSION: u8 = 84;

pub const MOUSE_UNSEEN: i32 = i32::MIN;

pub struct Mapped<'a, T> {
    ptr: NonNull<T>,
    view: PhantomData<&'a T>,
}

impl<T> Clone for Mapped<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Mapped<'_, T> {}

impl<'a, T> Mapped<'a, T> {
    pub unsafe fn attach(ptr: NonNull<T>) -> Self {
        Self {
            ptr,
            view: PhantomData,
        }
    }

    pub(crate) fn as_ptr(self) -> *mut T {
        self.ptr.as_ptr()
    }

    pub(crate) unsafe fn part<U>(self, part: *mut U) -> Mapped<'a, U> {
        Mapped::attach(NonNull::new_unchecked(part))
    }
}

pub fn shared_memory_name(pid: u32) -> String {
    format!("AGENT_DATA_{pid}")
}

pub const IMAGE_DATA_SIZE: usize = 33177602;

pub const fn image_fits(width: i32, height: i32) -> bool {
    width > 0 && height > 0 && width as usize * height as usize * 4 <= IMAGE_DATA_SIZE
}

pub const OVERLAY_SLOTS: usize = 2;

pub const MASK_RECTS: usize = 32;

const UI_ALPHA_BIT: u8 = 1;

pub const fn tag_alpha(alpha: u8, ui: bool) -> u8 {
    if alpha == 0 {
        0
    } else if ui {
        alpha | UI_ALPHA_BIT
    } else {
        alpha & !UI_ALPHA_BIT
    }
}

pub const VERSION_LEN: usize = 7;

pub fn build_id(dll: &[u8]) -> [u8; VERSION_LEN] {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in dll {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    let mut id = [0u8; VERSION_LEN];
    for (i, digit) in id.iter_mut().enumerate() {
        let nibble = (hash >> (60 - 4 * i)) & 0xf;
        *digit = b"0123456789abcdef"[nibble as usize];
    }
    id
}

pub fn unload_event_name(pid: u32) -> String {
    format!("AGENT_UNLOAD_{pid}")
}

pub fn work_event_name(pid: u32) -> String {
    format!("AGENT_WORK_{pid}")
}

pub fn worker_reply_event_name(pid: u32) -> String {
    format!("AGENT_WORK_DONE_{pid}")
}

pub fn frame_event_name(pid: u32) -> String {
    format!("AGENT_FRAME_{pid}")
}

pub fn worker_mutex_name(pid: u32) -> String {
    format!("AGENT_WORKER_{pid}")
}

pub fn request_mutex_name(pid: u32, message: u32) -> String {
    format!("AGENT_REQUEST_{pid}_{message}")
}

pub mod input {
    pub const MODIFIERS_MESSAGE: u32 = 0x0400 + 3;
    pub const NAME_MESSAGE: u32 = 0x0400 + 5;
    pub const TOTAL_XP_MESSAGE: u32 = 0x0400 + 6;
    pub const CACHE_MESSAGE: u32 = 0x0400 + 13;
    pub const ACT_MESSAGE: u32 = 0x0400 + 14;
    pub const SYNTHETIC: u64 = 1 << 40;
    pub const MOUSE_FIRST: u32 = 0x0200;
    pub const MOUSE_LAST: u32 = 0x020e;
    pub const REAL_MOUSE_BLOCK_MS: u64 = 3000;
    pub const SHIFT: usize = 1 << 0;
    pub const CTRL: usize = 1 << 1;
    pub const ALT: usize = 1 << 2;
}

pub mod offsets_state {
    pub const PENDING: u8 = 0;
    pub const FOUND: u8 = 1;
    pub const NOT_FOUND: u8 = 2;
}

pub mod overlay_mode {
    pub const OFF: u8 = 0;
    pub const ON_SERIAL: u8 = 2;
}

pub mod dev_options {
    pub const SCRIPT_DEBUGGING: u32 = 1 << 31;

    pub const OVERLAYS: [(&str, &str); 24] = [
        ("players", "Players"),
        ("npcs", "NPCs"),
        ("ground-items", "Ground items"),
        ("ground-objects", "Ground objects"),
        ("objects", "Game objects"),
        ("grid", "Grid"),
        ("spot-anims", "Spot animations"),
        ("walls", "Walls"),
        ("decorations", "Decorations"),
        ("projectiles", "Projectiles"),
        ("location", "Location"),
        ("tile-location", "Tile location"),
        ("camera", "Camera position"),
        ("zone-borders", "Zone borders"),
        ("map-squares", "Map squares"),
        ("loading-lines", "Loading lines"),
        ("line-of-sight", "Line of sight"),
        ("valid-movement", "Valid movement"),
        ("collision-edges", "Collision edges"),
        ("player-path", "Player path"),
        ("movement-flags", "Movement flags"),
        ("interacting", "Interacting"),
        ("tile-flags", "Tile flags"),
        ("world-entities", "World entities"),
    ];

    pub fn overlay_bit(layer: &str) -> Option<u32> {
        OVERLAYS
            .iter()
            .position(|&(name, _)| name == layer)
            .map(|index| 1 << index)
    }
}

const PREAMBLE_SIZE: usize = 9;

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct Header {
    pub flag: u8,
    pub version: [u8; VERSION_LEN],
    pub protocol: u8,
    pub mouse_x: i32,
    pub mouse_y: i32,
    pub width: i32,
    pub height: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub window_height: i32,
    pub overlay_mode: u8,
    pub offsets_state: u8,
    pub capture_enabled: u8,
    pub overlay_serial: u32,
    pub overlay_hash: u64,
    pub frame_serial: u32,
    pub overlay_sizes: [[i32; 2]; OVERLAY_SLOTS],
    pub overlay_writer: u32,
    pub dev_options: u32,
}

pub const HEADER_SIZE: usize = size_of::<Header>();

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incompatible {
    pub version: String,
    pub protocol: u8,
}

impl Header {
    pub fn from_bytes(bytes: &[u8; HEADER_SIZE]) -> Result<Self, Incompatible> {
        let protocol = bytes[PREAMBLE_SIZE - 1];
        if protocol != PROTOCOL_VERSION {
            return Err(Incompatible {
                version: version_text(&bytes[1..PREAMBLE_SIZE - 1]),
                protocol,
            });
        }
        Ok(unsafe { core::ptr::read_unaligned(bytes.as_ptr().cast()) })
    }

    pub fn version(&self) -> String {
        version_text(&self.version)
    }

    pub fn offset_y_top_down(&self) -> i32 {
        self.window_height - self.offset_y - self.height
    }

    pub fn mouse(&self) -> Option<(i32, i32)> {
        let (x, y) = (self.mouse_x, self.mouse_y);
        (x != MOUSE_UNSEEN && y != MOUSE_UNSEEN).then_some((x, y))
    }

    pub fn offsets_found(&self) -> Option<bool> {
        match self.offsets_state {
            offsets_state::FOUND => Some(true),
            offsets_state::NOT_FOUND => Some(false),
            _ => None,
        }
    }
}

fn version_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into()
}

#[repr(C, packed)]
pub struct AgentData {
    pub header: Header,
    pub image: [u8; IMAGE_DATA_SIZE],
    pub overlays: [[u8; IMAGE_DATA_SIZE]; OVERLAY_SLOTS],
}

pub const AGENT_DATA_SIZE: usize = size_of::<AgentData>();

impl Mapped<'_, Header> {
    pub fn read(self) -> Result<Header, Incompatible> {
        Header::from_bytes(&unsafe { self.as_ptr().cast::<[u8; HEADER_SIZE]>().read() })
    }
}

pub struct OverlayPaint {
    pub writer: u32,
    pub size: [i32; 2],
    pub mode: u8,
    pub keep: bool,
    pub hash: Option<u64>,
}

impl<'a> Mapped<'a, AgentData> {
    pub fn header(self) -> Mapped<'a, Header> {
        unsafe { self.part(addr_of_mut!((*self.as_ptr()).header)) }
    }

    pub fn capturing(self) -> bool {
        unsafe { addr_of!((*self.as_ptr()).header.capture_enabled).read_volatile() != 0 }
    }

    pub fn set_capturing(self, on: bool) {
        unsafe { addr_of_mut!((*self.as_ptr()).header.capture_enabled).write_volatile(on.into()) }
    }

    pub fn copy_image(self, out: &mut [u8]) {
        let len = out.len().min(IMAGE_DATA_SIZE);
        unsafe {
            copy_nonoverlapping(
                addr_of!((*self.as_ptr()).image).cast::<u8>(),
                out.as_mut_ptr(),
                len,
            )
        };
    }

    pub fn paint_overlay(self, request: OverlayPaint, paint: impl FnOnce(&mut Canvas<'_>)) {
        let OverlayPaint {
            writer,
            size: [width, height],
            mode,
            keep,
            hash,
        } = request;
        if !image_fits(width, height) {
            return;
        }
        let this = self.as_ptr();
        unsafe {
            let header = addr_of_mut!((*this).header);
            let serial_at = addr_of_mut!((*header).overlay_serial);
            let hash_at = addr_of_mut!((*header).overlay_hash);
            let mode_at = addr_of_mut!((*header).overlay_mode);
            let writer_at = addr_of_mut!((*header).overlay_writer);
            let sizes_at = addr_of_mut!((*header).overlay_sizes).cast::<[i32; 2]>();
            let own = writer_at.read_unaligned() == writer;

            let hash = hash.map(|h| (h ^ (width as u64) << 32 ^ height as u64) | 1);
            if own && hash.is_some_and(|h| hash_at.read_unaligned() == h) && mode_at.read() == mode
            {
                return;
            }

            let serial = serial_at.read_unaligned();
            let shown_slot = serial as usize % OVERLAY_SLOTS;
            let back_slot = (shown_slot + 1) % OVERLAY_SLOTS;
            let overlays = addr_of_mut!((*this).overlays).cast::<u8>();
            let mut canvas = Canvas {
                pixels: overlays.add(back_slot * IMAGE_DATA_SIZE),
                width,
                height,
                view: PhantomData,
            };
            if keep && own {
                canvas.keep(
                    overlays.add(shown_slot * IMAGE_DATA_SIZE),
                    sizes_at.add(shown_slot).read_unaligned(),
                );
            } else {
                canvas.clear();
            }
            paint(&mut canvas);
            sizes_at.add(back_slot).write_unaligned([width, height]);
            fence(Ordering::Release);
            hash_at.write_unaligned(hash.unwrap_or(0));
            writer_at.write_unaligned(writer);
            serial_at.write_unaligned(serial.wrapping_add(1));
            mode_at.write(mode);
        }
    }
}

pub struct Canvas<'a> {
    pixels: *mut u8,
    width: i32,
    height: i32,
    view: PhantomData<&'a mut [u8]>,
}

impl Canvas<'_> {
    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn clear(&mut self) {
        unsafe {
            write_bytes(
                self.pixels,
                0,
                self.width as usize * self.height as usize * 4,
            )
        };
    }

    pub fn put(&mut self, x: i32, y: i32, bgra: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        unsafe { self.pixels.add(at).cast::<[u8; 4]>().write(bgra) };
    }

    unsafe fn keep(&mut self, shown: *const u8, [shown_width, shown_height]: [i32; 2]) {
        if [shown_width, shown_height] == [self.width, self.height] {
            let bytes = self.width as usize * self.height as usize * 4;
            unsafe { copy_nonoverlapping(shown, self.pixels, bytes) };
            return;
        }
        self.clear();
        if !image_fits(shown_width, shown_height) {
            return;
        }
        let row = shown_width.min(self.width) as usize * 4;
        for y in 0..shown_height.min(self.height) as usize {
            unsafe {
                copy_nonoverlapping(
                    shown.add(y * shown_width as usize * 4),
                    self.pixels.add(y * self.width as usize * 4),
                    row,
                )
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        assert_eq!(core::mem::offset_of!(Header, protocol), PREAMBLE_SIZE - 1);
        assert_eq!(core::mem::offset_of!(Header, width), 17);
        assert_eq!(core::mem::offset_of!(Header, offset_x), 25);
        assert_eq!(core::mem::offset_of!(Header, window_height), 33);
        assert_eq!(core::mem::offset_of!(Header, offsets_state), 38);
        assert_eq!(core::mem::offset_of!(Header, capture_enabled), 39);
        assert_eq!(core::mem::offset_of!(Header, overlay_serial), 40);
        assert_eq!(core::mem::offset_of!(Header, overlay_hash), 44);
        assert_eq!(core::mem::offset_of!(Header, frame_serial), 52);
        assert_eq!(core::mem::offset_of!(Header, overlay_sizes), 56);
        assert_eq!(core::mem::offset_of!(Header, overlay_writer), 72);
        assert_eq!(core::mem::offset_of!(Header, dev_options), 76);
        assert_eq!(HEADER_SIZE, PREAMBLE_SIZE + 28 + 3 + 4 + 8 + 4 + 16 + 4 + 4);
    }

    #[test]
    fn agent_data_layout() {
        assert_eq!(core::mem::offset_of!(AgentData, image), HEADER_SIZE);
        assert_eq!(
            core::mem::offset_of!(AgentData, overlays),
            HEADER_SIZE + IMAGE_DATA_SIZE
        );
        assert_eq!(AGENT_DATA_SIZE, HEADER_SIZE + IMAGE_DATA_SIZE * 3);
    }

    fn agent_data() -> alloc::boxed::Box<AgentData> {
        unsafe { alloc::boxed::Box::new_zeroed().assume_init() }
    }

    fn painting(size: [i32; 2], keep: bool, hash: Option<u64>) -> OverlayPaint {
        OverlayPaint {
            writer: 7,
            size,
            mode: overlay_mode::ON_SERIAL,
            keep,
            hash,
        }
    }

    #[test]
    fn a_painter_keeps_its_shown_pixels_across_a_resize() {
        let mut data = agent_data();
        let mapped = unsafe { Mapped::attach(NonNull::from(&mut *data)) };
        mapped.paint_overlay(painting([4, 3], false, None), |canvas| {
            canvas.put(1, 2, [1, 2, 3, 4]);
            canvas.put(4, 0, [9; 4]);
        });
        mapped.paint_overlay(painting([2, 5], true, None), |_| {});
        assert_eq!(data.overlays[1][16..20], [0; 4]);
        assert_eq!(data.overlays[0][20..24], [1, 2, 3, 4]);
        assert_eq!({ data.header.overlay_sizes }, [[2, 5], [4, 3]]);
        assert_eq!({ data.header.overlay_serial }, 2);
        assert_eq!({ data.header.overlay_writer }, 7);
    }

    #[test]
    fn an_unchanged_hash_skips_the_paint() {
        let mut data = agent_data();
        let mapped = unsafe { Mapped::attach(NonNull::from(&mut *data)) };
        mapped.paint_overlay(painting([4, 3], false, Some(5)), |_| {});
        mapped.paint_overlay(painting([4, 3], false, Some(5)), |canvas| {
            canvas.put(0, 0, [1; 4])
        });
        assert_eq!({ data.header.overlay_serial }, 1);
        assert_eq!(data.overlays[0][..4], [0; 4]);
    }

    #[test]
    fn alpha_tags_layers_in_the_lowest_bit() {
        assert_eq!(tag_alpha(255, true), 255);
        assert_eq!(tag_alpha(128, true), 129);
        assert_eq!(tag_alpha(255, false), 254);
        assert_eq!(tag_alpha(129, false), 128);
        assert_eq!(tag_alpha(0, false), 0);
        assert_eq!(tag_alpha(0, true), 0);
    }

    #[test]
    fn offset_y_top_down_converts_from_opengls_bottom_up_origin() {
        let mut bytes = [0u8; HEADER_SIZE];
        bytes[8] = PROTOCOL_VERSION;
        let mut header = Header::from_bytes(&bytes).unwrap();
        header.height = 880;
        header.offset_y = 940;
        header.window_height = 1820;
        assert_eq!(header.offset_y_top_down(), 0);
    }

    #[test]
    fn rejects_other_protocol_versions() {
        let mut bytes = [0u8; HEADER_SIZE];
        bytes[0] = 1;
        bytes[1..8].copy_from_slice(b"abcdef0");
        bytes[8] = PROTOCOL_VERSION + 1;
        bytes[core::mem::offset_of!(Header, offsets_state)] = offsets_state::FOUND;
        assert_eq!(
            Header::from_bytes(&bytes).err(),
            Some(Incompatible {
                version: "abcdef0".into(),
                protocol: PROTOCOL_VERSION + 1
            })
        );

        bytes[8] = PROTOCOL_VERSION;
        let header = Header::from_bytes(&bytes).unwrap();
        assert_eq!(header.version(), "abcdef0");
        assert_eq!(header.offsets_found(), Some(true));
    }

    #[test]
    fn build_ids_are_hex_and_change_with_the_dll() {
        let id = build_id(b"agent");
        assert!(id.iter().all(u8::is_ascii_hexdigit));
        assert_eq!(id, build_id(b"agent"));
        assert_ne!(id, build_id(b"other-dll"));
        assert_eq!(&build_id(b""), b"cbf29ce");
    }
}
