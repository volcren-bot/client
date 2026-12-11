use std::{
    ffi::CString,
    ptr::{null_mut, NonNull},
    sync::{
        atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    time::Instant,
};

use ipc::{
    agent_log::{agent_log_memory_name, Log, LOG_SIZE},
    Mapped,
};
use windows::{
    core::PCSTR,
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            Memory::{
                CreateFileMappingA, MapViewOfFile, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
                MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
            },
            SystemInformation::GetLocalTime,
            Threading::GetCurrentProcessId,
        },
    },
};

const REPEAT_MS: u64 = 1000;

static VIEW: AtomicPtr<Log> = AtomicPtr::new(null_mut());
static OPENED: Mutex<bool> = Mutex::new(false);

fn open() {
    let Ok(name) = CString::new(agent_log_memory_name(unsafe { GetCurrentProcessId() })) else {
        return;
    };
    unsafe {
        let Ok(mapping) = CreateFileMappingA(
            HANDLE::default(),
            None,
            PAGE_READWRITE,
            0,
            LOG_SIZE as u32,
            PCSTR(name.as_ptr().cast()),
        ) else {
            return;
        };
        let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, LOG_SIZE);
        let Some(view) = NonNull::new(view.Value.cast::<Log>()) else {
            let _ = CloseHandle(mapping);
            return;
        };
        let log = Mapped::attach(view);
        if !log.is_compatible() {
            log.init();
        }
        VIEW.store(view.as_ptr(), Ordering::Release);
    }
}

fn log() -> Option<Mapped<'static, Log>> {
    if VIEW.load(Ordering::Acquire).is_null() {
        let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
        if !*opened {
            *opened = true;
            open();
        }
    }
    NonNull::new(VIEW.load(Ordering::Acquire)).map(|view| unsafe { Mapped::attach(view) })
}

pub fn line(tag: &str, text: &str) {
    let Some(log) = log() else {
        return;
    };
    let time = unsafe { GetLocalTime() };
    let line = format!(
        "[{:02}:{:02}:{:02}:{:03}][{tag}]: {text}",
        time.wHour, time.wMinute, time.wSecond, time.wMilliseconds
    );
    log.push(line.as_bytes());
}

pub unsafe fn close() {
    let view = VIEW.swap(null_mut(), Ordering::AcqRel);
    if !view.is_null() {
        let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.cast() });
    }
}

pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

pub struct Throttle {
    tag: &'static str,
    last: AtomicU64,
    skipped: AtomicU32,
}

impl Throttle {
    pub const fn new(tag: &'static str) -> Self {
        Self {
            tag,
            last: AtomicU64::new(0),
            skipped: AtomicU32::new(0),
        }
    }

    pub fn log(&self, text: &str) {
        let now = now_ms();
        let last = self.last.load(Ordering::Relaxed);
        if last != 0 && now.saturating_sub(last) < REPEAT_MS {
            self.skipped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.last.store(now, Ordering::Relaxed);
        match self.skipped.swap(0, Ordering::Relaxed) {
            0 => line(self.tag, text),
            skipped => line(
                self.tag,
                &format!("{text} ({skipped} more like it since the last one shown)"),
            ),
        }
    }
}

pub fn log_panics() {
    static PANICS: Throttle = Throttle::new("Panic");
    std::panic::set_hook(Box::new(|info| PANICS.log(&info.to_string())));
}
