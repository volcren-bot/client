use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use decode::{
    plugins::{Drawing, Entry, Item, Listing, encode},
    shapes::Shape,
};
use ipc::{block::Fetch, plugins::Shown, world_shapes};
use windows_sys::Win32::{
    Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation},
    System::Threading::CREATE_NO_WINDOW,
};

use super::{
    account::AccountServer,
    action::Action,
    bundled::{self, Plugin},
    highlights,
    package::{Package, scan},
    runner::{Message, Output, run},
    web::{Answer, PluginRequest, Requests, Step},
};
use crate::{
    http::{Request, Response},
    win::{
        PluginsLink, list_clients, log_to_agent, own_copy, process_lives, publish_world, run_active,
    },
};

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

fn change(
    ids: &[&str],
    change: impl Fn(&Path, &str) -> Result<(), String>,
) -> Result<Vec<Plugin>, String> {
    let folder = folder()?;
    let changed = ids.iter().try_for_each(|id| change(&folder, id));
    reload_clients();
    changed.and_then(|()| bundled())
}

pub fn install(ids: &[&str]) -> Result<Vec<Plugin>, String> {
    change(ids, bundled::install)
}

pub fn uninstall(ids: &[&str]) -> Result<Vec<Plugin>, String> {
    change(ids, bundled::uninstall)
}

pub fn request(pid: u32) -> Result<Option<PluginRequest>, String> {
    let link = PluginsLink::open(pid)?;
    Ok(match link.shared().request().fetch(None) {
        Fetch::Changed { bytes, .. } => serde_json::from_slice(&bytes).ok(),
        Fetch::Same | Fetch::Busy => None,
    })
}

pub fn answer(pid: u32, id: u64, answer: Result<Response, String>) -> Result<(), String> {
    let link = PluginsLink::open(pid)?;
    let block = link.shared().answer();
    let publish = |answer| {
        let bytes = serde_json::to_vec(&Answer { id, answer }).unwrap_or_default();
        block.publish(std::process::id(), &bytes)
    };
    publish(answer).or_else(|_| publish(Err("the answer is too large for a plugin".into())))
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
    requests: Mutex<Requests>,
    action: Mutex<Option<Child>>,
    drawings: Mutex<Drawings>,
}

