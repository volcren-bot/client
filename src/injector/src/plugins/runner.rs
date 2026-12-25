use std::{
    cell::Cell,
    collections::VecDeque,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use decode::plugins::{Font, Item, checked};
use decode::shapes::Shape;
use mlua::{Function, Lua, LuaSerdeExt, Table};

use super::{action::Action, consent, package::Package};
use crate::{
    debug_shapes::validate,
    http::{Request, Response},
    sandbox::{PluginSource, ScriptResponse, load_plugin, to_lua, world_shape},
};

const REDRAW: Duration = Duration::from_millis(100);
const UPDATE_MS: u64 = 600;
const UPDATE_LIMITS_MS: [u64; 2] = [100, 60_000];
const CALL_LIMIT: Duration = Duration::from_secs(5);
const KEPT_DRAWINGS: usize = 16;
const PROBLEM_COLOR: i32 = 0xff_5040;
const LINE_LETTERS: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Show(bool),
    Press {
        drawing: u32,
        item: u32,
        value: i32,
        text: String,
    },
    Answer {
        number: u32,
        answer: Result<Response, String>,
    },
}

pub trait Output {
    fn draw(&self, number: u32, items: &[Item]);
    fn log(&self, text: &str);
    fn request(&self, number: u32, request: Request);
    fn act(&self, action: Action) -> Result<(), String>;
    fn acting(&self) -> bool;
    fn stop_acting(&self);
    fn paint(&self, shapes: Vec<Shape>) -> Result<(), String>;
}

struct Script {
    lua: Lua,
    render: Function,
    update: Option<Function>,
    paint: Option<Function>,
    answer: Function,
    update_every: Duration,
    pressing: Rc<Cell<bool>>,
    deadline: Rc<Cell<Instant>>,
    handlers: VecDeque<(u32, Table)>,
}

impl Script {
    fn start(
        package: &Package,
        pid: Option<u32>,
        stop: Arc<AtomicBool>,
        output: Rc<dyn Output>,
        limit: Duration,
    ) -> Result<Self, String> {
        let deadline = Rc::new(Cell::new(Instant::now() + limit));
        let until = deadline.clone();
        let interrupt = move || {
            if stop.load(Ordering::Relaxed) {
                return Err("the plugin was stopped".to_owned());
            }
            if Instant::now() > until.get() {
                return Err("the plugin took too long".to_owned());
            }
            Ok(())
        };
        let source = PluginSource {
            dir: &package.dir,
            main: &package.main,
            modules: package.modules.clone(),
            sdk_dir: None,
            settings: &package.settings,
            data: package.data.clone(),
        };
        let pressing = Rc::new(Cell::new(false));
        let (log, pressed) = (output.clone(), pressing.clone());
        let asks = package.consent.is_some();
        let print = move |line: String| log.log(&line);
        let (lua, value) = load_plugin(source, pid, print, interrupt, |lua| {
            add_actions(lua, output, pressed, asks)
        })
        .map_err(|error| error.to_string())?;
        let plugin = value
            .as_table()
            .ok_or("main.luau must return Plugin.new(...)")?;
        let render = plugin
            .get("render")
            .map_err(|_| "main.luau must return Plugin.new(...)")?;
        let update = plugin.get("update").map_err(|error| error.to_string())?;
        let paint = plugin.get("paint").map_err(|error| error.to_string())?;
        let answer = plugin.get("answer").map_err(|error| error.to_string())?;
        let interval: Option<f64> = plugin.get("interval").map_err(|error| error.to_string())?;
        let [least, most] = UPDATE_LIMITS_MS;
        let interval = interval.map_or(UPDATE_MS, |ms| (ms as u64).clamp(least, most));
        Ok(Self {
            lua,
            render,
            update,
            paint,
            answer,
            update_every: Duration::from_millis(interval),
            pressing,
            deadline,
            handlers: VecDeque::new(),
        })
    }

    fn allow(&self, limit: Duration) {
        self.deadline.set(Instant::now() + limit);
    }

    fn render(&self) -> Result<(Vec<Item>, Table), String> {
        let (items, handlers): (mlua::Value, Table) =
            self.render.call(()).map_err(|error| error.to_string())?;
        let items: Vec<Item> = self
            .lua
            .from_value(items)
            .map_err(|error| error.to_string())?;
        Ok((checked(items)?, handlers))
    }

    fn keep(&mut self, number: u32, handlers: Table) {
        if self.handlers.len() == KEPT_DRAWINGS {
            self.handlers.pop_front();
        }
        self.handlers.push_back((number, handlers));
    }

    fn press(&self, drawing: u32, item: u32, value: i32, text: &str) -> Result<(), String> {
        let Some((_, handlers)) = self.handlers.iter().find(|(number, _)| *number == drawing)
        else {
            return Ok(());
        };
        let handler: Option<Function> = handlers
            .get(item + 1)
            .map_err(|error: mlua::Error| error.to_string())?;
        match handler {
            Some(handler) => {
                self.pressing.set(true);
                let called = handler.call((value, text));
                self.pressing.set(false);
                called.map_err(|error| error.to_string())
            }
            None => Ok(()),
        }
    }

