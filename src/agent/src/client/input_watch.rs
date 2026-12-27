use std::{
    ffi::c_void,
    sync::atomic::{AtomicIsize, AtomicU64, AtomicU8, Ordering},
};

use ipc::state::act_status;

use super::agent_log::{now_ms, Throttle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Graphics::Gdi::{WindowFromDC, HDC},
    UI::WindowsAndMessaging::{
        GetAncestor, GetForegroundWindow, GetWindowLongPtrW, IsIconic, IsWindow, GA_ROOT,
        GWLP_WNDPROC, WM_CANCELMODE, WM_CAPTURECHANGED, WM_DESTROY, WM_KEYDOWN, WM_KEYUP,
        WM_KILLFOCUS, WM_SETFOCUS, WM_SHOWWINDOW, WM_SIZE, WM_SYSKEYDOWN, WM_SYSKEYUP,
    },
};

const TAG: &str = "Input";
const WM_MOUSELEAVE: u32 = 0x02a3;
const CHECK_EVERY_MS: u64 = 1000;
const FRAME_GAP_MS: u64 = 2000;

fn log(text: &str) {
    super::agent_log::line(TAG, text);
}

static FOCUS: Throttle = Throttle::new(TAG);
static CAPTURE: Throttle = Throttle::new(TAG);
static LEAVE: Throttle = Throttle::new(TAG);
static SIZE: Throttle = Throttle::new(TAG);

fn is_switch_key(vk: usize) -> bool {
    matches!(vk, 0x09 | 0x12 | 0x1b | 0x5b | 0x5c | 0xa4 | 0xa5)
}

fn key_name(vk: usize) -> String {
    match vk {
        0x09 => "Tab".into(),
        0x12 | 0xa4 | 0xa5 => "Alt".into(),
        0x1b => "Escape".into(),
        0x5b | 0x5c => "Windows".into(),
        _ => format!("{vk:#04x}"),
    }
}

pub fn on_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    match msg {
        WM_SETFOCUS => FOCUS.log("Render view got the keyboard focus."),
        WM_KILLFOCUS => FOCUS.log(&format!(
            "Render view lost the keyboard focus to {:#x}; the agent hides this from the client.",
            wparam.0
        )),
        WM_CAPTURECHANGED if lparam.0 == hwnd.0 as isize => {
            CAPTURE.log("A mouse button went down while the client was already holding one.")
        }
        WM_CAPTURECHANGED if lparam.0 != 0 => CAPTURE.log(&format!(
            "Window {:#x} took the mouse capture from the render view.",
            lparam.0
        )),
        WM_MOUSELEAVE => LEAVE.log("Client was told the mouse left its window."),
        WM_CANCELMODE => log("Client was told to cancel its mouse mode."),
        WM_SHOWWINDOW => log(&format!(
            "Render view {}.",
            if wparam.0 != 0 { "shown" } else { "hidden" }
        )),
        WM_SIZE => SIZE.log(&format!(
            "Render view resized to {}x{} (kind {}).",
            lparam.0 & 0xffff,
            (lparam.0 >> 16) & 0xffff,
            wparam.0
        )),
        WM_DESTROY => log("Render view is being destroyed."),
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP if is_switch_key(wparam.0) => {
            let down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
            let repeat = down && lparam.0 & (1 << 30) != 0;
            if !repeat {
                log(&format!(
                    "{} {}{}.",
                    key_name(wparam.0),
                    if down { "down" } else { "up" },
                    if matches!(msg, WM_SYSKEYDOWN | WM_SYSKEYUP) {
                        " (system key)"
                    } else {
                        ""
                    }
                ));
            }
        }
        _ => {}
    }
}

static LAST_FRAME: AtomicU64 = AtomicU64::new(0);
static LAST_CHECK: AtomicU64 = AtomicU64::new(0);
static DRAWN: AtomicIsize = AtomicIsize::new(0);
static PROCEDURE: AtomicIsize = AtomicIsize::new(0);
static FRONT: AtomicU8 = AtomicU8::new(0);
static MINIMIZED: AtomicU8 = AtomicU8::new(0);
static FOCUS_IMPORT: AtomicU8 = AtomicU8::new(0);

fn changed(state: &AtomicU8, now: bool) -> bool {
    let value = now as u8 + 1;
    let before = state.swap(value, Ordering::Relaxed);
    before != 0 && before != value
}

pub fn on_frame(hdc: HDC, hooked: isize, wndproc: isize) {
    let now = now_ms();
    let last = LAST_FRAME.swap(now, Ordering::Relaxed);
    if last != 0 && now - last > FRAME_GAP_MS {
        log(&format!(
            "Frames resumed after {} ms without one.",
            now - last
        ));
    }
    if now.saturating_sub(LAST_CHECK.load(Ordering::Relaxed)) < CHECK_EVERY_MS {
        return;
    }
    LAST_CHECK.store(now, Ordering::Relaxed);
    let window = HWND(hooked as *mut c_void);
    unsafe {
        if !IsWindow(Some(window)).as_bool() {
            if DRAWN.swap(-1, Ordering::Relaxed) != -1 {
                log(&format!(
                    "The hooked render view {hooked:#x} no longer exists."
                ));
            }
            return;
        }
        let drawn = WindowFromDC(hdc).0 as isize;
        if DRAWN.swap(drawn, Ordering::Relaxed) != drawn && drawn != hooked {
            log(&format!(
                "Client draws to window {drawn:#x}, but the agent hooked {hooked:#x}."
            ));
        }
        let procedure = GetWindowLongPtrW(window, GWLP_WNDPROC) as isize;
        let before = PROCEDURE.swap(procedure, Ordering::Relaxed);
        if before != procedure && (before != 0 || procedure != wndproc) {
            log(&if procedure == wndproc {
                "The agent's window procedure is back on the render view.".to_owned()
            } else {
                format!("The render view's window procedure was replaced by {procedure:#x}; the agent no longer sees its messages.")
            });
        }
        let root = GetAncestor(window, GA_ROOT);
        let foreground = GetForegroundWindow();
        if changed(&FRONT, foreground == root) {
            log(&if foreground == root {
                "Client window is in front.".to_owned()
            } else {
                format!(
                    "Client window went to the background; {:#x} is in front.",
                    foreground.0 as isize
                )
            });
        }
        let minimized = IsIconic(root).as_bool();
        if changed(&MINIMIZED, minimized) {
            log(if minimized {
                "Client window was minimized."
            } else {
                "Client window was restored."
            });
        }
    }
    let hooked_focus = super::focus::is_hooked();
    if changed(&FOCUS_IMPORT, hooked_focus) && !hooked_focus {
        log("The client's GetFocus import no longer points at the agent; posted keys may be dropped.");
    }
}

pub fn act_ended(status: i32, frames: u32, faces: u32) {
    let what = match status {
        act_status::TIMEOUT => "timed out",
        act_status::NOT_FOUND => "couldn't find its target",
        act_status::OTHER_THREAD => "was refused off the game thread",
        _ => return,
    };
    log(&format!(
        "Click job {what} after {frames} frames ({faces} faces in the last one)."
    ));
}
