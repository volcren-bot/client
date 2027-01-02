use crate::{
    ring::{self, SUBSCRIBER_SLOTS},
    state::{seqlock_read_with, seqlock_write_with},
    Mapped,
};
use alloc::{format, string::String, vec::Vec};
use core::{
    ptr::{addr_of, addr_of_mut, from_ref, read_volatile, write_volatile},
    sync::atomic::{AtomicI32, AtomicU32, Ordering},
};

pub fn packets_memory_name(pid: u32) -> String {
    format!("AGENT_PACKETS_{pid}")
}

pub fn packet_wake_event_name(pid: u32, slot: u32) -> String {
    format!("AGENT_PACKETS_WAKE_{pid}_{slot}")
}

pub const FILTER_WORDS: usize = 16;

pub type Filter = [u32; FILTER_WORDS];

fn filter_bit(direction: u8, opcode: u16) -> Option<(usize, u32)> {
    (direction <= direction::SENT && opcode < 256).then(|| {
        let bit = direction as usize * 256 + opcode as usize;
        (bit / 32, 1 << (bit % 32))
    })
}

pub fn filter_has(filter: &Filter, direction: u8, opcode: u16) -> bool {
    filter_bit(direction, opcode).is_some_and(|(word, mask)| filter[word] & mask != 0)
}

pub fn filter_add(filter: &mut Filter, direction: u8, opcode: u16) -> bool {
    let Some((word, mask)) = filter_bit(direction, opcode) else {
        return false;
    };
    filter[word] |= mask;
    true
}

pub const SLOT_COUNT: usize = 4096;

pub const PAYLOAD_SIZE: usize = 104;

pub mod direction {
    pub const RECEIVED: u8 = 0;
    pub const SENT: u8 = 1;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Body {
    time_ms: u64,
    length: u32,
    opcode: u16,
    direction: u8,
    stored: u8,
    payload: [u8; PAYLOAD_SIZE],
}

type Slot = ring::Slot<Body>;

#[repr(C)]
pub struct Log {
    header: ring::Header,
    subscribers: AtomicU32,
    movement_sequence: AtomicU32,
    movement: [AtomicI32; MOVEMENT_FIELDS],
    layouts_ready: AtomicU32,
    reserved: [u8; 8],
    entries: [Slot; SLOT_COUNT],
    filters: [[AtomicU32; FILTER_WORDS]; SUBSCRIBER_SLOTS as usize],
    layouts: [LayoutSlot; LAYOUT_IDS],
}

const LAYOUT_IDS: usize = 256;

const LAYOUT_FIELDS: usize = 16;

const LAYOUT_ROLES: usize = 4;

const NO_LAYOUT: u8 = 0xff;

const NO_NAME: u8 = 0;

#[repr(C)]
struct LayoutSlot {
    size: i32,
    fields_count: u8,
    name: u8,
    order: [u8; LAYOUT_ROLES],
    fields: [[u8; 2]; LAYOUT_FIELDS],
    reserved: [u8; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Name {
    Tick = 1,
    VarpSmall = 2,
    VarpLarge = 3,
    SynthSound = 4,
    MessageGame = 5,
}

impl Name {
    pub const ALL: [Name; 5] = [
        Name::Tick,
        Name::VarpSmall,
        Name::VarpLarge,
        Name::SynthSound,
        Name::MessageGame,
    ];

    pub fn spelling(self) -> &'static str {
        match self {
            Name::Tick => "TICK",
            Name::VarpSmall => "VARP_SMALL",
            Name::VarpLarge => "VARP_LARGE",
            Name::SynthSound => "SYNTH_SOUND",
            Name::MessageGame => "MESSAGE_GAME",
        }
    }

    fn roles(self) -> &'static [&'static str] {
        match self {
            Name::Tick | Name::MessageGame => &[],
            Name::VarpSmall | Name::VarpLarge => &["id", "value"],
            Name::SynthSound => &["id", "loops", "delay"],
        }
    }

    pub fn from_spelling(spelling: &str) -> Option<Name> {
        Name::ALL
            .into_iter()
            .find(|name| name.spelling() == spelling)
    }

