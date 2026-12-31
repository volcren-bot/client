use std::{
    ops::RangeInclusive,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};

use super::super::agent_log::now_ms;

const BLINK_MS: u64 = 500;
const SETTLE_MS: u64 = 500;

static FIELD: Mutex<Option<Field>> = Mutex::new(None);
static KEYS: Mutex<Vec<Key>> = Mutex::new(Vec::new());
static SENT: Mutex<Option<Sent>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static TAKEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Char(char),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Enter,
    Escape,
    Mouse,
}

impl Key {
    fn from_code(code: usize) -> Option<Self> {
        Some(match code {
            0x08 => Self::Backspace,
            0x09 | 0x0d => Self::Enter,
            0x1b => Self::Escape,
            0x23 => Self::End,
            0x24 => Self::Home,
            0x25 => Self::Left,
            0x27 => Self::Right,
            0x2e => Self::Delete,
            _ => return None,
        })
    }
}

#[derive(Clone)]
pub enum Change {
    Text(usize, Arc<dyn Fn(&str) + Send + Sync>),
    Digits(usize, Arc<dyn Fn(&str) + Send + Sync>),
    Number(RangeInclusive<i32>, Arc<dyn Fn(i32) + Send + Sync>),
}

#[derive(Clone)]
pub struct Edit {
    pub name: String,
    pub text: String,
    pub change: Change,
    pub entered: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Edit {
    pub fn shown(&self, text: &str) -> String {
        match self.change {
            Change::Digits(..) => "*".repeat(text.len()),
            _ => text.to_owned(),
        }
    }
}

struct Field {
    edit: Edit,
    before: String,
    caret: usize,
    selected: bool,
    child: i32,
    touched: u64,
}

struct Sent {
    name: String,
    value: i32,
    at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    pub text: String,
    pub caret: usize,
    pub caret_shows: bool,
    pub selected: bool,
}

impl Field {
    fn new(edit: Edit) -> Self {
        Self {
            before: edit.text.clone(),
            caret: edit.text.len(),
            selected: matches!(edit.change, Change::Number(..)) && !edit.text.is_empty(),
            child: 0,
            touched: now_ms(),
            edit,
        }
    }

    fn accepts(&self, letter: char) -> bool {
        match &self.edit.change {
            Change::Text(..) => true,
            Change::Digits(..) => letter.is_ascii_digit(),
            Change::Number(range, _) => {
                let first = self.selected || self.caret == 0;
                letter.is_ascii_digit() || letter == '-' && *range.start() < 0 && first
            }
        }
    }

    fn longest(&self) -> usize {
        match &self.edit.change {
            Change::Text(longest, _) | Change::Digits(longest, _) => *longest,
            Change::Number(range, _) => {
                let [low, high] = [range.start(), range.end()].map(|end| end.to_string().len());
                low.max(high)
            }
        }
    }

    fn erase_selected(&mut self) -> bool {
        let erased = std::mem::take(&mut self.selected);
        if erased {
            self.edit.text.clear();
            self.caret = 0;
        }
        erased
    }

    fn press(&mut self, key: Key) -> bool {
        match key {
            Key::Char(letter) => {
                if !self.accepts(letter) {
                    return false;
                }
                self.erase_selected();
                if self.edit.text.len() < self.longest() {
                    self.edit.text.insert(self.caret, letter);
                    self.caret += 1;
                }
            }
            Key::Backspace if !self.erase_selected() && self.caret > 0 => {
                self.caret -= 1;
                self.edit.text.remove(self.caret);
            }
            Key::Delete if !self.erase_selected() && self.caret < self.edit.text.len() => {
                self.edit.text.remove(self.caret);
            }
            Key::Left => self.caret = self.caret.saturating_sub(1),
            Key::Right => self.caret = (self.caret + 1).min(self.edit.text.len()),
            Key::Home => self.caret = 0,
            Key::End => self.caret = self.edit.text.len(),
            Key::Escape => {
                self.edit.text.clone_from(&self.before);
                self.caret = self.edit.text.len();
                return true;
            }
            Key::Enter | Key::Mouse => return true,
            Key::Backspace | Key::Delete => {}
        }
        self.selected = false;
        false
    }

