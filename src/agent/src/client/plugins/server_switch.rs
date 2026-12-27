use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{
    mount,
    strip::{now_ms, ENTRIES_ID},
};

pub const GROUND_ITEMS_SWITCH: i32 = 650 << 16 | 70;
const LOOKUP_SWITCH: i32 = 894 << 16 | 18;
const LOOT_TOOLS_SLOT: i32 = 1;
const HISCORES_SLOT: i32 = 2;
const PRESS_GAP_MS: u64 = 250;
const REPLY_MS: u64 = 700;
const TIMEOUT_MS: u64 = 4000;

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Open,
    Flip,
    Close,
    Return,
}

#[derive(Clone, Copy)]
struct Flip {
    switch: [i32; 2],
    slot: i32,
    step: Step,
    at: u64,
    until: u64,
}

pub enum Next {
    Press([i32; 2]),
    Return(i32),
}

static FLIP: Mutex<Option<Flip>> = Mutex::new(None);

fn flip() -> MutexGuard<'static, Option<Flip>> {
    FLIP.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn on_click(component: i32, child: i32) {
    let slot = match component {
        GROUND_ITEMS_SWITCH => LOOT_TOOLS_SLOT,
        LOOKUP_SWITCH => HISCORES_SLOT,
        _ => return,
    };
    let now = now_ms();
    flip().get_or_insert(Flip {
        switch: [component, child],
        slot,
        step: Step::Open,
        at: now,
        until: now + TIMEOUT_MS,
    });
}

pub fn running() -> bool {
    flip().is_some()
}

pub fn stop() {
    *flip() = None;
}

fn advance(flip: &mut Flip, open: i32, mounted: bool, now: u64) -> Option<Next> {
    let Flip {
        switch, slot, step, ..
    } = *flip;
    let ours = open == slot + 1 && !mounted;
    let entry = [ENTRIES_ID, slot];
    let mut press = |target, next, wait| {
        flip.step = next;
        flip.at = now + wait;
        Some(Next::Press(target))
    };
    match step {
        Step::Open => press(entry, Step::Flip, PRESS_GAP_MS),
        Step::Flip if ours => press(switch, Step::Close, REPLY_MS),
        Step::Close if ours => press(entry, Step::Return, 0),
        Step::Return if open == 0 => Some(Next::Return(slot)),
        _ => None,
    }
}

pub fn next() -> Option<Next> {
    let mut running = flip();
    let current = running.as_mut()?;
    let now = now_ms();
    if now >= current.until {
        *running = None;
        return None;
    }
    if now < current.at {
        return None;
    }
    let next = advance(current, mount::server_open()?, mount::mounted(), now);
    if matches!(next, Some(Next::Return(_))) {
        *running = None;
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flips_a_switch_while_the_server_owns_the_panel() {
        let mut flip = Flip {
            switch: [LOOKUP_SWITCH, 0],
            slot: HISCORES_SLOT,
            step: Step::Open,
            at: 0,
            until: TIMEOUT_MS,
        };
        let entry = [ENTRIES_ID, HISCORES_SLOT];
        let mut run = |open, mounted| match advance(&mut flip, open, mounted, 0) {
            Some(Next::Press(target)) => Some(target),
            Some(Next::Return(slot)) => Some([slot; 2]),
            None => None,
        };
        assert_eq!(run(0, true), Some(entry));
        assert_eq!(run(0, true), None);
        assert_eq!(run(3, true), None);
        assert_eq!(run(3, false), Some([LOOKUP_SWITCH, 0]));
        assert_eq!(run(3, false), Some(entry));
        assert_eq!(run(3, false), None);
        assert_eq!(run(0, false), Some([HISCORES_SLOT; 2]));
    }
}