    fn from_code(code: u8) -> Option<Name> {
        Name::ALL.into_iter().find(|&name| name as u8 == code)
    }
}

const MOVEMENT_FIELDS: usize = 7;

pub const NO_TICK: i32 = -1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Movement {
    pub x: i32,
    pub y: i32,
    pub plane: i32,
    pub moved_tick: i32,
    pub from_x: i32,
    pub from_y: i32,
    pub from_plane: i32,
}

impl Movement {
    fn fields(&self) -> [i32; MOVEMENT_FIELDS] {
        [
            self.x,
            self.y,
            self.plane,
            self.moved_tick,
            self.from_x,
            self.from_y,
            self.from_plane,
        ]
    }

    pub fn moving(&self, tick: i32) -> bool {
        self.moved_tick != NO_TICK && (0..=1).contains(&tick.wrapping_sub(self.moved_tick))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub sequence: u64,
    pub time_ms: u64,
    pub direction: u8,
    pub opcode: u16,
    pub length: u32,
    pub payload: Vec<u8>,
}

pub type Page = ring::Page<Entry>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub signed: bool,
    pub shifts: Vec<u8>,
    pub transform: Transform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transform {
    None = 0,
    Add = 1,
    Neg = 2,
    Sub = 3,
}

fn encode_field(field: &Field) -> Option<[u8; 2]> {
    let width = field.shifts.len();
    if !(1..=4).contains(&width) || field.shifts.iter().any(|&s| s > 3) {
        return None;
    }
    let order = field
        .shifts
        .iter()
        .enumerate()
        .fold(0u8, |acc, (i, &s)| acc | s << (2 * i));
    Some([
        width as u8 | (field.signed as u8) << 3 | (field.transform as u8) << 4,
        order,
    ])
}

fn decode_field(code: [u8; 2]) -> Option<Field> {
    let width = (code[0] & 7) as usize;
    if !(1..=4).contains(&width) {
        return None;
    }
    let transform = match code[0] >> 4 & 3 {
        0 => Transform::None,
        1 => Transform::Add,
        2 => Transform::Neg,
        _ => Transform::Sub,
    };
    Some(Field {
        signed: code[0] >> 3 & 1 == 1,
        shifts: (0..width).map(|i| code[1] >> (2 * i) & 3).collect(),
        transform,
    })
}

impl Field {
    pub fn spelling(&self) -> String {
        let width = self.shifts.len();
        let order = if width == 1 {
            String::new()
        } else if self.shifts.windows(2).all(|w| w[0] > w[1]) {
            "be".into()
        } else if self.shifts.windows(2).all(|w| w[0] < w[1]) {
            "le".into()
        } else {
            format!(
                ":{}",
                self.shifts
                    .iter()
                    .map(|s| format!("{s}"))
                    .collect::<Vec<_>>()
                    .join(".")
            )
        };
        let transform = match self.transform {
            Transform::None => "",
            Transform::Add => "add",
            Transform::Neg => "neg",
            Transform::Sub => "sub",
        };
        format!(
            "{}{}{order}{transform}",
            if self.signed || width == 4 { "i" } else { "u" },
            width * 8
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub opcode: u16,
    pub size: i32,
    pub fields: Option<Vec<Field>>,
    pub name: Option<Name>,
    pub order: Vec<u8>,
}

impl Layout {
    pub fn field_names(&self) -> Vec<Option<&'static str>> {
        let count = self.fields.as_ref().map_or(0, Vec::len);
        let mut names = alloc::vec![None; count];
        if let Some(name) = self.name {
            for (role, &field) in name.roles().iter().zip(&self.order) {
                if let Some(slot) = names.get_mut(field as usize) {
                    *slot = Some(*role);
                }
            }
        }
        names
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i64),
    Text(String),
}

impl Field {
    pub fn width(&self) -> usize {
        self.shifts.len()
    }

