use std::{
    thread,
    time::{Duration, Instant},
};

use ipc::{dev_options::SCRIPT_DEBUGGING, world_shapes};

use crate::win::{dev_options, highlights_next_frame, log_to_agent, publish_world};

const IDLE: Duration = Duration::from_millis(100);
const RETRY: Duration = Duration::from_millis(250);
const REPORT_AFTER: Duration = Duration::from_secs(10);

pub fn start(pid: u32) -> std::io::Result<()> {
    thread::Builder::new()
        .name("highlights".into())
        .spawn(move || run(pid))
        .map(drop)
}

fn run(pid: u32) {
    let (mut frame, mut drawing) = (0, false);
    let (mut failing, mut reported) = (None::<Instant>, false);
    loop {
        let drawn = dev_options(pid).and_then(|options| {
            let layers = options & !SCRIPT_DEBUGGING;
            if layers == 0 {
                return Ok(false);
            }
            frame = highlights_next_frame(pid, layers, frame)?.unwrap_or(frame);
            Ok(true)
        });
        if drawn != Ok(true) && std::mem::take(&mut drawing) {
            let _ = publish_world(pid, world_shapes::VIEW, &[]);
        }
        match drawn {
            Ok(shown) => {
                drawing = shown;
                (failing, reported) = (None, false);
                if !shown {
                    thread::sleep(IDLE);
                }
            }
            Err(error) => {
                let since = *failing.get_or_insert_with(Instant::now);
                if since.elapsed() > REPORT_AFTER && !std::mem::replace(&mut reported, true) {
                    log_to_agent(pid, "Overlays", &format!("Not drawn: {error}."));
                }
                thread::sleep(RETRY);
            }
        }
    }
}