    fn answer(&self, number: u32, answer: Result<Response, String>) -> Result<(), String> {
        let call = || -> mlua::Result<()> {
            match answer {
                Ok(response) => {
                    let data: Option<serde_json::Value> = serde_json::from_str(&response.body).ok();
                    let answer = to_lua(&self.lua, &ScriptResponse::new(response))?;
                    let table = answer.as_table().ok_or(mlua::Error::UserDataTypeMismatch)?;
                    table.set("data", to_lua(&self.lua, &data)?)?;
                    self.answer.call((number, answer))
                }
                Err(error) => self.answer.call((number, mlua::Nil, error)),
            }
        };
        call().map_err(|error| error.to_string())
    }

    fn paint(&self) -> Result<Vec<Shape>, String> {
        let Some(paint) = &self.paint else {
            return Ok(Vec::new());
        };
        let painted = || -> mlua::Result<Vec<Shape>> {
            let shapes: Vec<Table> = paint.call(())?;
            shapes.iter().map(world_shape).collect()
        };
        let shapes = painted().map_err(|error| error.to_string())?;
        validate(&shapes)?;
        Ok(shapes)
    }

    fn update(&self) -> Result<(), String> {
        match &self.update {
            Some(update) => update.call(()).map_err(|error| error.to_string()),
            None => Ok(()),
        }
    }
}

fn add_actions(
    lua: &Lua,
    output: Rc<dyn Output>,
    pressing: Rc<Cell<bool>>,
    asks: bool,
) -> mlua::Result<()> {
    let globals = lua.globals();
    let (asked, requests) = (Cell::new(0), output.clone());
    let request = lua.create_function(move |lua, options: mlua::Value| {
        if !asks {
            let why = "Plugin.request needs a consent text in manifest.json";
            return Err(mlua::Error::RuntimeError(why.into()));
        }
        let request: Request = lua.from_value(options)?;
        request.validate().map_err(mlua::Error::RuntimeError)?;
        asked.set(asked.get() + 1);
        requests.request(asked.get(), request);
        Ok(asked.get())
    })?;
    globals.set("plugin_request", request)?;
    let actor = output.clone();
    let act = move |action| {
        if !pressing.get() {
            let why = "a plugin only acts while a control calls back";
            return Err(mlua::Error::RuntimeError(why.into()));
        }
        Ok(match actor.act(action) {
            Ok(()) => (true, None),
            Err(why) => (false, Some(why)),
        })
    };
    let solve = act.clone();
    let hop = lua.create_function(move |_, world: u32| act(Action::Hop(world)))?;
    globals.set("plugin_hop", hop)?;
    let solve = lua.create_function(move |_, ()| solve(Action::SolvePuzzle))?;
    globals.set("plugin_solve_puzzle", solve)?;
    let actor = output.clone();
    let acting = lua.create_function(move |_, ()| Ok(actor.acting()))?;
    globals.set("plugin_acting", acting)?;
    let stop = lua.create_function(move |_, ()| {
        output.stop_acting();
        Ok(())
    })?;
    globals.set("plugin_stop_acting", stop)
}

pub fn wrapped(text: &str, letters: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        for (at, part) in word.as_bytes().chunks(letters).enumerate() {
            let part = String::from_utf8_lossy(part);
            let line = lines.last_mut().unwrap();
            if !line.is_empty() && (at > 0 || line.len() + 1 + part.len() > letters) {
                lines.push(part.into_owned());
            } else {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(&part);
            }
        }
    }
    lines
}

pub fn line(text: &str, color: Option<i32>) -> Item {
    Item::Label {
        text: decode::plugins::clean(text),
        color,
        font: Font::Normal,
        centered: false,
    }
}

fn failure(error: &str) -> Vec<Item> {
    let reason = error.lines().next().unwrap_or_default();
    let reason = reason.strip_prefix("runtime error: ").unwrap_or(reason);
    let mut items = vec![line("This plugin stopped:", None)];
    items.extend(
        wrapped(reason, LINE_LETTERS)
            .iter()
            .map(|words| line(words, Some(PROBLEM_COLOR))),
    );
    items
}

struct Runner {
    script: Result<Script, Vec<Item>>,
    output: Rc<dyn Output>,
    limit: Duration,
    number: u32,
    drawn: Option<Vec<Item>>,
    painted: Vec<Shape>,
    paint_problem: Option<String>,
}

impl Runner {
    fn attempt(&mut self, call: impl FnOnce(&mut Script) -> Result<(), String>) {
        let Ok(script) = &mut self.script else {
            return;
        };
        script.allow(self.limit);
        if let Err(error) = call(script) {
            self.output.log(&format!("Stopped: {error}"));
            self.script = Err(failure(&error));
        }
    }

    fn paints(&self) -> bool {
        !self.painted.is_empty() || matches!(&self.script, Ok(script) if script.paint.is_some())
    }

    fn paint(&mut self) {
        let mut fresh = Vec::new();
        self.attempt(|script| {
            fresh = script.paint()?;
            Ok(())
        });
        if fresh == self.painted {
            return;
        }
        let problem = self.output.paint(fresh.clone()).err();
        if problem.is_none() {
            self.painted = fresh;
        }
        if problem != self.paint_problem {
            if let Some(error) = &problem {
                self.output
                    .log(&format!("The drawing can't be shown: {error}."));
            }
            self.paint_problem = problem;
        }
    }

    fn draw(&mut self) {
        let next = self.number.wrapping_add(1);
        let mut fresh = None;
        let drawn = self.drawn.take();
        self.attempt(|script| {
            let (items, handlers) = script.render()?;
            if drawn.as_ref() != Some(&items) {
                script.keep(next, handlers);
                fresh = Some(items);
            }
            Ok(())
        });
        if let Err(problem) = &self.script {
            fresh = (drawn.as_ref() != Some(problem)).then(|| problem.clone());
        }
        match fresh {
            Some(items) => {
                self.number = next;
                self.output.draw(next, &items);
                self.drawn = Some(items);
            }
            None => self.drawn = drawn,
        }
    }
}