    fn read(&self, bytes: &[u8]) -> Option<i64> {
        let width = self.width();
        let mut value = 0u32;
        for (&byte, &shift) in bytes.get(..width)?.iter().zip(&self.shifts) {
            let byte = if shift == 0 {
                match self.transform {
                    Transform::None => byte,
                    Transform::Add => byte.wrapping_sub(128),
                    Transform::Neg => byte.wrapping_neg(),
                    Transform::Sub => 128u8.wrapping_sub(byte),
                }
            } else {
                byte
            };
            value |= (byte as u32) << (8 * shift as u32);
        }
        Some(if width == 4 {
            value as i32 as i64
        } else if self.signed && value >> (width * 8 - 1) & 1 == 1 {
            value as i64 - (1i64 << (width * 8))
        } else {
            value as i64
        })
    }
}

const CP1252_HIGH: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];

fn read_smart(bytes: &[u8]) -> Option<(i64, usize)> {
    match *bytes.first()? {
        first if first < 128 => Some((first as i64, 1)),
        first => Some((
            u16::from_be_bytes([first, *bytes.get(1)?]) as i64 - 0x8000,
            2,
        )),
    }
}

fn read_text(bytes: &[u8]) -> (String, usize) {
    let end = bytes.iter().position(|&b| b == 0);
    let text = bytes[..end.unwrap_or(bytes.len())]
        .iter()
        .map(|&b| match b {
            0x80..=0x9f => CP1252_HIGH[b as usize - 0x80],
            _ => b as char,
        })
        .collect();
    (text, end.map_or(bytes.len(), |end| end + 1))
}

fn decode_message_game(payload: &[u8]) -> Option<Vec<(&'static str, Value)>> {
    let (kind, at) = read_smart(payload)?;
    let has_name = *payload.get(at)? == 1;
    let mut rest = &payload[at + 1..];
    let mut fields = alloc::vec![("type", Value::Int(kind))];
    if has_name {
        let (name, used) = read_text(rest);
        fields.push(("name", Value::Text(name)));
        rest = &rest[used..];
    }
    fields.push(("text", Value::Text(read_text(rest).0)));
    Some(fields)
}

pub fn decode_named(layout: &Layout, payload: &[u8]) -> Option<Vec<(&'static str, Value)>> {
    let name = layout.name?;
    if name == Name::MessageGame {
        return decode_message_game(payload);
    }
    let fields = layout.fields.as_ref()?;
    let mut values = Vec::with_capacity(fields.len());
    let mut at = 0;
    for field in fields {
        values.push(field.read(payload.get(at..)?)?);
        at += field.width();
    }
    name.roles()
        .iter()
        .zip(&layout.order)
        .map(|(&role, &field)| Some((role, Value::Int(*values.get(field as usize)?))))
        .collect()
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
            direction: body.direction,
            opcode: body.opcode,
            length: body.length,
            payload: ring::stored(&body.payload, body.stored),
        }
    }
}

impl ring::Subscribed for Log {
    unsafe fn subscriber_bits<'a>(log: *mut Self) -> &'a AtomicU32 {
        &(*log).subscribers
    }

    fn clear_filter(log: Mapped<'_, Self>, slot: u32) {
        log.set_filter(slot, &[0; FILTER_WORDS]);
    }
}

