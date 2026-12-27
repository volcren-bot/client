use std::sync::{
    atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering},
    Mutex, MutexGuard, PoisonError,
};

use decode::widgets::Widget;
use windows::Win32::UI::WindowsAndMessaging::{
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
};

const LEFT_BUTTON: usize = 1;
const WHEEL_NOTCH: i32 = 120;
const PRESS_LIFE_MS: u64 = 500;

pub struct Hand {
    at: AtomicU32,
    held: AtomicBool,
    wheel: AtomicI32,
}

pub static USER: Hand = Hand::new();
pub static SCRIPT: Hand = Hand::new();
static SCRIPT_PRESSED: AtomicBool = AtomicBool::new(false);
static APART: AtomicBool = AtomicBool::new(false);
static GRABBED: AtomicBool = AtomicBool::new(false);
static PRESS: Mutex<Option<Press>> = Mutex::new(None);

struct Press {
    at: [i32; 2],
    until: u64,
}

fn press() -> MutexGuard<'static, Option<Press>> {
    PRESS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn packed([x, y]: [i32; 2]) -> u32 {
    (y as u16 as u32) << 16 | x as u16 as u32
}

pub fn unpacked(at: u32) -> [i32; 2] {
    [at as i16 as i32, (at >> 16) as i16 as i32]
}

pub fn inside(area: &Widget, [x, y]: [i32; 2]) -> bool {
    (area.x..area.x + area.width).contains(&x) && (area.y..area.y + area.height).contains(&y)
}

pub fn is_press(message: u32) -> bool {
    matches!(message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK)
}

impl Hand {
    const fn new() -> Self {
        Self {
            at: AtomicU32::new(0),
            held: AtomicBool::new(false),
            wheel: AtomicI32::new(0),
        }
    }

    pub fn at(&self) -> [i32; 2] {
        unpacked(self.at.load(Ordering::Relaxed))
    }

    pub fn holds(&self) -> bool {
        self.held.load(Ordering::Relaxed)
    }

    pub fn over(&self, area: &Widget) -> bool {
        inside(area, self.at())
    }

    pub fn take_notches(&self) -> i32 {
        let notches = self.wheel.load(Ordering::Relaxed) / WHEEL_NOTCH;
        self.wheel
            .fetch_sub(notches * WHEEL_NOTCH, Ordering::Relaxed);
        notches
    }

    fn follow(&self, message: u32, wparam: usize, at: u32) {
        match message {
            WM_LBUTTONUP => self.held.store(false, Ordering::Relaxed),
            WM_MOUSEMOVE => self.at.store(at, Ordering::Relaxed),
            WM_MOUSEWHEEL => {
                self.wheel
                    .fetch_sub((wparam >> 16) as i16 as i32, Ordering::Relaxed);
            }
            _ if is_press(message) => {
                self.at.store(at, Ordering::Relaxed);
                self.held.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

pub fn on_script(message: u32, wparam: usize, at: u32) {
    SCRIPT.follow(message, wparam, at);
    if is_press(message) {
        SCRIPT_PRESSED.store(true, Ordering::Relaxed);
    }
}

pub fn on_user(message: u32, wparam: usize, at: u32, blocked: bool, now: u64) {
    USER.follow(message, wparam, at);
    if message == WM_MOUSEMOVE && wparam & LEFT_BUTTON == 0 {
        USER.held.store(false, Ordering::Relaxed);
    }
    APART.store(blocked, Ordering::Relaxed);
    if !is_press(message) {
        return;
    }
    if blocked {
        *press() = Some(Press {
            at: unpacked(at),
            until: now + PRESS_LIFE_MS,
        });
    } else {
        SCRIPT_PRESSED.store(false, Ordering::Relaxed);
    }
}

pub fn grabs(message: u32, wparam: usize, starts: impl FnOnce() -> bool) -> bool {
    if is_press(message) {
        let grabbed = starts();
        GRABBED.store(grabbed, Ordering::Relaxed);
        return grabbed;
    }
    let let_go = message == WM_MOUSEMOVE && wparam & LEFT_BUTTON == 0;
    if let_go || message == WM_LBUTTONUP {
        return GRABBED.swap(false, Ordering::Relaxed) && !let_go;
    }
    GRABBED.load(Ordering::Relaxed)
}

pub fn client_presser() -> &'static Hand {
    if SCRIPT_PRESSED.load(Ordering::Relaxed) {
        &SCRIPT
    } else {
        &USER
    }
}

pub fn take_press(now: u64) -> Option<[i32; 2]> {
    let press = press().take()?;
    (now < press.until).then_some(press.at)
}

pub fn apart() -> bool {
    APART.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grab_lasts_from_the_press_to_the_release() {
        assert!(!grabs(WM_LBUTTONDOWN, 1, || false));
        assert!(!grabs(WM_MOUSEMOVE, 1, || true));
        assert!(!grabs(WM_LBUTTONUP, 0, || true));

        assert!(grabs(WM_LBUTTONDOWN, 1, || true));
        assert!(grabs(WM_MOUSEMOVE, 1, || false));
        assert!(grabs(WM_MOUSEWHEEL, 1, || false));
        assert!(grabs(WM_LBUTTONUP, 0, || false));
        assert!(!grabs(WM_MOUSEMOVE, 0, || false));

        assert!(grabs(WM_LBUTTONDOWN, 1, || true));
        assert!(!grabs(WM_MOUSEMOVE, 0, || false));
        assert!(!grabs(WM_MOUSEMOVE, 1, || false));
    }

    #[test]
    fn the_users_mouse_stays_apart_from_the_scripts() {
        let user = packed([-3, 40]);
        on_script(WM_LBUTTONDOWN, 1, packed([500, 600]));
        assert!(std::ptr::eq(client_presser(), &SCRIPT));
        on_user(WM_LBUTTONDOWN, 1, user, true, 1000);
        assert!(std::ptr::eq(client_presser(), &SCRIPT));
        assert_eq!((SCRIPT.at(), USER.at()), ([500, 600], [-3, 40]));
        assert!(apart());
        assert_eq!(take_press(1100), Some([-3, 40]));
        assert_eq!(take_press(1100), None);

        on_script(WM_LBUTTONUP, 0, 0);
        assert!(USER.holds() && !SCRIPT.holds());
        on_user(WM_MOUSEMOVE, 0, user, true, 1200);
        assert!(!USER.holds());

        on_user(WM_LBUTTONDOWN, 1, user, true, 2000);
        assert_eq!(take_press(2000 + PRESS_LIFE_MS), None);

        on_user(WM_LBUTTONDOWN, 1, user, false, 3000);
        assert!(std::ptr::eq(client_presser(), &USER));
        assert_eq!((take_press(3000), apart()), (None, false));

        on_user(WM_MOUSEWHEEL, (-300_i16 as u16 as usize) << 16, 0, true, 0);
        assert_eq!((USER.take_notches(), SCRIPT.take_notches()), (2, 0));
        assert_eq!(USER.take_notches(), 0);
    }
}
