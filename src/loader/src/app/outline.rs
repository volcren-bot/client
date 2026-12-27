use std::{
    sync::mpsc::{Sender, channel},
    thread,
};

use super::{Event, LoaderApp, Settings, Target, Wake, backend};

type Area = [i32; 4];

struct Request {
    target: Target,
    settings: Settings,
    area: Option<Area>,
}

pub(super) struct Outline {
    shown: Option<(Target, Area)>,
    requests: Sender<Request>,
}

impl Outline {
    pub(super) fn new(tx: Sender<Event>, wake: Wake) -> Self {
        let (requests, received) = channel::<Request>();
        thread::spawn(move || {
            for request in received {
                let result = backend::outline(&request.target, &request.settings, request.area);
                if let (Err(error), Some(_)) = (result, request.area) {
                    let pid = request.target.client.pid;
                    let _ = tx.send(Event::OutlineFailed { pid, error });
                    wake.wake();
                }
            }
        });
        Self {
            shown: None,
            requests,
        }
    }
}

impl LoaderApp {
    pub(super) fn outline_inspected_widget(&mut self) {
        let wanted = self
            .dev
            .pid
            .filter(|_| self.widget_inspector_showing())
            .and_then(|pid| {
                let target = self
                    .targets
                    .iter()
                    .find(|t| t.client.pid == pid && t.client.loaded.is_some())?;
                Some((target.clone(), self.dev.widgets.outline()?))
            });
        if self.outline.shown == wanted {
            return;
        }
        let send = |target: Target, area| {
            let _ = self.outline.requests.send(Request {
                target,
                settings: self.settings.clone(),
                area,
            });
        };
        let kept = wanted.as_ref().map(|(target, _)| target.client.pid);
        if let Some((before, _)) = &self.outline.shown
            && kept != Some(before.client.pid)
        {
            send(before.clone(), None);
        }
        if let Some((target, area)) = &wanted {
            send(target.clone(), Some(*area));
        }
        self.outline.shown = wanted;
    }
}
