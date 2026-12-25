use std::{
    fs,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use decode::plugins::{Drawing, Entry, Item, Listing, encode};
use ipc::plugins::Shown;
use windows_sys::Win32::{
    Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation},
    System::Threading::CREATE_NO_WINDOW,
};

use super::{
    bundled::{self, Plugin},
    package::{Package, scan},
    runner::{Message, Output, run},
};
use crate::win::{PluginsLink, list_clients, log_to_agent, own_copy, process_lives};

const CHECK_MS: u32 = 250;
const AGENT_START: Duration = Duration::from_secs(5);
const AGENT_START_POLL: Duration = Duration::from_millis(20);

fn agent_folder() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(|dir| PathBuf::from(dir).join("agent"))
        .ok_or_else(|| "LOCALAPPDATA isn't set".into())
}

pub fn folder() -> Result<PathBuf, String> {
    let folder = agent_folder()?.join("plugins");
    fs::create_dir_all(&folder)
        .map_err(|error| format!("Cannot create {}: {error}", folder.display()))?;
    Ok(folder)
}

pub fn bundled() -> Result<Vec<Plugin>, String> {
    bundled::list(&folder()?)
}

fn reload_clients() {
    for client in list_clients() {
        if let Ok(link) = PluginsLink::open(client.pid) {
            link.shared().reload();
        }
    }
}

pub fn install(id: &str) -> Result<Vec<Plugin>, String> {
    bundled::install(&folder()?, id)?;
    reload_clients();
    bundled()
}

pub fn uninstall(id: &str) -> Result<Vec<Plugin>, String> {
    bundled::uninstall(&folder()?, id)?;
    reload_clients();
    bundled()
}

fn ready_link(pid: u32) -> Result<PluginsLink, String> {
    let start = Instant::now();
    loop {
        let link = PluginsLink::open(pid).and_then(|link| {
            let ready = link.shared().agent_loaded();
            ready
                .then_some(link)
                .ok_or_else(|| format!("the agent in client {pid} didn't start its plugins"))
        });
        if link.is_ok() || start.elapsed() >= AGENT_START {
            return link;
        }
        thread::sleep(AGENT_START_POLL);
    }
}

pub fn ensure(pid: u32) -> Result<(), String> {
    let link = ready_link(pid)?;
    if process_lives(link.shared().host()) {
        return Ok(());
    }
    let exe = own_copy("plugins")?;
    for handle in [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
    Command::new(&exe)
        .args(["plugins", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
        .map_err(|error| format!("Cannot start {}: {error}", exe.display()))
}

struct Screen {
    pid: u32,
    link: PluginsLink,
    shown: Mutex<Option<Shown>>,
}

impl Screen {
    fn shown(&self) -> MutexGuard<'_, Option<Shown>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Panel {
    screen: Arc<Screen>,
    name: String,
    at: Shown,
}

impl Output for Panel {
    fn draw(&self, number: u32, items: &[Item]) {
        let shown = self.screen.shown();
        if *shown != Some(self.at) {
            return;
        }
        let bytes = encode(&Drawing {
            generation: self.at.generation,
            plugin: self.at.plugin,
            number,
            items: items.to_vec(),
        });
        let drawing = self.screen.link.shared().drawing();
        if let Err(error) = drawing.publish(std::process::id(), &bytes) {
            self.log(&format!("The panel is too large to show: {error}."));
        }
    }

    fn log(&self, text: &str) {
        for line in text.lines() {
            log_to_agent(self.screen.pid, &self.name, line);
        }
    }
}

struct Running {
    messages: Sender<Message>,
    stop: Arc<AtomicBool>,
}

impl Running {
    fn start(package: Package, screen: Arc<Screen>, at: Shown) -> std::io::Result<Self> {
        let (messages, received) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        thread::Builder::new()
            .name(package.id.clone())
            .spawn(move || {
                let pid = screen.pid;
                let panel = Panel {
                    screen,
                    name: package.name.clone(),
                    at,
                };
                run(&package, Some(pid), &received, stopped, Rc::new(panel));
            })?;
        Ok(Self { messages, stop })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Host {
    screen: Arc<Screen>,
    folder: PathBuf,
    data: PathBuf,
    generation: u32,
    running: Vec<Option<Running>>,
}

impl Host {
    fn reload(&mut self, reloads: u32) -> Result<(), String> {
        self.show(None);
        self.running.clear();
        self.generation = self.generation.wrapping_add(1);
        let (packages, mut problems) = scan(&self.folder, &self.data);
        let mut plugins = Vec::new();
        for (index, package) in packages.into_iter().enumerate() {
            plugins.push(Entry {
                id: package.id.clone(),
                name: package.name.clone(),
                icon: package.icon.clone(),
            });
            let at = Shown {
                generation: self.generation,
                plugin: index as u32,
            };
            let id = package.id.clone();
            let running = Running::start(package, self.screen.clone(), at);
            self.running.push(
                running
                    .map_err(|error| problems.push(format!("{id}: {error}")))
                    .ok(),
            );
        }
        for problem in &problems {
            log_to_agent(self.screen.pid, "Plugins", problem);
        }
        log_to_agent(
            self.screen.pid,
            "Plugins",
            &format!("{} loaded.", plugins.len()),
        );
        let bytes = encode(&Listing {
            generation: self.generation,
            reloads,
            plugins,
            problems,
        });
        let listing = self.screen.link.shared().listing();
        listing.publish(std::process::id(), &bytes)
    }

    fn send(&self, shown: Option<Shown>, message: Message) {
        let running = shown
            .filter(|shown| shown.generation == self.generation)
            .and_then(|shown| self.running.get(shown.plugin as usize)?.as_ref());
        if let Some(running) = running {
            let _ = running.messages.send(message);
        }
    }

    fn show(&self, shown: Option<Shown>) {
        let before = std::mem::replace(&mut *self.screen.shown(), shown);
        if before != shown {
            self.send(before, Message::Show(false));
            self.send(shown, Message::Show(true));
        }
    }
}

pub fn host(pid: u32) -> Result<(), String> {
    let own = std::process::id();
    let link = PluginsLink::open(pid)?;
    let started = SystemTime::now().duration_since(UNIX_EPOCH);
    let folder = folder()?;
    let mut host = Host {
        screen: Arc::new(Screen {
            pid,
            link,
            shown: Mutex::new(None),
        }),
        folder,
        data: agent_folder()?.join("plugin-data"),
        generation: started.map_or(0, |time| time.as_secs() as u32),
        running: Vec::new(),
    };
    let screen = host.screen.clone();
    let shared = screen.link.shared();
    shared.claim(own);
    let mut pressed = shared.pressed();
    let mut loaded = None;
    while shared.agent_loaded() && shared.host() == own && process_lives(pid) {
        let wanted = shared.reloads();
        if loaded != Some(wanted) {
            host.reload(wanted)?;
            loaded = Some(wanted);
        }
        host.show(shared.shown());
        let page = shared.presses(pressed);
        pressed = page.next;
        for press in page.entries.into_iter().flatten() {
            let message = Message::Press {
                drawing: press.drawing,
                item: press.item,
                value: press.value,
            };
            host.send(Some(press.shown), message);
        }
        screen.link.wait(CHECK_MS);
    }
    Ok(())
}
