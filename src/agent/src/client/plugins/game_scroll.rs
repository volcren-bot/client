use std::sync::{Mutex, MutexGuard, PoisonError};

use decode::widgets::ScrollBar;

use super::script::{op, Code};

pub const WHEEL_SCRIPT: i32 = 36;
const SCROLL_SCRIPT: i32 = 37;
const THUMB: i32 = 1;
const ARROW: i32 = 16;
const ARROW_STEP: i32 = 4;
const SMALLEST_THUMB: i32 = 10;
const REPEAT_MS: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Grip {
    Arrow(i32),
    Thumb(i32),
}

struct Held {
    parts: [i32; 2],
    grip: Grip,
    next: u64,
}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

fn held() -> MutexGuard<'static, Option<Held>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Track {
    length: i32,
    thumb: i32,
    range: i32,
}

fn track(bar: &ScrollBar) -> Option<Track> {
    let length = bar.height - 2 * ARROW;
    let range = bar.content - bar.view;
    if length <= 0 || range <= 0 {
        return None;
    }
    let thumb = (length * bar.view / bar.content).max(SMALLEST_THUMB);
    Some(Track {
        length,
        thumb,
        range,
    })
}

fn grip_at(bar: &ScrollBar, y: i32) -> Option<Grip> {
    let track = track(bar)?;
    let y = y - bar.top;
    if y < ARROW {
        return Some(Grip::Arrow(-ARROW_STEP));
    }
    if y >= bar.height - ARROW {
        return Some(Grip::Arrow(ARROW_STEP));
    }
    let top = ARROW + bar.scroll * (track.length - track.thumb) / track.range;
    let grabbed = (top..top + track.thumb).contains(&y);
    Some(Grip::Thumb(if grabbed { y - top } else { track.thumb / 2 }))
}

fn target(bar: &ScrollBar, grip: Grip, y: i32) -> Option<i32> {
    let track = track(bar)?;
    let target = match grip {
        Grip::Arrow(step) => bar.scroll + step,
        Grip::Thumb(grabbed) => {
            let top = y - bar.top - ARROW - grabbed;
            top * track.range / (track.length - track.thumb).max(1)
        }
    };
    Some(target.clamp(0, track.range))
}

pub fn press(bar: &ScrollBar, y: i32) {
    *held() = grip_at(bar, y).map(|grip| Held {
        parts: [bar.bar, bar.layer],
        grip,
        next: 0,
    });
}

pub fn release() {
    *held() = None;
}

pub fn parts() -> Option<[i32; 2]> {
    held().as_ref().map(|held| held.parts)
}

pub fn drag(bar: &ScrollBar, y: i32, now: u64) -> Option<Code> {
    let mut held = held();
    let held = held.as_mut().filter(|held| now >= held.next)?;
    held.next = now + REPEAT_MS;
    let target = target(bar, held.grip, y).filter(|&target| target != bar.scroll)?;
    Some(scroll_to(bar, target))
}

fn scroll_to(bar: &ScrollBar, target: i32) -> Code {
    let mut scroll = Code::default();
    scroll
        .ints(&[bar.bar, bar.layer, target, 1])
        .op(op::CALL, SCROLL_SCRIPT);
    let mut code = Code::default();
    code.ints(&[bar.bar, THUMB])
        .run(op::FIND)
        .when_equal(1, scroll);
    code
}

pub fn wheel(bar: &ScrollBar, notches: i32) -> Code {
    let mut code = Code::default();
    code.ints(&[bar.bar, bar.layer, notches])
        .op(op::CALL, WHEEL_SCRIPT);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(scroll: i32) -> ScrollBar {
        ScrollBar {
            bar: 1,
            layer: 2,
            top: 100,
            height: 232,
            view: 200,
            content: 400,
            scroll,
        }
    }

    #[test]
    fn grips_the_part_under_the_mouse() {
        let bar = bar(100);
        assert_eq!(grip_at(&bar, 105), Some(Grip::Arrow(-ARROW_STEP)));
        assert_eq!(grip_at(&bar, 330), Some(Grip::Arrow(ARROW_STEP)));
        assert_eq!(grip_at(&bar, 176), Some(Grip::Thumb(10)));
        assert_eq!(grip_at(&bar, 300), Some(Grip::Thumb(50)));
    }

    #[test]
    fn a_dragged_thumb_follows_the_mouse_to_both_ends() {
        let bar = bar(100);
        assert_eq!(target(&bar, Grip::Thumb(10), 176), Some(100));
        assert_eq!(target(&bar, Grip::Thumb(10), 0), Some(0));
        assert_eq!(target(&bar, Grip::Thumb(10), 900), Some(200));
    }
}
