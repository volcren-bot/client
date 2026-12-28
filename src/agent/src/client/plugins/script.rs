use std::sync::atomic::{AtomicI32, Ordering};

use ipc::read::Memory;

use super::super::own::OwnMemory;

const SCRIPT_WORDS: usize = 23;
const OPS: usize = 5;
const INTS: usize = 8;
const STRINGS: usize = 11;
const LONGS: usize = 14;
const MAX_LENGTH: u64 = 4096;
const HELD: i32 = 1 << 30;

const INLINE_TEXT: usize = 23;
const LONG_TEXT: u64 = 1 << 63;

pub mod op {
    pub const RECTANGLE: i32 = 3;
    pub const TEXT: i32 = 4;
    pub const GRAPHIC: i32 = 5;

    pub const INT: i32 = 0;
    pub const STRING: i32 = 3;
    pub const JUMP: i32 = 6;
    pub const IF_EQUAL: i32 = 8;
    pub const RETURN: i32 = 21;
    pub const LOAD_LOCAL: i32 = 33;
    pub const STORE_LOCAL: i32 = 34;
    pub const VARBIT: i32 = 25;
    pub const CALL: i32 = 40;
    pub const STORE_CLIENT_INT: i32 = 43;
    pub const STORE_CLIENT_TEXT: i32 = 50;
    pub const CREATE: i32 = 100;
    pub const DELETE: i32 = 101;
    pub const DELETE_CHILDREN: i32 = 102;
    pub const FIND: i32 = 200;
    pub const SET_POSITION: i32 = 1000;
    pub const SET_SIZE: i32 = 1001;
    pub const SET_HIDDEN: i32 = 1003;
    pub const SET_BLOCKS_CLICKS: i32 = 1005;
    pub const SET_COLOR: i32 = 1101;
    pub const SET_FILLED: i32 = 1102;
    pub const SET_TRANSPARENCY: i32 = 1103;
    pub const SET_GRAPHIC: i32 = 1105;
    pub const SET_TILED: i32 = 1107;
    pub const SET_TEXT: i32 = 1112;
    pub const SET_FONT: i32 = 1113;
    pub const SET_TEXT_ALIGN: i32 = 1114;
    pub const SET_TEXT_SHADOW: i32 = 1115;
    pub const SET_OUTLINE: i32 = 1116;
    pub const SET_SPRITE_SHADOW: i32 = 1117;
    pub const SET_FLIPPED: i32 = 1119;
    pub const SET_ITEM: i32 = 1200;
    pub const SET_ITEM_WITHOUT_COUNT: i32 = 1205;
    pub const SET_ACTION: i32 = 1300;
    pub const SET_NAME: i32 = 1305;
    pub const ON_MOUSE_ENTER: i32 = 1403;
    pub const ON_MOUSE_LEAVE: i32 = 1404;
    pub const ON_CLICK: i32 = 1409;
    pub const ON_MOUSE_OVER: i32 = 1412;
    pub const PRESS: i32 = 2928;
    pub const ENUM_VALUE: i32 = 3408;
    pub const ADD: i32 = 4000;
    pub const SUBTRACT: i32 = 4001;
    pub const DIVIDE: i32 = 4003;
    pub const TEXT_WIDTH: i32 = 4109;
    pub const RECORD_FIELD: i32 = 6516;
    pub const PLAYER_NAME: i32 = 6900;
}

pub const TOOLTIP_SCRIPT: i32 = 6663;
const NO_COMPONENT: i32 = -1;

type TextSlot = [u8; INLINE_TEXT + 1];

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Int(i32),
    Text(Box<str>),
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Code(Vec<(i32, Value)>);

impl Code {
    pub fn op(&mut self, code: i32, value: i32) -> &mut Self {
        self.0.push((code, Value::Int(value)));
        self
    }

    pub fn run(&mut self, code: i32) -> &mut Self {
        self.op(code, 0)
    }

    pub fn int(&mut self, value: i32) -> &mut Self {
        self.op(op::INT, value)
    }

    pub fn ints(&mut self, values: &[i32]) -> &mut Self {
        for &value in values {
            self.int(value);
        }
        self
    }

    pub fn string(&mut self, text: &str) -> &mut Self {
        self.0.push((op::STRING, Value::Text(text.into())));
        self
    }

