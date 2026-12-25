use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};

use ipc::dev_options::OVERLAYS;

use super::{Event, LoaderApp, Settings, Target, Wake, backend};

const READ_EVERY: Duration = Duration::from_millis(250);
const IDLE: Duration = Duration::from_millis(50);
const RETRY: Duration = Duration::from_millis(250);
const GIVE_UP: Duration = Duration::from_secs(10);

#[derive(Clone, Default)]
struct Highlights(Arc<Mutex<Vec<String>>>);

impl Highlights {
    fn lock(&self) -> MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn layers(&self, plugin: u32) -> Vec<String> {
        OVERLAYS
            .iter()
            .enumerate()
            .filter(|(index, _)| plugin & 1 << index != 0)
            .map(|(_, &(layer, _))| layer.to_owned())
            .chain(self.lock().iter().cloned())
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Overlays {
    highlights: Highlights,
    worker: Option<Worker>,
}

struct Worker {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Painter {
    target: Target,
    settings: Settings,
    highlights: Highlights,
    tx: Sender<Event>,
    wake: Wake,
}

impl Painter {
    fn draw(&self, layers: &[String], after: u32) -> Result<Option<u32>, String> {
        let layers: Vec<&str> = layers.iter().map(String::as_str).collect();
        backend::scene_tiles_next_frame(&self.target, &self.settings, &layers, after)
    }

    fn fail(&self, error: String) {
        let _ = self.tx.send(Event::OverlaysFailed {
            pid: self.target.client.pid,
            error,
        });
        self.wake.wake();
    }

    fn run(self, stop: &AtomicBool) {
        let (mut plugin, mut read_at) = (0, None::<Instant>);
        let (mut frame, mut drawing) = (0, false);
        let (mut failing, mut reported) = (None::<Instant>, false);
        while !stop.load(Ordering::Relaxed) {
            if read_at.is_none_or(|at| at.elapsed() >= READ_EVERY) {
                plugin = backend::dev_options(&self.target, &self.settings).unwrap_or(plugin);
                read_at = Some(Instant::now());
            }
            let layers = self.highlights.layers(plugin);
            if layers.is_empty() {
                if std::mem::take(&mut drawing) {
                    let _ = self.draw(&[], 0);
                }
                (failing, reported) = (None, false);
                thread::sleep(IDLE);
                continue;
            }
            match self.draw(&layers, frame) {
                Ok(painted) => {
                    frame = painted.unwrap_or(frame);
                    drawing = true;
                    (failing, reported) = (None, false);
                }
                Err(error) => {
                    if std::mem::take(&mut drawing) {
                        let _ = self.draw(&[], 0);
                    }
                    let since = *failing.get_or_insert_with(Instant::now);
                    if since.elapsed() > GIVE_UP && !std::mem::replace(&mut reported, true) {
                        self.fail(error);
                    }
                    thread::sleep(RETRY);
                }
            }
        }
        if drawing {
            let _ = self.draw(&[], 0);
        }
    }
}

impl LoaderApp {
    pub(super) fn paint_overlays(&mut self) {
        let listed = self.listed_clients();
        self.overlays.retain(|pid, _| listed.contains(pid));
        let inspected = self.dev.pid.filter(|_| self.widget_inspector_showing());
        for target in &self.targets {
            let pid = target.client.pid;
            let overlays = self.overlays.entry(pid).or_default();
            *overlays.highlights.lock() = if inspected == Some(pid) {
                self.dev.widgets.highlight_layers()
            } else {
                Vec::new()
            };
            if target.client.loaded.is_none() {
                overlays.worker = None;
            } else if overlays.worker.is_none() {
                let painter = Painter {
                    target: target.clone(),
                    settings: self.settings.clone(),
                    highlights: overlays.highlights.clone(),
                    tx: self.tx.clone(),
                    wake: self.wake.clone(),
                };
                let stop = Arc::new(AtomicBool::new(false));
                let stopped = stop.clone();
                overlays.worker = Some(Worker {
                    stop,
                    thread: Some(thread::spawn(move || painter.run(&stopped))),
                });
            }
        }
    }

    pub(super) fn stop_overlays(&mut self) {
        let workers: Vec<Worker> = self
            .overlays
            .drain()
            .filter_map(|(_, overlays)| overlays.worker)
            .collect();
        for worker in &workers {
            worker.stop.store(true, Ordering::Relaxed);
        }
        for mut worker in workers {
            if let Some(thread) = worker.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ipc::dev_options::overlay_bit;

    #[test]
    fn the_plugins_overlays_are_drawn_with_the_inspected_widget() {
        let highlights = Highlights::default();
        assert!(highlights.layers(0).is_empty());
        highlights.lock().push("widget:1".into());
        let layers = highlights.layers(overlay_bit("walls").unwrap());
        assert_eq!(layers, ["walls", "widget:1"]);
    }
}
