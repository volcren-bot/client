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
        reply.length = 0;
        reply.status = match LAYOUT.get() {
            None => worker_status::NOT_FOUND,
            Some(_) if request.kind == worker_kind::MENU => {
                match super::menu::captured()
                    .map(|menu| decode::worker::put(&menu, &mut reply.data))
                {
                    Some(Ok(length)) => {
                        reply.length = length as u32;
                        worker_status::OK
                    }
                    Some(Err(status)) => status,
                    None => worker_status::NOT_FOUND,
                }
            }
            Some(_) if request.kind == worker_kind::LOCS => {
                match decode::worker::put(
                    &super::scene::locs(request.args[0], request.args[1]),
                    &mut reply.data,
                ) {
                    Ok(length) => {
                        reply.length = length as u32;
                        worker_status::OK
                    }
                    Err(status) => status,
                }
            }
            Some(_) if request.kind == worker_kind::LAUNCHED_AS => {
                match decode::worker::put(&launched_as(), &mut reply.data) {
                    Ok(length) => {
                        reply.length = length as u32;
                        worker_status::OK
                    }
                    Err(status) => status,
                }
            }
            Some(_) if request.kind == worker_kind::MODEL => {
                match super::model::served(request.args)
                    .map(|model| decode::worker::put(&model, &mut reply.data))
                {
                    Some(Ok(length)) => {
                        reply.length = length as u32;
                        worker_status::OK
                    }
                    Some(Err(status)) => status,
                    None => worker_status::NOT_FOUND,
                }
            }
            Some(layout) => match decode::worker::serve(
                &OwnMemory,
                layout,
                request.kind,
                request.args,
                &mut reply.data,
            ) {
                Ok(length) => {
                    reply.length = length as u32;
                    worker_status::OK
                }
                Err(status) => status,
            },
        };
    });
    let _ = unsafe { SetEvent(done) };
}