pub fn run(
    package: &Package,
    pid: Option<u32>,
    messages: &Receiver<Message>,
    stop: Arc<AtomicBool>,
    output: Rc<dyn Output>,
) {
    run_within(package, pid, messages, stop, output, CALL_LIMIT);
}

fn run_within(
    package: &Package,
    pid: Option<u32>,
    messages: &Receiver<Message>,
    stop: Arc<AtomicBool>,
    output: Rc<dyn Output>,
    limit: Duration,
) {
    let Some(agreed) = consent::wait(package, messages, &stop, &*output) else {
        return;
    };
    let script = Script::start(package, pid, stop.clone(), output.clone(), limit);
    let mut runner = Runner {
        script: script.map_err(|error| {
            output.log(&format!("Not started: {error}"));
            failure(&error)
        }),
        output,
        limit,
        number: agreed.number,
        drawn: None,
        painted: Vec::new(),
        paint_problem: None,
    };
    let mut shown = agreed.shown;
    let mut next_update = Instant::now();
    loop {
        let until_update = next_update.saturating_duration_since(Instant::now());
        let wait = if shown || runner.paints() {
            until_update.min(REDRAW)
        } else {
            until_update
        };
        let mut message = match messages.recv_timeout(wait) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        while let Some(received) = message {
            match received {
                Message::Show(on) => {
                    shown = on;
                    runner.drawn = None;
                }
                Message::Press {
                    drawing,
                    item,
                    value,
                    text,
                } => runner.attempt(|script| script.press(drawing, item, value, &text)),
                Message::Answer { number, answer } => {
                    runner.attempt(|script| script.answer(number, answer));
                }
            }
            message = messages.try_recv().ok();
        }
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if Instant::now() >= next_update {
            runner.attempt(|script| script.update());
            let every = runner.script.as_ref().map(|script| script.update_every);
            next_update = Instant::now() + every.unwrap_or(Duration::from_millis(UPDATE_MS));
        }
        if shown {
            runner.draw();
        }
        if runner.paints() {
            runner.paint();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, path::PathBuf, sync::mpsc, thread};

    use decode::plugins::ButtonStyle;

    use super::*;
    use crate::plugins::consent::Consent;

    enum Seen {
        Drawn(u32, Vec<Item>),
        Logged(String),
        Asked(u32, Request),
        Acted(Action),
        Painted(Vec<Shape>),
    }

    struct Sent(mpsc::Sender<Seen>);

    impl Output for Sent {
        fn draw(&self, number: u32, items: &[Item]) {
            let _ = self.0.send(Seen::Drawn(number, items.to_vec()));
        }

        fn log(&self, text: &str) {
            let _ = self.0.send(Seen::Logged(text.to_owned()));
        }

        fn request(&self, number: u32, request: Request) {
            let _ = self.0.send(Seen::Asked(number, request));
        }

        fn act(&self, action: Action) -> Result<(), String> {
            let _ = self.0.send(Seen::Acted(action));
            Err("a script is running".into())
        }

        fn acting(&self) -> bool {
            false
        }

        fn stop_acting(&self) {}

        fn paint(&self, shapes: Vec<Shape>) -> Result<(), String> {
            let refused = shapes.len() == 1;
            let _ = self.0.send(Seen::Painted(shapes));
            if refused {
                Err("no room".into())
            } else {
                Ok(())
            }
        }
    }

    struct Running {
        messages: Option<mpsc::Sender<Message>>,
        seen: mpsc::Receiver<Seen>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Running {
        fn start(files: &[(&str, &str)]) -> Self {
            Self::start_within(files, Duration::from_secs(2))
        }

        fn start_within(files: &[(&str, &str)], limit: Duration) -> Self {
            Self::start_with(files, limit, Vec::new(), PathBuf::new())
        }

        fn start_with(
            files: &[(&str, &str)],
            limit: Duration,
            settings: Vec<serde_json::Value>,
            data: PathBuf,
        ) -> Self {
            Self::start_asking(files, limit, settings, data, None)
        }

        fn start_asking(
            files: &[(&str, &str)],
            limit: Duration,
            settings: Vec<serde_json::Value>,
            data: PathBuf,
            consent: Option<Consent>,
        ) -> Self {
            let modules: HashMap<String, String> = files
                .iter()
                .map(|&(name, text)| (name.to_owned(), text.to_owned()))
                .collect();
            let package = Package {
                id: "test".into(),
                name: "Test".into(),
                order: None,
                icon: Vec::new(),
                dir: PathBuf::from("/plugins/test"),
                main: modules["main.luau"].clone(),
                modules,
                settings,
                data,
                consent,
            };
            let (messages, received) = mpsc::channel();
            let (sent, seen) = mpsc::channel();
            let thread = thread::spawn(move || {
                let stop = Arc::new(AtomicBool::new(false));
                run_within(&package, None, &received, stop, Rc::new(Sent(sent)), limit);
            });
            Self {
                messages: Some(messages),
                seen,
                thread: Some(thread),
            }
        }

        fn send(&self, message: Message) {
            self.messages.as_ref().unwrap().send(message).unwrap();
        }

        fn next(&self) -> Seen {
            self.seen.recv_timeout(Duration::from_secs(60)).unwrap()
        }

        fn drawn(&self) -> (u32, Vec<Item>) {
            loop {
                if let Seen::Drawn(number, items) = self.next() {
                    return (number, items);
                }
            }
        }

        fn logged(&self) -> String {
            loop {
                if let Seen::Logged(text) = self.next() {
                    return text;
                }
            }
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            self.messages.take();
            self.thread.take().unwrap().join().unwrap();
        }
    }

    const CONTROLS: &str = r#"
        local Plugin = require("@volcren/plugin")
        local Names = require("./data/names")
        local ticked, picked, level, presses, found = false, 2, 5, 0, ""
        return Plugin.new({
            draw = function(panel)
                panel:value(Names.presses, presses)
                panel:checkbox("Tick", ticked, function(on) ticked = on end)
                panel:dropdown("Pick", { "a", "b", "c" }, picked, function(at) picked = at end)
                panel:slider("Level", 0, 9, level, function(value) level = value end)
                panel:button("Press", function() presses += 1 end, "flat")
                panel:edit("Find", found, function(text) found = text end)
                panel:number("Exact", 0, 100, level, function(value) level = value end)
                panel:spinner("Steps", 0, 100, level, function(value) level = value end)
                panel:box("Inside", function()
                    panel:checkbox("Deep", ticked, function(on) ticked = not on end)
                end, 120)
                panel:label("done", { color = 0x00ff00, centered = true })
            end,
        })
    "#;

    fn controls() -> Running {
        Running::start(&[
            ("main.luau", CONTROLS),
            ("data/names.luau", "return { presses = 'Presses' }"),
        ])
    }

    #[test]
    fn every_control_calls_back_and_the_panel_follows() {
        let plugin = controls();
        plugin.send(Message::Show(true));
        let (number, items) = plugin.drawn();
        assert_eq!(items.len(), 12);
        assert!(matches!(
            &items[8],
            Item::Box {
                height: Some(120),
                ..
            }
        ));
        assert_eq!(items[10], Item::BoxEnd);
        for (item, value) in [(9, 0), (2, 2), (3, 8), (5, 0), (7, 9), (4, 0)] {
            plugin.send(Message::Press {
                drawing: number,
                item,
                value,
                text: "ore".into(),
            });
        }
        let changed = loop {
            let (_, items) = plugin.drawn();
            if items[0]
                == (Item::Value {
                    label: "Presses".into(),
                    value: "1".into(),
                })
            {
                break items;
            }
        };
        assert!(matches!(
            changed[4],
            Item::Button {
                style: ButtonStyle::Flat,
                ..
            }
        ));
        assert!(matches!(changed[1], Item::Checkbox { checked: true, .. }));
        assert!(matches!(changed[2], Item::Dropdown { selected: 2, .. }));
        assert!(matches!(changed[3], Item::Slider { value: 9, .. }));
        assert!(matches!(&changed[5], Item::Edit { text, .. } if text == "ore"));
        for (item, stepped) in [(6, false), (7, true)] {
            assert!(
                matches!(changed[item], Item::Number { value: 9, steps, .. } if steps == stepped)
            );
        }
        assert_eq!(
            changed[11],
            Item::Label {
                text: "done".into(),
                color: Some(0x00_ff00),
                font: Font::Normal,
                centered: true,
            }
        );
    }

    #[test]
    fn an_unchanged_panel_is_drawn_once_and_again_when_reopened() {
        let plugin = controls();
        plugin.send(Message::Show(true));
        plugin.drawn();
        assert!(plugin.seen.recv_timeout(REDRAW * 4).is_err());
        plugin.send(Message::Show(false));
        plugin.send(Message::Show(true));
        plugin.drawn();
    }

    fn stopped(main: &str) -> String {
        stopped_by(Running::start(&[("main.luau", main)]))
    }

    fn stopped_by(plugin: Running) -> String {
        plugin.send(Message::Show(true));
        let logged = plugin.logged();
        let (_, items) = plugin.drawn();
        assert!(
            matches!(&items[0], Item::Label { text, .. } if text == "This plugin stopped:"),
            "{items:?}"
        );
        assert!(!format!("{items:?}").contains("runtime error"), "{items:?}");
        logged
    }

    #[test]
    fn a_plugin_that_fails_or_hangs_says_so_in_its_panel() {
        assert!(stopped("while true do pcall(function() end) end").contains("took too long"));
        assert!(stopped("return 5").contains("must return Plugin.new"));
        let draw = |body: &str| {
            stopped(&format!(
                "return require('@volcren/plugin').new({{ draw = function(panel) {body} end }})"
            ))
        };
        assert!(draw("error('broken draw')").contains("broken draw"));
        assert!(draw("while true do end").contains("took too long"));
        assert!(draw("panel:slider('s', 5, 5, 5, print)").contains("can't go from 5 to 5"));
    }

    #[test]
    fn a_request_is_answered_later_and_a_hop_needs_a_press() {
        let main = r#"
            local Plugin = require("@volcren/plugin")
            local shown = "none"
            Plugin.request({ url = "https://example.com" }, function(response, problem)
                shown = if response then response.data[1].world else problem
                if not response then
                    Plugin.request({ url = "https://example.com/again" }, function(response)
                        shown = response.data[1].world
                    end)
                end
            end)
            return Plugin.new({ interval = 100, draw = function(panel)
                panel:value("World", shown)
                panel:button("Hop", function() shown = select(2, Plugin.hop(342)) end)
            end })
        "#;
        let folder = std::env::temp_dir().join(format!("plugin-consent-{}", std::process::id()));
        let consent = Consent::new("Go online?\nIt is needed.".into(), &folder, "test");
        let start = || {
            Running::start_asking(
                &[("main.luau", main)],
                Duration::from_secs(2),
                Vec::new(),
                PathBuf::new(),
                Some(consent.clone()),
            )
        };
        let plugin = start();
        plugin.send(Message::Show(true));
        let answer = |drawing, value| {
            plugin.send(Message::Press {
                drawing,
                item: 0,
                value,
                text: String::new(),
            })
        };
        let (question, items) = plugin.drawn();
        assert!(matches!(&items[0], Item::Modal { lines, .. } if lines.len() == 2));
        answer(question, 0);
        let (refused, items) = plugin.drawn();
        assert!(!matches!(&items[0], Item::Modal { .. }));
        answer(question, 1);
        answer(refused, 0);
        let (question, items) = plugin.drawn();
        assert!(matches!(&items[0], Item::Modal { .. }));
        assert!(!consent.file.exists());
        answer(question, 1);
        let asked = || loop {
            if let Seen::Asked(number, request) = plugin.next() {
                return (number, request.url);
            }
        };
        let shows = |wanted: &str| loop {
            let (number, items) = plugin.drawn();
            if matches!(&items[0], Item::Value { value, .. } if value == wanted) {
                return number;
            }
        };
        let (number, url) = asked();
        assert_eq!(url, "https://example.com");
        plugin.send(Message::Answer {
            number,
            answer: Err("not allowed".into()),
        });
        let (number, url) = asked();
        assert_eq!(url, "https://example.com/again");
        plugin.send(Message::Answer {
            number,
            answer: Ok(Response {
                status: 200,
                headers: Default::default(),
                body: r#"[{"world":302}]"#.into(),
            }),
        });
        let drawing = shows("302");
        plugin.send(Message::Press {
            drawing,
            item: 1,
            value: 0,
            text: String::new(),
        });
        loop {
            if let Seen::Acted(action) = plugin.next() {
                assert_eq!(action, Action::Hop(342));
                break;
            }
        }
        shows("a script is running");
        let again = start();
        assert!(matches!(again.next(), Seen::Asked(..)));
        std::fs::remove_file(&consent.file).unwrap();
        std::fs::remove_dir(&folder).unwrap();
        let silent = "require('@volcren/plugin').request({ url = 'https://example.com' }, print)";
        assert!(stopped(silent).contains("needs a consent text"));
        let early = "require('@volcren/plugin').hop(302)";
        assert!(stopped(early).contains("only acts while a control calls back"));
    }

    #[test]
    fn a_plugin_paints_without_its_panel_and_a_failure_wipes_it() {
        let main = r#"
            local Draw = require("@volcren/draw")
            local Plugin = require("@volcren/plugin")
            local painted = 0
            return Plugin.new({ draw = function() end, paint = function(canvas)
                painted += 1
                if painted > 3 then error("no more") end
                canvas:outline({ { x = 3200, y = 3201 } }, Draw.RED, 2)
                canvas:label({ x = 3200, y = 3201 }, "Here", Draw.WHITE)
                canvas:screen_box({ x = 10, y = 20, width = 5, height = 5 }, Draw.GREEN)
                canvas:screen_circle({ x = 10, y = 20 }, 8, Draw.BLUE)
                canvas:screen_arrow({ x = 0, y = 0 }, { x = 40, y = 0 }, Draw.YELLOW)
                canvas:screen_label({ x = 10, y = 20 }, "Moves", Draw.WHITE, true, true)
            end })
        "#;
        let plugin = Running::start(&[("main.luau", main)]);
        let painted = || loop {
            if let Seen::Painted(shapes) = plugin.next() {
                return shapes;
            }
        };
        let shapes = painted();
        let paths = |shape: &&Shape| matches!(shape, Shape::Path { .. });
        assert_eq!(shapes.iter().filter(paths).count(), 4);
        assert!(shapes.iter().any(
            |shape| matches!(shape, Shape::ScreenLabel { text, centered: true, .. } if text == "Moves")
        ));
        assert!(painted().is_empty());
    }

    #[test]
    fn a_drawing_that_was_not_shown_is_tried_again_and_logged_once() {
        let main = r#"
            local Draw = require("@volcren/draw")
            local Plugin = require("@volcren/plugin")
            return Plugin.new({ draw = function() end, paint = function(canvas)
                canvas:screen_circle({ x = 10, y = 20 }, 8, Draw.BLUE)
            end })
        "#;
        let plugin = Running::start(&[("main.luau", main)]);
        let (mut tries, mut logged) = (0, 0);
        while tries < 4 {
            match plugin.next() {
                Seen::Painted(_) => tries += 1,
                Seen::Logged(line) => {
                    assert!(line.contains("no room"), "{line}");
                    logged += 1;
                }
                _ => {}
            }
        }
        assert_eq!(logged, 1);
    }

    #[test]
    fn a_plugin_cannot_fill_the_memory() {
        let main = "local t = {} while true do t[#t+1] = string.rep('x', 1e6) .. #t end";
        let limit = Duration::from_secs(60);
        let plugin = Running::start_within(&[("main.luau", main)], limit);
        assert!(stopped_by(plugin).contains("memory"));
    }

    #[test]
    fn plugins_cannot_act_or_leave_their_folder() {
        for name in [
            "click",
            "type_text",
            "menu",
            "bank_pin_enter",
            "act",
            "sleep",
            "http_request",
        ] {
            let logged = stopped(&format!("{name}()"));
            assert!(
                logged.contains(&format!("plugins can't use '{name}'")),
                "{logged}"
            );
        }
        assert!(stopped("require('../other/main')").contains("not found"));
        assert!(stopped("require('/etc/passwd')").contains("cannot require"));
    }

    #[test]
    fn settings_have_a_page_of_their_own_and_are_saved() {
        let dir = std::env::temp_dir().join(format!("plugin-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let main = r#"
            local Plugin = require("@volcren/plugin")
            return Plugin.new({ title = "Bank", draw = function(panel)
                panel:value("Vault", tostring(Plugin.setting("vault")))
                panel:grid({ { id = 995, count = 5, name = "Coins" } }, print)
            end })
        "#;
        let settings = vec![
            serde_json::json!({ "id": "vault", "kind": "check", "label": "Vault", "default": true }),
        ];
        let start = || {
            let plugin = Running::start_with(
                &[("main.luau", main)],
                Duration::from_secs(5),
                settings.clone(),
                dir.clone(),
            );
            plugin.send(Message::Show(true));
            plugin
        };
        let shown = |items: &[Item]| match &items[1] {
            Item::Value { value, .. } => value.clone(),
            other => panic!("{other:?}"),
        };
        let plugin = start();
        let press = |drawing, item, value| {
            plugin.send(Message::Press {
                drawing,
                item,
                value,
                text: "ore".into(),
            });
            plugin.drawn()
        };
        let (number, items) = plugin.drawn();
        assert_eq!(shown(&items), "true");
        assert!(matches!(&items[2], Item::Grid { cells } if cells[0].id == 995));
        let (number, items) = press(number, 0, 1);
        assert!(matches!(items[1], Item::Checkbox { checked: true, .. }));
        let (number, items) = press(number, 1, 0);
        assert!(matches!(items[1], Item::Checkbox { checked: false, .. }));
        assert_eq!(shown(&press(number, 0, 0).1), "false");
        drop(plugin);
        assert_eq!(shown(&start().drawn().1), "false");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn bundled(id: &str) -> Package {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        let (packages, problems) = crate::plugins::package::scan(&folder, &std::env::temp_dir());
        assert!(problems.is_empty(), "{problems:?}");
        packages
            .into_iter()
            .find(|package| package.id == id)
            .unwrap()
    }

    fn check_bundled(id: &str, main: &str) {
        let mut package = bundled(id);
        package.data = std::env::temp_dir().join("no-such-plugin-data");
        let stop = Arc::new(AtomicBool::new(false));
        let (sent, seen) = mpsc::channel();
        let output = Rc::new(Sent(sent));
        let limit = Duration::from_secs(60);
        Script::start(&package, None, stop.clone(), output.clone(), limit).unwrap();
        package.main = main.into();
        Script::start(&package, None, stop, output, limit).unwrap();
        assert!(matches!(seen.recv(), Ok(Seen::Logged(line)) if line == "all good"));
    }

    #[test]
    fn banked_experience_counts_what_the_bank_can_become() {
        check_bundled(
            "banked_experience",
            r#"
            local Calculator = require("./calculator")
            local Stats = require("@volcren/stats")
            local function input(skill, owned)
                return {
                    skill = skill, level = 99, outputs = true, xp_rate = 1, owned = owned,
                    choices = { activities = {}, ignored = {}, modifiers = {} },
                }
            end
            local function check(what, found, wanted)
                assert(math.abs(found - wanted) < 1e-6, `{what}: {found}, not {wanted}`)
            end
            local function total(given) return Calculator.total(Calculator.rows(given)) end

            assert(#Calculator.skills == 12)
            check("level", Stats.level_for_xp(13034431), 99)
            check("below", Stats.level_for_xp(13034430), 98)
            local after, following, left = Calculator.after(0, 83)
            check("after", after, 2)
            check("following", following, 3)
            check("left", left, 91)

            local herbs = input("Herblore", { [257] = 10, [99] = 5 })
            herbs.choices.activities.RANARR_POTION_UNF = "PRAYER_POTION"
            check("ranarr", total(herbs), 15 * 87.5)
            local needs = Calculator.needs(Calculator.rows(herbs), { [231] = 4 })
            for _, need in needs do
                if need.id == 231 then
                    check("snape grass", need.needed, 15)
                    check("snape grass owned", need.owned, 4)
                end
            end
            herbs.outputs = false
            check("without outputs", total(herbs), 5 * 87.5)
            herbs.outputs = true
            herbs.choices.ignored.RANARR_WEED = true
            check("ignored herb", total(herbs), 5 * 87.5)
            herbs.level = 37
            check("level too low", total(herbs), 5 * 75)

            local bones = input("Prayer", { [536] = 100 })
            check("buried", total(bones), 7200)
            local function modifier(key)
                for _, found in Calculator.modifiers("Prayer") do
                    if found.key == key then return found end
                end
                error(key)
            end
            Calculator.toggle(bones.choices, modifier("gilded"), true)
            check("gilded", total(bones), 25200)
            Calculator.toggle(bones.choices, modifier("wilderness"), true)
            assert(not bones.choices.modifiers.gilded)
            check("wilderness", total(bones), 50400)
            for _, piece in modifier("zealot").pieces do
                bones.choices.modifiers[Calculator.piece_key(modifier("zealot"), piece)] = true
            end
            check("zealot", total(bones), 100 * 530.53)

            local counts = Calculator.counted({
                { id = 1512, quantity = 3 }, { id = 1511, quantity = 2 }, { id = 4151, quantity = 1 },
            })
            check("noted logs", counts[1511], 5)
            assert(counts[4151] == nil)
            print("all good")
            return { render = print, answer = print }
        "#,
        );
    }

    #[test]
    fn tears_of_guthix_reads_the_streams_and_sorts_the_worlds() {
        check_bundled(
            "tears_of_guthix",
            r#"
            local LoginWorldSwitcher = require("@volcren/login_world_switcher")
            local Streams = require("./streams")
            local Worlds = require("./worlds")
            local function check(what, found, wanted)
                assert(found == wanted, `{what}: {found}, not {wanted}`)
            end

            local function watch(events, from, to)
                local streams, placed, at, finished = Streams.new(), {}, 1, 0
                for time = from, to, 200 do
                    while events[at] and events[at].time <= time do
                        placed = table.clone(placed)
                        if events[at].off then placed[events[at].off] = nil end
                        placed[events[at].tile] = events[at].colour
                        at += 1
                    end
                    if Streams.see(streams, time, placed) then finished += 1 end
                end
                return streams, finished
            end
            local function cycles(order, count, step)
                local events = {}
                for cycle = 0, count - 1 do
                    for index = 1, 6 do
                        table.insert(events, {
                            time = 1000 + cycle * 9600 + index * (step or 600),
                            tile = `{cycle % 2}:{index}`,
                            off = `{(cycle + 1) % 2}:{index}`,
                            colour = string.sub(order, index, index),
                        })
                    end
                end
                return events
            end
            local seen, finished = watch(cycles("gggbbb", 3), 0, 30000)
            check("order", seen.order, "gggbbb")
            check("once", finished, 1)
            check("joined halfway", watch(cycles("gbgbgb", 3), 2900, 30000).order, "gbgbgb")
            assert(not watch(cycles("gbgbgb", 1), 2900, 9000).complete)
            assert(not watch(cycles("gggbbb", 3, 0), 0, 30000).complete)
            assert(not watch(cycles("ggggbb", 3), 0, 30000).complete)

            local members = LoginWorldSwitcher.MEMBERS
            local worlds = {
                { id = 302, types = members }, { id = 303, types = members }, { id = 304, types = members },
                { id = 305, types = bit32.bor(members, LoginWorldSwitcher.PVP) }, { id = 301, types = 0 },
            }
            local reports = Worlds.read({
                { world_number = 302, hits = 9, stream_order = "gbgbgb" },
                { world_number = 303, hits = 2, stream_order = "gggbbb" },
                { world_number = 304, hits = 5, stream_order = "gggbbb" },
                { world_number = 305, hits = 7, stream_order = "bbbggg" },
                { world_number = 301, hits = 1, stream_order = "gggbbb" },
                { world_number = 999, hits = 1, stream_order = "gggbbb" },
                { world_number = 302, hits = 1, stream_order = "<col>" },
            })
            check("read", #reports, 6)
            check("not a list", Worlds.read("oops"), nil)
            check("wrong entry", Worlds.read({ { world_number = "302" } }), nil)
            local function list(hidden, column, ascending)
                local ids = {}
                for _, one in Worlds.list(reports, worlds, hidden, { column = column, ascending = ascending }) do
                    table.insert(ids, one.world)
                end
                return table.concat(ids, " ")
            end
            check("best first", list({ pvp = true }, Worlds.ORDER, true), "304 303 302")
            check("with pvp", list({}, Worlds.ORDER, true), "304 303 305 302")
            check("best only", list({ not_optimal = true, pvp = true }, Worlds.ORDER, true), "304 303")
            check("most hits", list({ pvp = true }, Worlds.HITS, false), "302 304 303")
            check("by world", list({ pvp = true }, Worlds.WORLD, true), "302 303 304")
            print("all good")
            return { render = print, answer = print }
        "#,
        );
    }

    #[test]
    fn puzzle_solver_follows_the_moves_and_learns_the_buttons() {
        check_bundled(
            "puzzle_solver",
            r#"
            local LightBox = require("@volcren/light_box")
            local PuzzleBox = require("@volcren/puzzle_box")
            local Lights = require("./lights")
            local Path = require("./path")
            local function check(what, found, wanted)
                assert(found == wanted, `{what}: {found}, not {wanted}`)
            end

            local board = {}
            for cell = 1, 24 do board[cell] = cell - 1 end
            board[25] = PuzzleBox.BLANK
            local seed = 7
            for _ = 1, 400 do
                seed = (seed * 1103515245 + 12345) % 2147483648
                board = PuzzleBox.slide(board, seed // 65536 % 25) or board
            end
            local path = Path.new(board)
            local count = #path.moves
            assert(count > 0)
            check("all left", Path.left(path), count)
            check("the gap first", board[Path.gaps(path, 4)[1] + 1], PuzzleBox.BLANK)
            check("four moves", #Path.gaps(path, 4), math.min(count, 4) + 1)
            local after = PuzzleBox.slide(board, path.moves[1])
            assert(Path.follow(path, after))
            check("one less", Path.left(path), count - 1)
            check("the gap moved", Path.gaps(path, 1)[1], path.moves[1])
            assert(Path.follow(path, board))
            check("back again", Path.left(path), count)
            for cell = 0, 24 do
                local other = PuzzleBox.slide(board, cell)
                if other and cell ~= path.moves[1] then assert(not Path.follow(path, other)) end
            end
            for _, cell in path.moves do board = PuzzleBox.slide(board, cell) end
            assert(PuzzleBox.is_solved(board) and Path.follow(path, board))
            check("none left", Path.left(path), 0)
            check("no arrows", #Path.gaps(path, 4), 1)

            local all = bit32.lshift(1, LightBox.LIGHT_COUNT) - 1
            local lights = Lights.new()
            local lit = bit32.bxor(all, 3)
            Lights.see(lights, 0, lit, nil)
            Lights.see(lights, 100, lit, 2)
            Lights.see(lights, 700, bit32.bxor(lit, 3), nil)
            check("learned", lights.effects[2], 3)
            check("untried", #Lights.untried(lights), 7)
            check("solved", #lights.plan, 0)
            Lights.see(lights, 800, all, 2)
            Lights.see(lights, 900, all, 3)
            Lights.see(lights, 1000, bit32.bxor(all, 12), nil)
            check("two buttons hovered", lights.effects[3], nil)
            check("no plan", lights.plan, nil)
            Lights.see(lights, 5000, bit32.bxor(all, 12), 3)
            Lights.see(lights, 5100, all, 3)
            check("learned later", lights.effects[3], 12)
            Lights.see(lights, 5200, bit32.bxor(all, 15), nil)
            check("both", #lights.plan, 2)
            print("all good")
            return { render = print, answer = print }
        "#,
        );
    }

    #[test]
    fn skill_calculator_counts_actions_like_the_original() {
        check_bundled(
            "skill_calculator",
            r#"
            local Actions = require("./data/actions")
            local Bonuses = require("./data/bonuses")
            local Calculator = require("./calculator")
            local function check(what, found, wanted)
                assert(found == wanted, `{what}: {found}, not {wanted}`)
            end
            local function action(skill, key)
                for _, found in Calculator.skill(skill).actions do
                    if found.key == key then return found end
                end
                error(`{skill} has no {key}`)
            end
            local function bonus(skill, key)
                for _, found in Calculator.bonuses(skill) do
                    if found.key == key then return found end
                end
                error(`{skill} has no {key}`)
            end
            local function tenths(skill, key, on, rate)
                local chosen = {}
                for _, name in on do
                    Calculator.toggle(chosen, bonus(skill, name), true)
                end
                return Calculator.xp_tenths(action(skill, key), Calculator.bonuses(skill), chosen, rate or 1)
            end

            check("skills", #Calculator.skills, 18)
            for _, skill in Actions do
                local seen = {}
                for _, one in skill.actions do
                    assert(not seen[one.key], one.key)
                    seen[one.key] = true
                end
            end
            for _, one in Bonuses do
                for _, key in one.only or {} do action(one.skill, key) end
                for _, key in one.except or {} do action(one.skill, key) end
                for _, key in one.conflicts or {} do bonus(one.skill, key) end
                for _, method in one.methods or {} do
                    local used = false
                    for _, other in Calculator.skill(one.skill).actions do
                        used = used or other.method == method
                    end
                    assert(used, `{one.key}: no action is {method}`)
                end
            end

            check("ore", tenths("Mining", "COPPER_ORE", {}), 175)
            check("rate", tenths("Mining", "COPPER_ORE", {}, 5), 875)
            check("outfit", tenths("Mining", "COPPER_ORE", { "PROSPECTOR_OUTFIT" }), 179)
            check("altar and robes", tenths("Prayer", "BONES", { "CHAOS_ALTAR", "ZEALOT_ROBES" }), 330)
            check("last altar wins", tenths("Prayer", "BONES", { "CHAOS_ALTAR", "ECTOFUNTUS" }), 180)
            check("robes replace", tenths("Prayer", "BONES", { "BONECRUSHER", "ZEALOT_ROBES" }), 47)
            check("not for fish", tenths("Prayer", "GUPPY", { "CHAOS_ALTAR" }), 40)
            check("no gauntlets", tenths("Smithing", "BRONZE_BAR", { "GOLDSMITH_GAUNTLETS" }), 62)
            check("tiara", tenths("Runecraft", "AIR_TIARA", { "DAEYALT_ESSENCE" }), 250)
            check("rune", tenths("Runecraft", "AIR_RUNE", { "DAEYALT_ESSENCE" }), 75)

            check("exact", Calculator.actions(350, 175), 20)
            check("one more", Calculator.actions(351, 175), 21)
            check("done", Calculator.actions(0, 175), 0)

            local function target(level, wanted_xp, ...)
                local found, xp = Calculator.target(...)
                check("target level", found, level)
                check("target xp", xp, wanted_xp)
            end
            target(2, 83, 1, 0, nil, -1)
            target(10, 1154, 1, 0, 1154, 5000)
            target(10, 1200, 1, 0, 1200, nil)
            target(20, 5000, 1, 0, nil, 5000)
            target(6, 512, 5, 400, 300, 300)
            target(126, 200000000, 126, 200000000, nil, nil)
            print("all good")
            return { render = print, answer = print }
        "#,
        );
    }

    #[test]
    fn long_reasons_are_cut_into_lines_that_fit() {
        let lines = wrapped(
            &format!("a few words then {}", "x".repeat(90)),
            LINE_LETTERS,
        );
        assert!(
            lines.iter().all(|line| line.len() <= LINE_LETTERS),
            "{lines:?}"
        );
        assert_eq!(lines.concat().matches('x').count(), 90);
    }
}