impl Screen {
    fn shown(&self) -> MutexGuard<'_, Option<Shown>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn requests(&self) -> MutexGuard<'_, Requests> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn action(&self) -> MutexGuard<'_, Option<Child>> {
        self.action.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn act(self: &Arc<Self>, name: &str, action: Action) -> Result<(), String> {
        let mut current = self.action();
        if current.is_some() {
            return Err("it is already busy".into());
        }
        if run_active(self.pid) {
            return Err("a script is running".into());
        }
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut run = Command::new(exe)
            .args(["run", &self.pid.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| error.to_string())?;
        let pipes = (run.stdin.take(), run.stdout.take(), run.stderr.take());
        *current = Some(run);
        let (screen, name) = (self.clone(), name.to_owned());
        thread::spawn(move || {
            let (input, output, errors) = pipes;
            if let Some(mut input) = input {
                let _ = input.write_all(action.source().as_bytes());
            }
            let errors = thread::spawn(move || read_all(errors));
            let mut said = read_all(output);
            said.push('\n');
            said.push_str(&errors.join().unwrap_or_default());
            if let Some(mut run) = screen.action().take() {
                let _ = run.wait();
            }
            let said = said.replace('\0', "\n");
            for line in said.lines().filter(|line| !line.trim().is_empty()) {
                log_to_agent(screen.pid, &name, line);
            }
        });
        Ok(())
    }

    fn drawings(&self) -> MutexGuard<'_, Drawings> {
        self.drawings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wipe(&self, generation: u32) -> Result<(), String> {
        let mut drawings = self.drawings();
        drawings.generation = generation;
        drawings.plugins.clear();
        publish_world(self.pid, world_shapes::PLUGINS, &[])
    }

    fn paint(&self, at: Shown, shapes: Vec<Shape>) -> Result<(), String> {
        let mut drawings = self.drawings();
        if drawings.generation != at.generation {
            return Ok(());
        }
        drawings.plugins.insert(at.plugin, shapes);
        let all: Vec<Shape> = drawings.plugins.values().flatten().cloned().collect();
        let shown = publish_world(self.pid, world_shapes::PLUGINS, &all);
        if shown.is_err() {
            drawings.plugins.remove(&at.plugin);
        }
        shown
    }
}

#[derive(Default)]
struct Drawings {
    generation: u32,
    plugins: BTreeMap<u32, Vec<Shape>>,
}

fn read_all(pipe: Option<impl Read>) -> String {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = pipe.read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

struct Panel {
    screen: Arc<Screen>,
    name: String,
    at: Shown,
    messages: Sender<Message>,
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

    fn request(&self, number: u32, request: Request) {
        let plugin = self.messages.clone();
        self.screen
            .requests()
            .ask(&self.name, number, request, plugin);
    }

    fn act(&self, action: Action) -> Result<(), String> {
        self.screen.act(&self.name, action)
    }

    fn acting(&self) -> bool {
        self.screen.action().is_some()
    }

    fn stop_acting(&self) {
        if let Some(run) = self.screen.action().as_mut() {
            let _ = run.kill();
        }
    }

    fn paint(&self, shapes: Vec<Shape>) -> Result<(), String> {
        self.screen.paint(self.at, shapes)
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
        let back = messages.clone();
        thread::Builder::new()
            .name(package.id.clone())
            .spawn(move || {
                let pid = screen.pid;
                let panel = Panel {
                    screen,
                    name: package.name.clone(),
                    at,
                    messages: back,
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
        if let Err(error) = self.screen.wipe(self.generation) {
            log_to_agent(
                self.screen.pid,
                "Plugins",
                &format!("Drawing is off: {error}."),
            );
        }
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

    fn pass_requests(&self, own: u32, answered: &mut Option<u32>) {
        let shared = self.screen.link.shared();
        let answer = match shared.answer().fetch(*answered) {
            Fetch::Changed {
                sequence, bytes, ..
            } => {
                *answered = Some(sequence);
                serde_json::from_slice::<Answer>(&bytes).ok()
            }
            Fetch::Same | Fetch::Busy => None,
        };
        let bytes = match self.screen.requests().step(Instant::now(), answer) {
            Step::Nothing => return,
            Step::Clear => Vec::new(),
            Step::Publish(asked) => serde_json::to_vec(&asked).unwrap_or_default(),
        };
        if shared.request().publish(own, &bytes).is_err() {
            log_to_agent(
                self.screen.pid,
                "Plugins",
                "A request was too large to send.",
            );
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
            requests: Mutex::new(Requests::new(
                started.as_ref().map_or(0, |time| time.as_millis() as u64),
            )),
            action: Mutex::new(None),
            drawings: Mutex::default(),
        }),
        folder,
        data: agent_folder()?.join("plugin-data"),
        generation: started.map_or(0, |time| time.as_secs() as u32),
        running: Vec::new(),
    };
    let screen = host.screen.clone();
    let shared = screen.link.shared();
    shared.claim(own);
    if let Err(error) = highlights::start(pid) {
        log_to_agent(pid, "Overlays", &format!("Not drawn: {error}."));
    }
    let mut pressed = shared.pressed();
    let mut loaded = None;
    let mut answered = None;
    let mut accounts = AccountServer::new(pid);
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
                text: press.text.read(),
            };
            host.send(Some(press.shown), message);
        }
        host.pass_requests(own, &mut answered);
        if let Err(error) = accounts.step(shared) {
            log_to_agent(pid, "Account Settings", &format!("Not shown: {error}."));
        }
        screen.link.wait(CHECK_MS);
    }
    Ok(())
}
