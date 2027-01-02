use decode::worker::{self, put};
use ipc::state::{worker_kind, worker_status};
use windows::Win32::{Foundation::HANDLE, System::Threading::SetEvent};

use super::{
    own::{OwnMemory, LAYOUT},
    state::mapping,
};

const LAUNCHER_NAME: &str = "JX_DISPLAY_NAME";

fn launched_as() -> Option<String> {
    std::env::var(LAUNCHER_NAME)
        .ok()
        .filter(|name| !name.is_empty())
}

fn serve(kind: u32, args: [i32; 4], data: &mut [u8]) -> Result<usize, i32> {
    let layout = LAYOUT.get().ok_or(worker_status::NOT_FOUND)?;
    match kind {
        worker_kind::MENU => {
            let menu = super::menu::captured().ok_or(worker_status::NOT_FOUND)?;
            put(&menu, data)
        }
        worker_kind::LOCS => put(&super::scene::locs(args[0], args[1]), data),
        worker_kind::LAUNCHED_AS => put(&launched_as(), data),
        worker_kind::MODEL => {
            let model = super::model::served(args).ok_or(worker_status::NOT_FOUND)?;
            put(&model, data)
        }
        _ => worker::serve(&OwnMemory, layout, kind, args, data),
    }
}

pub fn on_work(done: HANDLE) {
    let Some(mapping) = mapping() else { return };
    let shared = mapping.shared();
    let Some((sequence, request)) = shared
        .read_worker_request()
        .filter(|(s, _)| shared.worker_reply_answers() != Some(*s))
    else {
        return;
    };
    shared.write_worker_reply_with(|reply| {
        reply.sequence = sequence;
        let served = serve(request.kind, request.args, &mut reply.data);
        reply.length = served.unwrap_or(0) as u32;
        reply.status = served.err().unwrap_or(worker_status::OK);
    });
    let _ = unsafe { SetEvent(done) };
}
