use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex, PoisonError,
};

use super::{
    script::{op, Code},
    strip::now_ms,
};

const ALL_SETTINGS: i32 = 116 << 16 | 32;
const SEARCH_BOX: i32 = 134 << 16 | 11;

const OPENED_SCRIPT: i32 = 3826;
const SEARCH_SCRIPT: i32 = 5968;
const OPEN_TIMEOUT_MS: u64 = 3000;

static WANTED: Mutex<Option<&str>> = Mutex::new(None);
static SEARCH: Mutex<&str> = Mutex::new("");
static PRESSED_UNTIL: AtomicU64 = AtomicU64::new(0);
static OPENED: AtomicBool = AtomicBool::new(false);

pub fn open(search: &'static str) {
    *WANTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(search);
}

pub fn on_script(id: i32) {
    if id == OPENED_SCRIPT && now_ms() < PRESSED_UNTIL.load(Ordering::Relaxed) {
        OPENED.store(true, Ordering::Release);
    }
}

pub fn has_work() -> bool {
    OPENED.load(Ordering::Acquire)
        || WANTED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
}

pub fn work() -> Code {
    let mut code = Code::default();
    let mut search = SEARCH.lock().unwrap_or_else(PoisonError::into_inner);
    if OPENED.swap(false, Ordering::AcqRel) {
        PRESSED_UNTIL.store(0, Ordering::Relaxed);
        code.string(&search).op(op::CALL, SEARCH_SCRIPT);
        code.ints(&[SEARCH_BOX, -1, 1]).run(op::PRESS);
    }
    let wanted = WANTED.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(wanted) = wanted {
        *search = wanted;
        PRESSED_UNTIL.store(now_ms() + OPEN_TIMEOUT_MS, Ordering::Relaxed);
        code.ints(&[ALL_SETTINGS, -1, 1]).run(op::PRESS);
    }
    code
}
