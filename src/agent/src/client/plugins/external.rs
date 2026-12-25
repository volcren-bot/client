use std::{
    ffi::{c_void, CString},
    ptr::NonNull,
    sync::{Arc, Mutex, PoisonError},
};

use decode::plugins::{self as wire, Drawing, Entry, Item, Listing};
use ipc::{
    block::Fetch,
    plugins::{self, Plugins, Press, Shown, MAX_PLUGINS},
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
            Threading::{CreateEventA, SetEvent},
        },
    },
};

use super::{
    super::{agent_log::now_ms, writer::Owner},
    controls::{Face, Font, Label},
    panel::Panel,
    Icon, Plugin,
};

const HOST_CHECK_MS: u64 = 250;
const ICON_BYTES: usize = wire::ICON_SIZE * wire::ICON_SIZE * 4;

static STATE: Mutex<Option<State>> = Mutex::new(None);

struct State {
    shared: Mapped<'static, Plugins>,
    view: *mut c_void,
    mapping: HANDLE,
    wake: HANDLE,
    host: Owner,
    next_check: u64,
    listing_sequence: Option<u32>,
    drawing_sequence: Option<u32>,
    listing: Option<Listing>,
    plugins: Vec<Arc<External>>,
    drawing: Arc<Drawing>,
    shown: Option<Shown>,
}

unsafe impl Send for State {}

impl Drop for State {
    fn drop(&mut self) {
        self.shared.stop();
        self.wake();
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.view });
            let _ = CloseHandle(self.mapping);
            let _ = CloseHandle(self.wake);
        }
    }
}

impl State {
    unsafe fn new(pid: u32) -> Result<Self, String> {
        let text = |name: String| CString::new(name).map_err(|error| error.to_string());
        let failed = |error: windows::core::Error| error.message();
        let name = text(plugins::mapping_name(pid))?;
        let event = text(plugins::wake_event_name(pid))?;
        let wake =
            CreateEventA(None, false, false, PCSTR(event.as_ptr().cast())).map_err(failed)?;
        let mapping = CreateFileMappingA(
            HANDLE::default(),
            None,
            PAGE_READWRITE,
            0,
            plugins::SIZE as u32,
            PCSTR(name.as_ptr().cast()),
        );
        let mapping = mapping.map_err(|error| {
            let _ = CloseHandle(wake);
            failed(error)
        })?;
        let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, plugins::SIZE);
        let Some(shared) = NonNull::new(view.Value.cast()) else {
            let _ = CloseHandle(mapping);
            let _ = CloseHandle(wake);
            return Err("the memory can't be mapped".into());
        };
        let shared = Mapped::attach(shared);
        shared.start();
        Ok(Self {
            shared,
            view: view.Value,
            mapping,
            wake,
            host: Owner::new(),
            next_check: 0,
            listing_sequence: None,
            drawing_sequence: None,
            listing: None,
            plugins: Vec::new(),
            drawing: Arc::default(),
            shown: None,
        })
    }

    fn wake(&self) {
        let _ = unsafe { SetEvent(self.wake) };
    }

    fn adopt(&mut self, listing: Option<Listing>) {
        self.plugins = listing.iter().flat_map(externals).collect();
        self.listing = listing;
    }

    fn host_lives(&mut self) -> bool {
        let host = self.shared.host();
        host != 0 && self.host.alive(host)
    }

    fn refresh(&mut self) -> Refreshed {
        let now = now_ms();
        let mut refreshed = Refreshed::default();
        if now >= self.next_check {
            self.next_check = now + HOST_CHECK_MS;
            if self.listing.is_some() && !self.host_lives() {
                self.adopt(None);
                refreshed.listing = true;
            }
        }
        if let Some(bytes) = fetch(
            self.shared.listing(),
            self.shared.host(),
            &mut self.listing_sequence,
        ) {
            self.adopt(wire::decode(&bytes));
            refreshed.listing = true;
        }
        if let Some(bytes) = fetch(
            self.shared.drawing(),
            self.shared.host(),
            &mut self.drawing_sequence,
        ) {
            self.drawing = Arc::new(wire::decode(&bytes).unwrap_or_default());
            refreshed.drawing = true;
        }
        refreshed
    }
}

fn fetch(block: Mapped<'_, plugins::Bytes>, host: u32, seen: &mut Option<u32>) -> Option<Vec<u8>> {
    if host == 0 {
        return None;
    }
    let Fetch::Changed {
        sequence,
        writer,
        bytes,
    } = block.fetch(*seen)
    else {
        return None;
    };
    *seen = Some(sequence);
    (writer == host).then_some(bytes)
}