    pub fn size(&mut self, size: [i32; 2], modes: [i32; 2]) -> &mut Self {
        self.ints(&size).ints(&modes).run(op::SET_SIZE)
    }

    pub fn position(&mut self, at: [i32; 2], modes: [i32; 2]) -> &mut Self {
        self.ints(&at).ints(&modes).run(op::SET_POSITION)
    }

    pub fn when_equal(&mut self, value: i32, then: Self) -> &mut Self {
        self.int(value)
            .op(op::IF_EQUAL, 1)
            .op(op::JUMP, then.0.len() as i32);
        self.0.extend(then.0);
        self
    }

    pub fn create(&mut self, component: i32, kind: i32, slot: i32) -> &mut Self {
        self.ints(&[component, kind, slot, 0]).run(op::CREATE)
    }

    pub fn name(&mut self, name: &str) -> &mut Self {
        self.string(&format!("<col=ff9040>{name}</col>"))
            .run(op::SET_NAME)
    }

    pub fn action(&mut self, action: &str) -> &mut Self {
        self.int(1).string(action).run(op::SET_ACTION)
    }

    pub fn on_click(&mut self, script: i32) -> &mut Self {
        self.int(script).string("").run(op::ON_CLICK)
    }

    pub fn game_tooltip(&mut self, text: &str) -> &mut Self {
        self.int(TOOLTIP_SCRIPT)
            .string(&text.replace('\n', "<br>"))
            .string("")
            .ints(&[0, 0, NO_COMPONENT, NO_COMPONENT, 0, 0, 0, 1])
            .string("ssiiIIiiii")
            .run(op::ON_MOUSE_OVER)
    }

    #[cfg(test)]
    pub fn count(&self, kind: i32) -> usize {
        let creates = (0..self.0.len()).filter(|&at| self.created(at).is_some());
        creates
            .filter(|&at| self.0[at - 3] == (op::INT, Value::Int(kind)))
            .count()
    }

    fn created(&self, at: usize) -> Option<[i32; 2]> {
        match self.0.get(at.checked_sub(4)?..=at)? {
            [(op::INT, Value::Int(component)), _, (op::INT, Value::Int(slot)), _, (op::CREATE, _)] => {
                Some([*component, *slot])
            }
            _ => None,
        }
    }

    pub fn text_changes(&self, to: &Self) -> Option<Self> {
        if self.0.len() != to.0.len() {
            return None;
        }
        let mut changes = Self::default();
        let mut child = None;
        for (at, (before, after)) in self.0.iter().zip(&to.0).enumerate() {
            child = to.created(at).or(child);
            if before == after {
                continue;
            }
            let ((op::STRING, _), (op::STRING, Value::Text(text))) = (before, after) else {
                return None;
            };
            if to.0.get(at + 1)?.0 != op::SET_TEXT {
                return None;
            }
            let mut set = Self::default();
            set.string(text).run(op::SET_TEXT);
            changes.ints(&child?).run(op::FIND).when_equal(1, set);
        }
        Some(changes)
    }
}

fn read_all<const SIZE: usize, T>(
    address: u64,
    count: usize,
    convert: impl Fn([u8; SIZE]) -> T,
) -> Option<Vec<T>> {
    let mut bytes = vec![0; count * SIZE];
    OwnMemory.read(address, &mut bytes).then(|| {
        bytes
            .as_chunks::<SIZE>()
            .0
            .iter()
            .map(|&chunk| convert(chunk))
            .collect()
    })
}

fn inline_text(text: &str) -> TextSlot {
    let mut slot = [0; INLINE_TEXT + 1];
    slot[..text.len()].copy_from_slice(text.as_bytes());
    slot[INLINE_TEXT] = (INLINE_TEXT - text.len()) as u8;
    slot
}

fn text_slot(text: &str, long: &mut Vec<Box<[u8]>>) -> TextSlot {
    if text.len() <= INLINE_TEXT {
        return inline_text(text);
    }
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    let bytes = bytes.into_boxed_slice();
    let mut slot = [0; INLINE_TEXT + 1];
    slot[..8].copy_from_slice(&(bytes.as_ptr() as u64).to_le_bytes());
    slot[8..16].copy_from_slice(&(text.len() as u64).to_le_bytes());
    slot[16..].copy_from_slice(&(bytes.len() as u64 | LONG_TEXT).to_le_bytes());
    long.push(bytes);
    slot
}

