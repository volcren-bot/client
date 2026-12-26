use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};

use super::{
    script::{op, Code},
    strip::{now_ms, NONE},
};

const LOOT_SETTINGS: i32 = 650 << 16 | 28;
const HISCORES_SETTINGS: i32 = 894 << 16 | 11;
const ALL_SETTINGS: i32 = 116 << 16 | 32;
const SEARCH_BOX: i32 = 134 << 16 | 11;

const OPENED_SCRIPT: i32 = 3826;
const SEARCH_SCRIPT: i32 = 5968;
const SEARCHES: [&str; 3] = ["Loot Tracker", "Ground Items", "Hiscores"];
const OPEN_TIMEOUT_MS: u64 = 3000;

static CLICKED: AtomicI32 = AtomicI32::new(NONE);
static SEARCH: AtomicUsize = AtomicUsize::new(0);
static PRESSED_UNTIL: AtomicU64 = AtomicU64::new(0);
static OPENED: AtomicBool = AtomicBool::new(false);

pub fn on_click(component: i32) {
    if matches!(component, LOOT_SETTINGS | HISCORES_SETTINGS) {
        CLICKED.store(component, Ordering::Release);
    }
}

pub fn on_script(id: i32) {
    if id == OPENED_SCRIPT && now_ms() < PRESSED_UNTIL.load(Ordering::Relaxed) {
        OPENED.store(true, Ordering::Release);
    }
}

pub fn has_work() -> bool {
    CLICKED.load(Ordering::Acquire) != NONE || OPENED.load(Ordering::Acquire)
}

pub fn work(ground_items_shown: bool) -> Code {
    let mut code = Code::default();
    if OPENED.swap(false, Ordering::AcqRel) {
        PRESSED_UNTIL.store(0, Ordering::Relaxed);
        code.string(SEARCHES[SEARCH.load(Ordering::Relaxed)])
            .op(op::CALL, SEARCH_SCRIPT);
        code.ints(&[SEARCH_BOX, -1, 1]).run(op::PRESS);
    }
    let clicked = CLICKED.swap(NONE, Ordering::AcqRel);
    if clicked == NONE {
        return code;
    }
    let search = match clicked {
        HISCORES_SETTINGS => 2,
        LOOT_SETTINGS if !ground_items_shown => 0,
        _ => 1,
    };
    SEARCH.store(search, Ordering::Relaxed);
    PRESSED_UNTIL.store(now_ms() + OPEN_TIMEOUT_MS, Ordering::Relaxed);
    code.ints(&[ALL_SETTINGS, -1, 1]).run(op::PRESS);
    code
}