    fn number(&self, range: &RangeInclusive<i32>) -> Option<i32> {
        if self.edit.text == self.before {
            return None;
        }
        let typed: i64 = self.edit.text.parse().ok()?;
        Some(typed.clamp((*range.start()).into(), (*range.end()).into()) as i32)
    }
}

fn locked<T>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn on_key(code: usize, repeated: bool, synthetic: bool) -> bool {
    let active = active();
    let taken = !synthetic && (active || repeated && TAKEN.load(Ordering::Relaxed));
    TAKEN.store(taken, Ordering::Relaxed);
    if taken && active {
        locked(&KEYS).extend(Key::from_code(code));
    }
    taken
}

pub fn on_char(code: usize) -> bool {
    let taken = TAKEN.load(Ordering::Relaxed);
    if taken && active() {
        let letter = u8::try_from(code).ok().map(char::from);
        locked(&KEYS).extend(
            letter
                .filter(|letter| matches!(letter, ' '..='~'))
                .map(Key::Char),
        );
    }
    taken
}

pub fn on_mouse_down() {
    if active() {
        locked(&KEYS).push(Key::Mouse);
    }
}

pub fn start(edit: &Edit) {
    let mut field = locked(&FIELD);
    if field
        .as_ref()
        .is_some_and(|field| field.edit.name == edit.name)
    {
        return;
    }
    locked(&KEYS).clear();
    *field = Some(Field::new(edit.clone()));
    ACTIVE.store(true, Ordering::Relaxed);
}

pub fn stop() {
    ACTIVE.store(false, Ordering::Relaxed);
    locked(&FIELD).take();
}

pub fn child() -> Option<i32> {
    locked(&FIELD).as_ref().map(|field| field.child)
}

pub fn run(on_edit: impl Fn() -> bool) -> bool {
    let keys = std::mem::take(&mut *locked(&KEYS));
    let mut used = false;
    for key in keys {
        if key == Key::Mouse && on_edit() {
            continue;
        }
        used = true;
        let mut slot = locked(&FIELD);
        let Some(field) = slot.as_mut() else {
            break;
        };
        let text = field.edit.text.clone();
        let leaves = field.press(key);
        field.touched = now_ms();
        let edit = field.edit.clone();
        let number = match &edit.change {
            Change::Number(range, _) if leaves => field.number(range),
            _ => None,
        };
        drop(slot);
        let entered = edit.entered.as_ref().filter(|_| key == Key::Enter);
        match &edit.change {
            Change::Text(_, change) | Change::Digits(_, change) if edit.text != text => {
                change(&edit.text)
            }
            Change::Number(_, change) => {
                if let Some(value) = number {
                    send(&edit.name, value, change.as_ref());
                }
            }
            Change::Text(..) | Change::Digits(..) => {}
        }
        if leaves {
            stop();
        }
        if let Some(entered) = entered {
            entered();
        }
    }
    used
}

pub fn send(name: &str, value: i32, change: &dyn Fn(i32)) {
    *locked(&SENT) = Some(Sent {
        name: name.to_owned(),
        value,
        at: now_ms(),
    });
    change(value);
}

pub fn latest(name: &str, drawn: i32) -> i32 {
    let mut sent = locked(&SENT);
    match sent.as_ref().filter(|sent| sent.name == name) {
        Some(last) if last.value != drawn && now_ms() - last.at < SETTLE_MS => last.value,
        Some(_) => {
            sent.take();
            drawn
        }
        None => drawn,
    }
}

pub fn draw(edit: &Edit, child: i32) -> Option<Typed> {
    let mut slot = locked(&FIELD);
    let field = slot.as_mut().filter(|field| field.edit.name == edit.name)?;
    field.child = child;
    field.edit.change = edit.change.clone();
    Some(Typed {
        text: field.edit.text.clone(),
        caret: field.caret,
        caret_shows: ((now_ms() - field.touched) / BLINK_MS).is_multiple_of(2),
        selected: field.selected,
    })
}

#[cfg(test)]
mod tests {
    use ipc::plugins::MAX_TEXT;

    use super::*;

