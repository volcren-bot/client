use std::{
    cell::RefCell,
    sync::{Mutex, PoisonError},
};

use decode::state::varp;

use super::{
    super::{definitions, own::OwnMemory},
    script::{op, Code},
    strip::layout,
};

const ANSWER_INT: i32 = 1_500_000;
const ANSWER_TEXT: i32 = ANSWER_INT + 1;
const ANSWER_END: i32 = ANSWER_INT + 2;
const LOOKUP_NAME: i32 = ANSWER_INT + 3;

const POPOUT_VARBIT: u32 = 13090;
const NO_BREAK_SPACE: char = '\u{a0}';

type Work = Box<dyn FnOnce(&Game) + Send>;

static WORK: Mutex<Vec<Work>> = Mutex::new(Vec::new());
static LOOKED_UP: Mutex<Option<String>> = Mutex::new(None);

thread_local! {
    static ANSWERS: RefCell<Option<Answers>> = const { RefCell::new(None) };
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Row {
    pub ints: Vec<i32>,
    pub texts: Vec<String>,
}

impl Row {
    pub fn int(&self, index: usize) -> i32 {
        self.ints.get(index).copied().unwrap_or(0)
    }

    pub fn text(&self) -> &str {
        self.texts.first().map_or("", String::as_str)
    }
}

#[derive(Default)]
struct Answers {
    rows: Vec<Row>,
    row: Row,
}

impl Answers {
    fn end_row(&mut self) {
        let mut row = std::mem::take(&mut self.row);
        row.ints.reverse();
        row.texts.reverse();
        self.rows.push(row);
    }
}

#[derive(Default)]
pub struct Ask {
    code: Code,
    rows: usize,
}

impl Ask {
    pub fn row(&mut self, ints: usize, texts: usize, code: impl FnOnce(&mut Code)) -> &mut Self {
        code(&mut self.code);
        for _ in 0..ints {
            self.code.op(op::STORE_CLIENT_INT, ANSWER_INT);
        }
        for _ in 0..texts {
            self.code.op(op::STORE_CLIENT_TEXT, ANSWER_TEXT);
        }
        self.code.int(0).op(op::STORE_CLIENT_INT, ANSWER_END);
        self.rows += 1;
        self
    }

    pub fn number(&mut self, code: impl FnOnce(&mut Code)) -> &mut Self {
        self.row(1, 0, code)
    }

    pub fn text(&mut self, code: impl FnOnce(&mut Code)) -> &mut Self {
        self.row(0, 1, code)
    }
}

pub struct Game<'a>(&'a dyn Fn(Code));

impl<'a> Game<'a> {
    pub fn new(run: &'a dyn Fn(Code)) -> Self {
        Self(run)
    }

    pub fn run(&self, code: Code) {
        (self.0)(code);
    }

    pub fn ask(&self, ask: Ask) -> Option<Vec<Row>> {
        ANSWERS.set(Some(Answers::default()));
        self.run(ask.code);
        let answers = ANSWERS.take()?;
        (answers.rows.len() == ask.rows).then_some(answers.rows)
    }

    pub fn is_on(&self, varbit: i32) -> Option<bool> {
        let mut ask = Ask::default();
        ask.number(|code| {
            code.op(op::VARBIT, varbit);
        });
        Some(self.ask(ask)?[0].int(0) == 1)
    }

    pub fn ask_each<T>(&self, of: &[T], mut add: impl FnMut(&mut Ask, &T)) -> Option<Vec<Row>> {
        let mut ask = Ask::default();
        for one in of {
            add(&mut ask, one);
        }
        self.ask(ask)
    }
}

pub fn take_int(index: i32, value: i32) -> bool {
    if !(ANSWER_INT..=LOOKUP_NAME).contains(&index) {
        return false;
    }
    ANSWERS.with_borrow_mut(|answers| {
        let Some(answers) = answers else {
            return;
        };
        match index {
            ANSWER_INT => answers.row.ints.push(value),
            ANSWER_END => answers.end_row(),
            _ => {}
        }
    });
    true
}

pub fn take_text(index: i32, text: impl FnOnce() -> Option<Vec<u8>>) -> bool {
    if !(ANSWER_INT..=LOOKUP_NAME).contains(&index) {
        return false;
    }
    let text = String::from_utf8_lossy(&text().unwrap_or_default()).into_owned();
    if index == LOOKUP_NAME {
        *LOOKED_UP.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(text.replace(NO_BREAK_SPACE, " "));
        return true;
    }
    ANSWERS.with_borrow_mut(|answers| {
        if let Some(answers) = answers {
            answers.row.texts.push(text);
        }
    });
    true
}

pub fn looked_up() -> Option<String> {
    let mut name = LOOKED_UP.lock().unwrap_or_else(PoisonError::into_inner);
    name.take()
}

pub fn lookup_code() -> Code {
    let mut code = Code::default();
    code.run(op::PLAYER_NAME)
        .op(op::STORE_CLIENT_TEXT, LOOKUP_NAME);
    code
}

pub fn later(work: impl FnOnce(&Game) + Send + 'static) {
    let mut waiting = WORK.lock().unwrap_or_else(PoisonError::into_inner);
    waiting.push(Box::new(work));
}

pub fn work(game: &Game) -> bool {
    let waiting = std::mem::take(&mut *WORK.lock().unwrap_or_else(PoisonError::into_inner));
    let worked = !waiting.is_empty();
    for work in waiting {
        work(game);
    }
    worked
}

fn varbit(id: u32) -> Option<i32> {
    let bits = definitions::get().ok()?.varbits.get(&id)?;
    Some(bits.value(varp(&OwnMemory, layout()?, bits.varp as usize)?))
}

pub fn server_panel() -> Option<i32> {
    varbit(POPOUT_VARBIT).filter(|&open| open != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_come_back_in_the_order_they_were_asked() {
        let run = |_: Code| {
            for (index, value) in [(ANSWER_INT, 7), (ANSWER_INT, 995), (ANSWER_END, 0)] {
                assert!(take_int(index, value));
            }
            assert!(take_text(ANSWER_TEXT, || Some(
                "Big\u{a0}bones".as_bytes().to_vec()
            )));
            assert!(take_int(ANSWER_END, 0));
        };
        let game = Game::new(&run);
        let mut ask = Ask::default();
        ask.row(2, 0, |_| {}).text(|_| {});
        let rows = game.ask(ask).unwrap();
        assert_eq!(rows[0].ints, [995, 7]);
        assert_eq!(rows[1].text(), "Big\u{a0}bones");
        assert!(take_text(LOOKUP_NAME, || Some("Big\u{a0}bones".into())));
        assert_eq!(looked_up().as_deref(), Some("Big bones"));
    }

    #[test]
    fn a_script_that_stops_early_gives_no_answer() {
        let game = Game::new(&|_| {});
        let mut ask = Ask::default();
        ask.number(|_| {});
        assert_eq!(game.ask(ask), None);
        assert!(!take_int(1234, 0));
    }
}