impl<'a> Mapped<'a, Log> {
    fn layouts_ready(self) -> &'a AtomicU32 {
        unsafe { &(*self.as_ptr()).layouts_ready }
    }

    pub fn publish_layouts(self, layouts: &[Layout]) {
        let log = self.as_ptr();
        for (id, layout) in layouts.iter().enumerate().take(LAYOUT_IDS) {
            let codes = layout
                .fields
                .as_ref()
                .and_then(|fields| fields.iter().map(encode_field).collect::<Option<Vec<_>>>())
                .filter(|codes| codes.len() <= LAYOUT_FIELDS);
            let named = layout.name.filter(|name| {
                layout.order.len() == name.roles().len() && layout.order.len() <= LAYOUT_ROLES
            });
            let mut order = [0u8; LAYOUT_ROLES];
            if named.is_some() {
                order[..layout.order.len()].copy_from_slice(&layout.order);
            }
            unsafe {
                let slot = addr_of_mut!((*log).layouts[id]);
                write_volatile(addr_of_mut!((*slot).size), layout.size);
                let count = match codes {
                    Some(codes) => {
                        for (i, &code) in codes.iter().enumerate() {
                            write_volatile(addr_of_mut!((*slot).fields[i]), code);
                        }
                        codes.len() as u8
                    }
                    None => NO_LAYOUT,
                };
                write_volatile(addr_of_mut!((*slot).fields_count), count);
                write_volatile(addr_of_mut!((*slot).order), order);
                write_volatile(
                    addr_of_mut!((*slot).name),
                    named.map_or(NO_NAME, |name| name as u8),
                );
            }
        }
        self.layouts_ready()
            .store(layouts.len().min(LAYOUT_IDS) as u32 + 1, Ordering::Release);
    }

    pub fn read_layouts(self) -> Option<Vec<Layout>> {
        let ready = self.layouts_ready().load(Ordering::Acquire) as usize;
        let count = ready.checked_sub(1)?.min(LAYOUT_IDS);
        let log = self.as_ptr();
        Some(
            (0..count)
                .map(|id| unsafe {
                    let slot = addr_of!((*log).layouts[id]);
                    let n = read_volatile(addr_of!((*slot).fields_count));
                    let fields = (n != NO_LAYOUT && (n as usize) <= LAYOUT_FIELDS)
                        .then(|| {
                            (0..n as usize)
                                .map(|i| decode_field(read_volatile(addr_of!((*slot).fields[i]))))
                                .collect::<Option<Vec<_>>>()
                        })
                        .flatten();
                    let name = Name::from_code(read_volatile(addr_of!((*slot).name)));
                    let order = read_volatile(addr_of!((*slot).order));
                    Layout {
                        opcode: id as u16,
                        size: read_volatile(addr_of!((*slot).size)),
                        fields,
                        name,
                        order: name.map_or(Vec::new(), |name| order[..name.roles().len()].to_vec()),
                    }
                })
                .collect(),
        )
    }

    pub fn push(self, time_ms: u64, direction: u8, opcode: u16, length: u32, data: &[u8]) {
        let (payload, stored) = ring::prefix(data);
        self.push_body(Body {
            time_ms,
            length,
            opcode,
            direction,
            stored,
            payload,
        });
    }

    fn movement_fields(self) -> (&'a AtomicU32, &'a [AtomicI32; MOVEMENT_FIELDS]) {
        unsafe {
            let log = self.as_ptr();
            (&(*log).movement_sequence, &(*log).movement)
        }
    }

    pub fn set_movement(self, movement: &Movement) {
        let (sequence, fields) = self.movement_fields();
        unsafe {
            seqlock_write_with(sequence.as_ptr(), from_ref(fields).cast_mut(), |fields| {
                for (field, value) in (*fields).iter().zip(movement.fields()) {
                    field.store(value, Ordering::Relaxed);
                }
            });
        }
    }

    pub fn movement(self) -> Option<Movement> {
        let (sequence, fields) = self.movement_fields();
        let (sequence, [x, y, plane, moved_tick, from_x, from_y, from_plane]) = unsafe {
            seqlock_read_with(sequence.as_ptr(), 100, || {
                core::array::from_fn(|i| fields[i].load(Ordering::Relaxed))
            })
        }?;
        (sequence != 0).then_some(Movement {
            x,
            y,
            plane,
            moved_tick,
            from_x,
            from_y,
            from_plane,
        })
    }

    fn filter_words(self, slot: usize) -> &'a [AtomicU32; FILTER_WORDS] {
        unsafe { &(*self.as_ptr()).filters[slot] }
    }

    pub fn subscribers_for(self, direction: u8, opcode: u16) -> u32 {
        let Some((word, mask)) = filter_bit(direction, opcode) else {
            return 0;
        };
        self.subscribers_where(|slot| {
            self.filter_words(slot)[word].load(Ordering::Acquire) & mask != 0
        })
    }

    pub fn set_filter(self, slot: u32, filter: &Filter) {
        for (word, &bits) in self.filter_words(slot as usize).iter().zip(filter) {
            word.store(bits, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::Zeroed;
    use alloc::vec;

    fn memory() -> Zeroed<Log> {
        Zeroed::<Log>::init(|log| log.init())
    }

    fn int(shifts: &[u8], signed: bool, transform: Transform) -> Field {
        Field {
            signed,
            shifts: shifts.to_vec(),
            transform,
        }
    }

    fn unnamed(opcode: u16, size: i32, fields: Option<Vec<Field>>) -> Layout {
        Layout {
            opcode,
            size,
            fields,
            name: None,
            order: Vec::new(),
        }
    }

    fn varp_large(opcode: u16) -> Layout {
        Layout {
            opcode,
            size: 6,
            fields: Some(vec![
                int(&[1, 0, 3, 2], true, Transform::None),
                int(&[1, 0], false, Transform::None),
            ]),
            name: Some(Name::VarpLarge),
            order: vec![1, 0],
        }
    }

    fn message_game(opcode: u16) -> Layout {
        Layout {
            opcode,
            size: -1,
            fields: None,
            name: Some(Name::MessageGame),
            order: vec![],
        }
    }

    #[test]
    fn layout() {
        assert_eq!(size_of::<Slot>(), 128);
        assert_eq!(core::mem::offset_of!(Log, movement), 24);
        assert_eq!(core::mem::offset_of!(Log, entries), 64);
        assert_eq!(core::mem::offset_of!(Log, filters), 64 + SLOT_COUNT * 128);
        assert_eq!(size_of::<LayoutSlot>(), 44);
        assert_eq!(
            core::mem::offset_of!(Log, layouts),
            64 + SLOT_COUNT * 128 + SUBSCRIBER_SLOTS as usize * FILTER_WORDS * 4
        );
        assert_eq!(
            size_of::<Log>(),
            64 + SLOT_COUNT * 128 + SUBSCRIBER_SLOTS as usize * FILTER_WORDS * 4 + LAYOUT_IDS * 44
        );
        assert_eq!(packet_wake_event_name(32, 5), "AGENT_PACKETS_WAKE_32_5");
    }

    #[test]
    fn fields_survive_the_two_byte_form_and_spell_like_the_loader_table() {
        for (field, spelling) in [
            (int(&[0], false, Transform::Add), "u8add"),
            (int(&[1, 0], true, Transform::None), "i16be"),
            (int(&[0, 1], false, Transform::Add), "u16leadd"),
            (int(&[2, 3, 0, 1], true, Transform::None), "i32:2.3.0.1"),
        ] {
            assert_eq!(field.spelling(), spelling);
            assert_eq!(decode_field(encode_field(&field).unwrap()), Some(field));
        }
        assert_eq!(encode_field(&int(&[], false, Transform::None)), None);
    }

    #[test]
    fn layouts_are_unpublished_until_the_agent_publishes_them() {
        let memory = memory();
        let log = memory.mapped();
        let u16le = int(&[0, 1], false, Transform::None);
        assert_eq!(log.read_layouts(), None);
        log.publish_layouts(&[
            unnamed(0, 0, Some(vec![])),
            unnamed(1, -1, None),
            unnamed(2, 2, Some(vec![u16le.clone()])),
            unnamed(3, 32, Some(vec![u16le.clone(); LAYOUT_FIELDS])),
            unnamed(4, 34, Some(vec![u16le.clone(); LAYOUT_FIELDS + 1])),
        ]);
        let layouts = log.read_layouts().unwrap();
        assert_eq!(layouts.len(), 5);
        assert_eq!(
            layouts[3].fields.as_ref().map(Vec::len),
            Some(LAYOUT_FIELDS)
        );
        assert_eq!(layouts[4].fields, None);
        assert_eq!(layouts[0], unnamed(0, 0, Some(vec![])));
        assert_eq!(layouts[1], unnamed(1, -1, None));
        assert_eq!(layouts[2], unnamed(2, 2, Some(vec![u16le])));
    }

    #[test]
    fn names_and_role_order_survive_publishing() {
        let memory = memory();
        let log = memory.mapped();
        let large = varp_large(1);
        let wrong_roles = Layout {
            opcode: 2,
            order: vec![0],
            ..large.clone()
        };
        let chat = message_game(3);
        log.publish_layouts(&[
            unnamed(0, 0, Some(vec![])),
            large.clone(),
            wrong_roles,
            chat.clone(),
        ]);
        let layouts = log.read_layouts().unwrap();
        assert_eq!(layouts[0].name, None);
        assert_eq!(layouts[1], large);
        assert_eq!(layouts[2].name, None);
        assert_eq!(layouts[3], chat);
        assert_eq!(large.field_names(), vec![Some("value"), Some("id")]);
        for name in Name::ALL {
            assert_eq!(Name::from_spelling(name.spelling()), Some(name));
            assert_eq!(Name::from_code(name as u8), Some(name));
        }
        assert_eq!(Name::from_spelling("tick"), None);
        assert_eq!(Name::from_code(NO_NAME), None);
    }

    #[test]
    fn fixed_packets_decode_into_their_roles() {
        let large = varp_large(66);
        assert_eq!(
            decode_named(&large, &[0x02, 0x01, 0xff, 0xff, 0x0b, 0x75]),
            Some(vec![
                ("id", Value::Int(2933)),
                ("value", Value::Int(-65023))
            ])
        );
        assert_eq!(decode_named(&large, &[0x02, 0x01, 0xff]), None);

        let small = Layout {
            opcode: 54,
            size: 3,
            fields: Some(vec![
                int(&[0], true, Transform::Sub),
                int(&[0, 1], false, Transform::Add),
            ]),
            name: Some(Name::VarpSmall),
            order: vec![1, 0],
        };
        assert_eq!(
            decode_named(&small, &[0x7f, 0x80 + 0x34, 0x12]),
            Some(vec![("id", Value::Int(0x1234)), ("value", Value::Int(1))])
        );

        let sound = Layout {
            opcode: 30,
            size: 5,
            fields: Some(vec![
                int(&[1, 0], false, Transform::None),
                int(&[0], false, Transform::None),
                int(&[1, 0], false, Transform::None),
            ]),
            name: Some(Name::SynthSound),
            order: vec![0, 1, 2],
        };
        assert_eq!(
            decode_named(&sound, &[0x13, 0x5f, 1, 0, 30]),
            Some(vec![
                ("id", Value::Int(4959)),
                ("loops", Value::Int(1)),
                ("delay", Value::Int(30))
            ])
        );
        assert_eq!(
            decode_named(&unnamed(30, 5, sound.fields.clone()), &[0; 5]),
            None
        );
    }

    #[test]
    fn game_messages_decode_their_type_name_and_text() {
        let chat = message_game(85);
        assert_eq!(
            decode_named(&chat, b"\x69\x00You lose a Hammer to the fire.\x00"),
            Some(vec![
                ("type", Value::Int(105)),
                ("text", Value::Text("You lose a Hammer to the fire.".into()))
            ])
        );
        assert_eq!(
            decode_named(&chat, b"\x80\x8c\x01Zezima\x00caf\xe9 \x80\x00"),
            Some(vec![
                ("type", Value::Int(140)),
                ("name", Value::Text("Zezima".into())),
                ("text", Value::Text("caf\u{e9} \u{20ac}".into()))
            ])
        );
        assert_eq!(
            decode_named(&chat, b"\x00\x00cut off"),
            Some(vec![
                ("type", Value::Int(0)),
                ("text", Value::Text("cut off".into()))
            ])
        );
        assert_eq!(decode_named(&chat, b"\x69"), None);
    }

    #[test]
    fn movement_is_published_whole_and_says_when_it_changed() {
        let memory = memory();
        let log = memory.mapped();
        assert_eq!(log.movement(), None);
        let standing = Movement {
            x: 3200,
            y: 3200,
            plane: 0,
            moved_tick: NO_TICK,
            from_x: 3200,
            from_y: 3200,
            from_plane: 0,
        };
        log.set_movement(&standing);
        assert_eq!(log.movement(), Some(standing));
        assert!(!standing.moving(500));

        let walked = Movement {
            x: 3201,
            moved_tick: 100,
            ..standing
        };
        log.set_movement(&walked);
        assert_eq!(log.movement(), Some(walked));
        assert!(walked.moving(100) && walked.moving(101));
        assert!(!walked.moving(102) && !walked.moving(99) && !walked.moving(0));
        assert!(Movement {
            moved_tick: i32::MAX,
            ..walked
        }
        .moving(i32::MIN));
    }

    #[test]
    fn filters_hold_both_directions_and_only_small_opcodes() {
        let mut filter = [0; FILTER_WORDS];
        assert!(filter_add(&mut filter, direction::RECEIVED, 2));
        assert!(filter_add(&mut filter, direction::SENT, 255));
        assert!(!filter_add(&mut filter, direction::RECEIVED, 256));
        assert!(filter_has(&filter, direction::RECEIVED, 2));
        assert!(!filter_has(&filter, direction::SENT, 2));
        assert!(filter_has(&filter, direction::SENT, 255));
        assert!(!filter_has(&filter, direction::RECEIVED, 255));
        assert!(!filter_has(&filter, 2, 2));
    }

    #[test]
    fn subscribers_are_woken_only_for_their_packets() {
        let memory = memory();
        let log = memory.mapped();
        assert_eq!(log.subscribe(|_| true), Some(0));
        assert_eq!(log.subscribe(|slot| slot != 1), Some(2));
        assert_eq!(log.subscribers_for(direction::RECEIVED, 2), 0);

        let mut ticks = [0; FILTER_WORDS];
        filter_add(&mut ticks, direction::RECEIVED, 2);
        log.set_filter(0, &ticks);
        filter_add(&mut ticks, direction::SENT, 75);
        log.set_filter(2, &ticks);
        assert_eq!(log.subscribers_for(direction::RECEIVED, 2), 0b101);
        assert_eq!(log.subscribers_for(direction::SENT, 75), 0b100);
        assert_eq!(log.subscribers_for(direction::RECEIVED, 40), 0);

        log.unsubscribe(0);
        assert_eq!(log.subscribers_for(direction::RECEIVED, 2), 0b100);
        assert_eq!(log.subscribe(|_| true), Some(0));
        assert_eq!(log.subscribers_for(direction::RECEIVED, 2), 0b100);
        for _ in 0..SUBSCRIBER_SLOTS {
            log.subscribe(|_| true);
        }
        assert_eq!(log.subscribe(|_| true), None);
    }

    #[test]
    fn reads_what_was_pushed_in_order() {
        let memory = memory();
        let log = memory.mapped();
        assert!(log.is_compatible());
        log.push(10, direction::RECEIVED, 40, 6, &[1, 2, 3, 4, 5, 6]);
        log.push(11, direction::SENT, 75, 0, &[]);
        let page = log.read_since(0, 10);
        assert_eq!(page.next, 2);
        assert_eq!(page.dropped, 0);
        assert_eq!(
            page.entries[0],
            Entry {
                sequence: 0,
                time_ms: 10,
                direction: direction::RECEIVED,
                opcode: 40,
                length: 6,
                payload: vec![1, 2, 3, 4, 5, 6]
            }
        );
        assert_eq!(page.entries[1].opcode, 75);
        assert!(page.entries[1].payload.is_empty());

        log.push(12, direction::RECEIVED, 2, 0, &[]);
        let page = log.read_since(page.next, 10);
        assert_eq!(
            (page.entries.len(), page.entries[0].sequence, page.next),
            (1, 2, 3)
        );
    }

    #[test]
    fn keeps_only_the_start_of_a_long_payload_but_the_whole_length() {
        let memory = memory();
        let log = memory.mapped();
        let data: Vec<u8> = (0..200u32).map(|i| i as u8).collect();
        log.push(0, direction::RECEIVED, 7, 200, &data);
        let entry = &log.read_since(0, 1).entries[0];
        assert_eq!(entry.length, 200);
        assert_eq!(entry.payload, data[..PAYLOAD_SIZE]);
    }

    #[test]
    fn slot_bytes() {
        let memory = memory();
        memory
            .mapped()
            .push(0x0102_0304_0506_0708, direction::SENT, 0x1122, 300, b"data");
        let slot = memory.bytes::<128>(64);
        assert_eq!(align_of::<Slot>(), 8);
        assert_eq!(memory.bytes(0), [0, 16, 0, 0, 128, 0, 0, 0]);
        assert_eq!(memory.bytes(8), 1u64.to_le_bytes());
        assert_eq!(slot[..8], 1u64.to_le_bytes());
        assert_eq!(slot[8..16], 0x0102_0304_0506_0708u64.to_le_bytes());
        assert_eq!(slot[16..20], 300u32.to_le_bytes());
        assert_eq!(slot[20..22], 0x1122u16.to_le_bytes());
        assert_eq!(slot[22..24], [direction::SENT, 4]);
        assert_eq!(slot[24..28], *b"data");
        assert_eq!(slot[28..128], [0; 100]);
        assert_eq!(core::mem::offset_of!(Log, subscribers), 16);
        assert_eq!(core::mem::offset_of!(Log, movement_sequence), 20);
        assert_eq!(core::mem::offset_of!(Log, layouts_ready), 52);
    }
}