    fn field(text: &str, change: Change) -> Field {
        Field::new(Edit {
            name: "field".into(),
            text: text.into(),
            change,
            entered: None,
        })
    }

    fn number(text: &str, range: RangeInclusive<i32>) -> Field {
        field(text, Change::Number(range, Arc::new(|_| {})))
    }

    fn typed(field: &mut Field, text: &str) {
        for letter in text.chars() {
            assert!(!field.press(Key::Char(letter)));
        }
    }

    #[test]
    fn letters_go_in_and_out_at_the_caret() {
        let mut field = field("ore", Change::Text(MAX_TEXT, Arc::new(|_| {})));
        typed(&mut field, "s");
        field.press(Key::Home);
        typed(&mut field, "tin ");
        assert_eq!((&*field.edit.text, field.caret), ("tin ores", 4));
        field.press(Key::Backspace);
        field.press(Key::Delete);
        assert_eq!((&*field.edit.text, field.caret), ("tinres", 3));
        field.press(Key::End);
        field.press(Key::Delete);
        field.press(Key::Right);
        field.press(Key::Left);
        assert_eq!((&*field.edit.text, field.caret), ("tinres", 5));
        assert!(field.press(Key::Escape));
        assert_eq!(field.edit.text, "ore");
        typed(&mut field, &"x".repeat(MAX_TEXT * 2));
        assert_eq!(field.edit.text.len(), MAX_TEXT);
    }

    #[test]
    fn a_number_is_replaced_by_typing_and_kept_in_its_range() {
        let range = 2..=126;
        let mut field = number("76", range.clone());
        typed(&mut field, "x");
        assert_eq!(field.edit.text, "76");
        assert_eq!(field.number(&range), None);
        let mut field = number("76", range.clone());
        typed(&mut field, "9-9");
        assert_eq!(field.edit.text, "99");
        assert_eq!(field.number(&range), Some(99));
        typed(&mut field, "9999");
        assert_eq!(field.number(&range), Some(126));
        for _ in 0..3 {
            field.press(Key::Backspace);
        }
        assert_eq!(field.number(&range), None);
        let mut below = number("5", -20..=20);
        typed(&mut below, "-7");
        assert_eq!(below.number(&(-20..=20)), Some(-7));
    }

    #[test]
    fn a_pin_takes_only_digits_and_is_never_shown() {
        let mut field = field("", Change::Digits(4, Arc::new(|_| {})));
        typed(&mut field, "1a2-345");
        assert_eq!(field.edit.text, "1234");
        assert_eq!(field.edit.shown(&field.edit.text), "****");
    }

    #[test]
    fn a_typed_key_reaches_the_field_and_not_the_client() {
        static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
        assert!(!on_key(0x41, false, false) && !on_char(0x61));
        let edit = Edit {
            name: "search".into(),
            text: String::new(),
            change: Change::Text(
                MAX_TEXT,
                Arc::new(|text| SEEN.lock().unwrap().push(text.into())),
            ),
            entered: Some(Arc::new(|| SEEN.lock().unwrap().push("entered".into()))),
        };
        start(&edit);
        assert!(!on_key(0x42, false, true) && !on_char(0x62));
        assert!(on_key(0x41, false, false) && on_char(0x61));
        on_mouse_down();
        assert!(run(|| true));
        assert_eq!(draw(&edit, 7).map(|typed| typed.text), Some("a".into()));
        assert_eq!(child(), Some(7));
        assert!(on_key(0x0d, false, false));
        assert!(run(|| true));
        assert!(!active() && draw(&edit, 7).is_none());
        assert!(on_char(0x0d));
        assert!(on_key(0x0d, true, false) && on_char(0x0d));
        assert!(!on_key(0x0d, false, false) && !on_char(0x0d));
        assert_eq!(*SEEN.lock().unwrap(), ["a", "entered"]);
    }

    #[test]
    fn a_sent_number_shows_until_the_plugin_draws_it() {
        send("level", 50, &|_| {});
        assert_eq!(latest("other", 10), 10);
        assert_eq!(latest("level", 10), 50);
        assert_eq!(latest("level", 50), 50);
        assert_eq!(latest("level", 10), 10);
    }
}
