use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex, PoisonError,
};

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
    },
};

use crate::shared::windows::wide;

use super::{game::Game, run_loot, run_xp, strip::now_ms};

const CHECK_MS: u64 = 100;

static NEXT_CHECK: AtomicU64 = AtomicU64::new(0);
static RUNNING: Mutex<bool> = Mutex::new(false);

pub trait Gains: Default + Clone {
    fn is_empty(&self) -> bool;
}

#[derive(Clone, Default)]
pub struct Run<T> {
    started: u64,
    ended: Option<u64>,
    pub gains: T,
}

impl<T> Run<T> {
    pub fn ended(&self) -> bool {
        self.ended.is_some()
    }

    pub fn seconds(&self) -> i64 {
        let until = self.ended.unwrap_or_else(now_ms);
        (until.saturating_sub(self.started) / 1000) as i64
    }
}

pub struct Tracked<T> {
    run: Option<Run<T>>,
    before: Option<Run<T>>,
}

impl<T: Gains> Tracked<T> {
    pub const fn new() -> Self {
        Self {
            run: None,
            before: None,
        }
    }

    pub fn start(&mut self, now: u64) {
        let before = self.run.replace(Run {
            started: now,
            ..Run::default()
        });
        self.before = before.filter(Run::ended);
    }

    pub fn end(&mut self, now: u64) {
        let before = self.before.take();
        if let Some(run) = &mut self.run {
            run.ended = Some(now);
            if run.gains.is_empty() {
                self.run = before;
            }
        }
    }

    pub fn live(&mut self) -> Option<&mut T> {
        let run = self.run.as_mut().filter(|run| !run.ended())?;
        Some(&mut run.gains)
    }

    pub fn shown(&self) -> Option<Run<T>> {
        self.run.clone()
    }

    pub fn dismiss(&mut self) {
        self.run = self.run.take().filter(|run| !run.ended());
    }
}

fn script_running() -> bool {
    let name = wide(&ipc::run_mutex_name(std::process::id()));
    let held = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(name.as_ptr())) };
    held.is_ok_and(|held| unsafe { CloseHandle(held) }.is_ok())
}

pub fn follow(game: &Game) {
    let now = now_ms();
    if now >= NEXT_CHECK.load(Ordering::Relaxed) {
        NEXT_CHECK.store(now + CHECK_MS, Ordering::Relaxed);
        let running = script_running();
        let mut before = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        match (*before, running) {
            (false, true) => {
                run_xp::start(now);
                run_loot::start(now);
            }
            (true, false) => {
                run_xp::end(game, now);
                run_loot::end(now);
            }
            _ => {}
        }
        *before = running;
        run_xp::retry(game);
        run_loot::follow();
    }
    run_xp::follow(game);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default, Debug, PartialEq, Eq)]
    struct Count(i32);

    impl Gains for Count {
        fn is_empty(&self) -> bool {
            self.0 == 0
        }
    }

    #[test]
    fn a_result_stays_until_a_run_with_gains_or_a_dismissal() {
        let mut tracked = Tracked::<Count>::new();
        let shown = |tracked: &Tracked<Count>| tracked.shown().map(|run| run.gains.0);
        tracked.start(1000);
        tracked.live().unwrap().0 = 5;
        tracked.dismiss();
        assert_eq!(shown(&tracked), Some(5));
        tracked.end(66_500);
        assert_eq!(tracked.shown().unwrap().seconds(), 65);
        assert!(tracked.live().is_none());
        tracked.start(70_000);
        assert_eq!(shown(&tracked), Some(0));
        tracked.end(71_000);
        assert_eq!(shown(&tracked), Some(5));
        tracked.dismiss();
        assert_eq!(shown(&tracked), None);
    }
}
