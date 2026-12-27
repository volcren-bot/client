use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Mutex, PoisonError,
};

use super::{
    game::{Ask, Game},
    runs::{Gains, Run, Tracked},
    skills::SKILLS,
};

pub const STATS_CHANGED: i32 = 5451;
pub const GOAL_CHANGED: i32 = 5538;
const OWN_NAME: i32 = 5015;
const SKILL_XP: i32 = 3307;

static UNREAD: AtomicBool = AtomicBool::new(false);
static VERSION: AtomicU32 = AtomicU32::new(0);

static UNREADABLE: AtomicBool = AtomicBool::new(false);

static STATE: Mutex<Tracked<Experience>> = Mutex::new(Tracked::new());

struct Read {
    owner: String,
    xp: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gain {
    pub skill: i32,
    pub from: i32,
    pub to: i32,
}

#[derive(Clone, Default)]
pub struct Experience {
    owner: String,
    first: Vec<i32>,
    latest: Vec<i32>,
}

impl Gains for Experience {
    fn is_empty(&self) -> bool {
        self.gains().is_empty()
    }
}

impl Experience {
    fn update(&mut self, read: Read) {
        if self.owner != read.owner {
            self.owner = read.owner;
            self.first.clone_from(&read.xp);
        }
        self.latest = read.xp;
    }

    pub fn gains(&self) -> Vec<Gain> {
        let mut gains: Vec<Gain> = (0..)
            .zip(self.first.iter().zip(&self.latest))
            .filter(|(_, (from, to))| to > from)
            .map(|(skill, (&from, &to))| Gain { skill, from, to })
            .collect();
        gains.sort_by_key(|gain| std::cmp::Reverse(gain.to - gain.from));
        gains
    }
}

fn state<T>(with: impl FnOnce(&mut Tracked<Experience>) -> T) -> T {
    with(&mut STATE.lock().unwrap_or_else(PoisonError::into_inner))
}

fn read(game: &Game) -> Option<Read> {
    let mut ask = Ask::default();
    ask.text(|code| {
        code.run(OWN_NAME);
    });
    for skill in 0..SKILLS {
        ask.number(|code| {
            code.int(skill).run(SKILL_XP);
        });
    }
    let rows = game.ask(ask)?;
    let (owner, skills) = rows.split_first()?;
    let read = Read {
        owner: owner.text().to_owned(),
        xp: skills.iter().map(|row| row.int(0)).collect(),
    };
    let logged_in = !read.owner.is_empty() && read.xp.iter().any(|&xp| xp > 0);
    logged_in.then_some(read)
}

fn changed() {
    VERSION.fetch_add(1, Ordering::Relaxed);
}

pub fn version() -> u32 {
    VERSION.load(Ordering::Relaxed)
}

pub fn on_script(id: i32) {
    if [STATS_CHANGED, GOAL_CHANGED].contains(&id) {
        UNREAD.store(true, Ordering::Relaxed);
        changed();
    }
}

pub fn follow(game: &Game) {
    if UNREAD.swap(false, Ordering::Relaxed) {
        update(game);
    }
}

pub fn retry(game: &Game) {
    if UNREADABLE.load(Ordering::Relaxed) {
        update(game);
    }
}

fn update(game: &Game) {
    state(|state| {
        let Some(live) = state.live() else {
            UNREADABLE.store(false, Ordering::Relaxed);
            return;
        };
        let read = read(game);
        UNREADABLE.store(read.is_none(), Ordering::Relaxed);
        if let Some(read) = read {
            live.update(read);
            changed();
        }
    });
}

pub fn start(now: u64) {
    state(|state| state.start(now));
    UNREAD.store(true, Ordering::Relaxed);
    changed();
}

pub fn end(game: &Game, now: u64) {
    update(game);
    state(|state| state.end(now));
    changed();
}

pub fn shown() -> Option<Run<Experience>> {
    state(|state| state.shown())
}

pub fn dismiss() {
    state(Tracked::dismiss);
    changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(owner: &str, xp: &[i32]) -> Read {
        Read {
            owner: owner.into(),
            xp: xp.to_vec(),
        }
    }

    #[test]
    fn gains_count_from_the_first_read_of_the_same_account() {
        let mut run = Experience::default();
        assert!(run.gains().is_empty());
        run.update(read("one", &[100, 50, 7]));
        run.update(read("one", &[110, 80, 7]));
        let gain = |skill, from, to| Gain { skill, from, to };
        assert_eq!(run.gains(), [gain(1, 50, 80), gain(0, 100, 110)]);
        run.update(read("two", &[900, 900, 900]));
        assert!(run.gains().is_empty());
        run.update(read("two", &[900, 900, 905]));
        assert_eq!(run.gains(), [gain(2, 900, 905)]);
    }
}