#[derive(Clone)]
pub struct Script {
    words: [u64; SCRIPT_WORDS],
    ops: Vec<i32>,
    ints: Vec<i32>,
    strings: Vec<TextSlot>,
    longs: Vec<i64>,
}

impl Script {
    pub fn read(address: u64) -> Option<Self> {
        let words: [u64; SCRIPT_WORDS] = read_all(address, SCRIPT_WORDS, u64::from_le_bytes)?
            .try_into()
            .ok()?;
        let count = words[OPS];
        let counted = [OPS, INTS, STRINGS, LONGS]
            .iter()
            .all(|&array| words[array] == count && words[array + 1] != 0);
        if !counted || !(1..=MAX_LENGTH).contains(&count) {
            return None;
        }
        let count = count as usize;
        Some(Self {
            ops: read_all(words[OPS + 1], count, i32::from_le_bytes)?,
            ints: read_all(words[INTS + 1], count, i32::from_le_bytes)?,
            strings: read_all(words[STRINGS + 1], count, |bytes: TextSlot| bytes)?,
            longs: read_all(words[LONGS + 1], count, i64::from_le_bytes)?,
            words,
        })
    }

    pub fn fingerprint(&self) -> u64 {
        self.ops
            .iter()
            .zip(&self.ints)
            .flat_map(|(op, value)| [op.to_le_bytes(), value.to_le_bytes()])
            .flatten()
            .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
                (hash ^ byte as u64).wrapping_mul(0x100_0000_01b3)
            })
    }

    pub fn ends_at(&self, at: usize) -> bool {
        at + 1 == self.ops.len() && self.ops[at] == op::RETURN
    }

    pub fn set(&mut self, at: usize, code: i32, value: i32) {
        self.ops[at] = code;
        self.ints[at] = value;
    }

    pub fn share(&self) -> Shared<Built> {
        self.with(&Code::default())
    }

    pub fn only(&self, code: &Code) -> Shared<Built> {
        Self {
            words: self.words,
            ops: vec![op::RETURN],
            ints: vec![0],
            strings: vec![inline_text("")],
            longs: vec![0],
        }
        .with(code)
    }

    pub fn with(&self, code: &Code) -> Shared<Built> {
        let end = self.ops.len() - 1;
        let mut script = self.clone();
        let mut long = Vec::new();
        let (codes, values): (Vec<i32>, Vec<(i32, TextSlot)>) = code
            .0
            .iter()
            .map(|(code, value)| match value {
                Value::Int(value) => (*code, (*value, inline_text(""))),
                Value::Text(text) => (*code, (0, text_slot(text, &mut long))),
            })
            .unzip();
        let count = codes.len();
        script.ops.splice(end..end, codes);
        script
            .ints
            .splice(end..end, values.iter().map(|&(int, _)| int));
        script
            .strings
            .splice(end..end, values.iter().map(|&(_, text)| text));
        script.longs.splice(end..end, std::iter::repeat_n(0, count));
        let mut words = script.words;
        for (array, address) in [
            (OPS, script.ops.as_ptr() as u64),
            (INTS, script.ints.as_ptr() as u64),
            (STRINGS, script.strings.as_ptr() as u64),
            (LONGS, script.longs.as_ptr() as u64),
        ] {
            words[array] = script.ops.len() as u64;
            words[array + 1] = address;
        }
        Shared::new(Built {
            words,
            _arrays: script,
            _long: long,
        })
    }
}

#[repr(C)]
pub struct Built {
    words: [u64; SCRIPT_WORDS],
    _arrays: Script,
    _long: Vec<Box<[u8]>>,
}

#[repr(C)]
struct Counted<T> {
    vtable: u64,
    uses: AtomicI32,
    weak: AtomicI32,
    padding: [u64; 2],
    object: T,
}

pub struct Shared<T> {
    pair: Box<[u64; 2]>,
    counted: Box<Counted<T>>,
}

impl<T> Shared<T> {
    pub fn new(object: T) -> Self {
        let counted = Box::new(Counted {
            vtable: 0,
            uses: AtomicI32::new(HELD),
            weak: AtomicI32::new(HELD),
            padding: [0; 2],
            object,
        });
        Self {
            pair: Box::new([
                std::ptr::from_ref(&*counted) as u64,
                std::ptr::from_ref(&counted.object) as u64,
            ]),
            counted,
        }
    }

