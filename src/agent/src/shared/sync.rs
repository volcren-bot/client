use std::time::Duration;

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{CreateEventW, WaitForMultipleObjects},
    },
};

use ipc::{unload_event_name, work_event_name, worker_reply_event_name};

use super::windows::wide;
use crate::client::{
    cursor::CURSOR, hider, input_block::BLOCK, plugins::LOOT_CHOICES, unload::unload,
};

const SAVE_CHECK: Duration = Duration::from_millis(500);

pub struct Events {
    unload: HANDLE,
    work: HANDLE,
    reply: HANDLE,
}

impl Events {
    pub fn create(pid: u32) -> Option<Self> {
        let create = |name: String| {
            let name = wide(&name);
            unsafe { CreateEventW(None, false, false, PCWSTR(name.as_ptr())) }.ok()
        };
        Some(Self {
            unload: create(unload_event_name(pid))?,
            work: create(work_event_name(pid))?,
            reply: create(worker_reply_event_name(pid))?,
        })
    }

    pub fn listen(self) {
        let events = [self.unload, self.work];
        loop {
            let signaled =
                unsafe { WaitForMultipleObjects(&events, false, SAVE_CHECK.as_millis() as u32) };
            if signaled == WAIT_OBJECT_0 {
                unsafe { unload(&[self.unload, self.work, self.reply]) };
            } else if signaled.0 == WAIT_OBJECT_0.0 + 1 {
                let _ = std::panic::catch_unwind(|| crate::client::worker::on_work(self.reply));
            } else if signaled != WAIT_TIMEOUT {
                agent_log!("Waiting for events failed, stopping the listener.");
                return;
            }
            CURSOR.save_when_settled();
            BLOCK.save_when_settled();
            LOOT_CHOICES.save_when_settled();
            hider::save_when_settled();
        }
    }
}