fn externals(listing: &Listing) -> Vec<Arc<External>> {
    (0..)
        .zip(&listing.plugins)
        .take(MAX_PLUGINS)
        .filter(|(_, entry)| entry.icon.len() == ICON_BYTES)
        .map(|(plugin, entry)| {
            Arc::new(External {
                at: Shown {
                    generation: listing.generation,
                    plugin,
                },
                entry: entry.clone(),
            })
        })
        .collect()
}

#[derive(Clone, Copy, Default)]
pub struct Refreshed {
    pub listing: bool,
    pub drawing: bool,
}

pub enum Status {
    Stopped,
    Reloading,
    Loaded {
        plugins: usize,
        problems: Vec<String>,
    },
}

fn with_state<T>(use_state: impl FnOnce(&mut State) -> T) -> Option<T> {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    state.as_mut().map(use_state)
}

pub fn create(pid: u32) {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if state.is_some() {
        return;
    }
    match unsafe { State::new(pid) } {
        Ok(new) => *state = Some(new),
        Err(error) => agent_log!("External plugins are off: {error}."),
    }
}

pub fn close() {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).take();
}

pub fn refresh() -> Refreshed {
    with_state(State::refresh).unwrap_or_default()
}

pub fn all() -> Vec<Arc<External>> {
    with_state(|state| state.plugins.clone()).unwrap_or_default()
}

pub fn show(index: Option<usize>) {
    with_state(|state| {
        let shown = index.and_then(|index| Some(state.plugins.get(index)?.at));
        if state.shown != shown {
            state.shown = shown;
            state.shared.show(shown);
            state.wake();
        }
    });
}

pub fn reload() {
    with_state(|state| {
        state.shared.reload();
        state.wake();
    });
}

pub fn status() -> Status {
    with_state(|state| match &state.listing {
        Some(listing) if listing.reloads != state.shared.reloads() => Status::Reloading,
        Some(listing) => Status::Loaded {
            plugins: state.plugins.len(),
            problems: listing.problems.clone(),
        },
        None => Status::Stopped,
    })
    .unwrap_or(Status::Stopped)
}

pub struct External {
    at: Shown,
    entry: Entry,
}

impl External {
    pub fn id(&self) -> &str {
        &self.entry.id
    }

    fn drawing(&self) -> Option<Arc<Drawing>> {
        let drawing = with_state(|state| state.drawing.clone())?;
        (drawing.generation == self.at.generation && drawing.plugin == self.at.plugin)
            .then_some(drawing)
    }
}

impl Plugin for External {
    fn name(&self) -> &str {
        &self.entry.name
    }

    fn icon(&self) -> Icon<'_> {
        &self.entry.icon
    }

    fn draw(&self, panel: &mut Panel) {
        match self.drawing() {
            Some(drawing) => draw_items(panel, self.at, &drawing),
            None => panel.label("Loading..."),
        }
    }
}

fn press(press: Press) {
    with_state(|state| {
        state.shared.press(press);
        state.wake();
    });
}

fn draw_items(panel: &mut Panel, at: Shown, drawing: &Drawing) {
    for (index, item) in (0..).zip(&drawing.items) {
        let number = drawing.number;
        let send = move |value: i32| {
            press(Press {
                shown: at,
                drawing: number,
                item: index,
                value,
            })
        };
        match item {
            Item::Label {
                text,
                color,
                font,
                centered,
            } => {
                let mut label = Label::new(text.as_str()).font(match font {
                    wire::Font::Small => Font::Small,
                    wire::Font::Normal => Font::Normal,
                    wire::Font::Bold => Font::Bold,
                });
                if let Some(color) = *color {
                    label = label.color(color);
                }
                if *centered {
                    label = label.centered();
                }
                panel.label(label);
            }
            Item::Header { text } => panel.header(text.as_str()),
            Item::Value { label, value } => panel.value(label, value),
            Item::Gap { height } => panel.gap(*height),
            Item::Checkbox { label, checked } => {
                panel.checkbox(label.as_str(), *checked, move |on| send(on.into()))
            }
            Item::Button { text } => panel.button(Face::text(text.as_str()), text, move || send(0)),
            Item::Dropdown {
                name,
                options,
                selected,
            } => {
                let options: Vec<&str> = options.iter().map(String::as_str).collect();
                panel.dropdown(name, &options, *selected as usize, move |option| {
                    send(option as i32)
                });
            }
            Item::Slider {
                name,
                min,
                max,
                value,
            } => panel.slider(name, *min..=*max, *value, send),
            Item::Tabs { names, selected } => {
                let faces: Vec<(&str, Face)> = names
                    .iter()
                    .map(|name| (name.as_str(), Face::text(name.as_str())))
                    .collect();
                panel.tab_row(&faces, *selected as usize, move |tab| send(tab as i32));
            }
            Item::Item { item, text } => panel.item(item, text),
            Item::Grid { cells } => panel.grid(cells, move |cell| send(cell as i32)),
        }
    }
}