    pub fn pair(&self) -> *const [u64; 2] {
        &*self.pair
    }

    pub fn unused(&self) -> bool {
        self.counted.uses.load(Ordering::Acquire) == HELD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Script {
        Script {
            words: [0; SCRIPT_WORDS],
            ops: vec![op::CALL, op::RETURN],
            ints: vec![900, 0],
            strings: vec![inline_text(""); 2],
            longs: vec![0; 2],
        }
    }

    fn words(script: &Shared<Built>) -> [u64; SCRIPT_WORDS] {
        let [_, object] = unsafe { *script.pair() };
        unsafe { *(object as *const [u64; SCRIPT_WORDS]) }
    }

    #[test]
    fn added_code_runs_before_the_return() {
        let mut code = Code::default();
        code.int(7).string("hello");
        let built = base().with(&code);
        let read = Script::read(built.pair.as_ref()[1]).unwrap();
        assert_eq!(read.ops, [op::CALL, op::INT, op::STRING, op::RETURN]);
        assert_eq!(read.ints, [900, 7, 0, 0]);
        assert_eq!(read.strings[2], inline_text("hello"));
        assert_eq!(words(&built)[LONGS], 4);
        let alone = base().only(&code);
        assert_eq!(
            Script::read(alone.pair.as_ref()[1]).unwrap().ops,
            [op::INT, op::STRING, op::RETURN]
        );
    }

    #[test]
    fn only_changed_texts_are_set_again() {
        let drawn = |texts: [&str; 2], color: i32, name: &str| {
            let mut code = Code::default();
            for (slot, text) in (0..).zip(texts) {
                code.create(9, op::TEXT, slot)
                    .string(text)
                    .run(op::SET_TEXT)
                    .int(color)
                    .run(op::SET_COLOR);
            }
            code.name(name);
            code
        };
        let before = drawn(["Session", "00:01"], 5, "a");
        let mut set = Code::default();
        set.string("00:02").run(op::SET_TEXT);
        let mut wanted = Code::default();
        wanted.ints(&[9, 1]).run(op::FIND).when_equal(1, set);
        let changes = |after: Code| before.text_changes(&after);
        assert_eq!(changes(drawn(["Session", "00:02"], 5, "a")), Some(wanted));
        assert_eq!(changes(drawn(["Session", "00:02"], 6, "a")), None);
        assert_eq!(changes(drawn(["Session", "00:01"], 5, "b")), None);
        assert_eq!(changes(Code::default()), None);
    }

    #[test]
    fn a_condition_jumps_past_its_code() {
        let mut then = Code::default();
        then.int(5).string("shown");
        let mut code = Code::default();
        code.when_equal(1, then).int(9);
        let built = base().only(&code);
        let read = Script::read(built.pair.as_ref()[1]).unwrap();
        assert_eq!(
            read.ops,
            [
                op::INT,
                op::IF_EQUAL,
                op::JUMP,
                op::INT,
                op::STRING,
                op::INT,
                op::RETURN
            ]
        );
        assert_eq!(read.ints, [1, 1, 2, 5, 0, 9, 0]);
    }

    #[test]
    fn text_past_the_inline_room_is_pointed_at() {
        let text = "Not supported on this game version.";
        let mut long = Vec::new();
        assert_eq!(text_slot(&text[..23], &mut long)[23], 0);
        assert!(long.is_empty());
        let slot = text_slot(text, &mut long);
        assert_eq!(slot[23] & 0x80, 0x80);
        assert_eq!(slot[..8], (long[0].as_ptr() as u64).to_le_bytes());
        assert_eq!(slot[8..16], (text.len() as u64).to_le_bytes());
        assert_eq!(&long[0][..text.len()], text.as_bytes());
    }

    #[test]
    fn a_script_the_game_still_holds_is_in_use() {
        let built = base().share();
        assert!(built.unused());
        built.counted.uses.fetch_add(1, Ordering::SeqCst);
        assert!(!built.unused());
        built.counted.uses.fetch_sub(1, Ordering::SeqCst);
        assert!(built.unused());
    }
}
