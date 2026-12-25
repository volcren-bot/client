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
use mlua::{Function, Lua, LuaSerdeExt, Table};

use super::package::Package;
use crate::sandbox::{PluginSource, load_plugin};

const REDRAW: Duration = Duration::from_millis(100);
const UPDATE: Duration = Duration::from_millis(600);
const CALL_LIMIT: Duration = Duration::from_secs(5);
const KEPT_DRAWINGS: usize = 16;
const PROBLEM_COLOR: i32 = 0xff_5040;
const LINE_LETTERS: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Show(bool),
    Press { drawing: u32, item: u32, value: i32 },
}

pub trait Output {
    fn draw(&self, number: u32, items: &[Item]);
    fn log(&self, text: &str);
}

struct Script {
    lua: Lua,
    render: Function,
    update: Option<Function>,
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
        let print = move |line: String| output.log(&line);
        let (lua, value) =
            load_plugin(source, pid, print, interrupt).map_err(|error| error.to_string())?;
        let plugin = value
            .as_table()
            .ok_or("main.luau must return Plugin.new(...)")?;
        let render = plugin
            .get("render")
            .map_err(|_| "main.luau must return Plugin.new(...)")?;
        let update = plugin.get("update").map_err(|error| error.to_string())?;
        Ok(Self {
            lua,
            render,
            update,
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

    fn press(&self, drawing: u32, item: u32, value: i32) -> Result<(), String> {
        let Some((_, handlers)) = self.handlers.iter().find(|(number, _)| *number == drawing)
        else {
            return Ok(());
        };
        let handler: Option<Function> = handlers
            .get(item + 1)
            .map_err(|error: mlua::Error| error.to_string())?;
        match handler {
            Some(handler) => handler.call(value).map_err(|error| error.to_string()),
            None => Ok(()),
        }
    }

    fn update(&self) -> Result<(), String> {
        match &self.update {
            Some(update) => update.call(()).map_err(|error| error.to_string()),
            None => Ok(()),
        }
    }
}

fn wrapped(text: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        for (at, part) in word.as_bytes().chunks(LINE_LETTERS).enumerate() {
            let part = String::from_utf8_lossy(part);
            let line = lines.last_mut().unwrap();
            if !line.is_empty() && (at > 0 || line.len() + 1 + part.len() > LINE_LETTERS) {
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

fn failure(error: &str) -> Vec<Item> {
    let reason = error.lines().next().unwrap_or_default();
    let reason = reason.strip_prefix("runtime error: ").unwrap_or(reason);
    let label = |text: &str, color| Item::Label {
        text: decode::plugins::clean(text),
        color,
        font: Font::Normal,
        centered: false,
    };
    let mut items = vec![label("This plugin stopped:", None)];
    items.extend(
        wrapped(reason)
            .iter()
            .map(|line| label(line, Some(PROBLEM_COLOR))),
    );
    items
}

struct Runner {
    script: Result<Script, Vec<Item>>,
    output: Rc<dyn Output>,
    limit: Duration,
    number: u32,
    drawn: Option<Vec<Item>>,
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
    let script = Script::start(package, pid, stop.clone(), output.clone(), limit);
    let mut runner = Runner {
        script: script.map_err(|error| {
            output.log(&format!("Not started: {error}"));
            failure(&error)
        }),
        output,
        limit,
        number: 0,
        drawn: None,
    };
    let mut shown = false;
    let mut next_update = Instant::now();
    loop {
        let until_update = next_update.saturating_duration_since(Instant::now());
        let wait = if shown {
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
                } => runner.attempt(|script| script.press(drawing, item, value)),
            }
            message = messages.try_recv().ok();
        }
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if Instant::now() >= next_update {
            runner.attempt(|script| script.update());
            next_update = Instant::now() + UPDATE;
        }
        if shown {
            runner.draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, path::PathBuf, sync::mpsc, thread};

    use super::*;

    enum Seen {
        Drawn(u32, Vec<Item>),
        Logged(String),
    }

    struct Sent(mpsc::Sender<Seen>);

    impl Output for Sent {
        fn draw(&self, number: u32, items: &[Item]) {
            let _ = self.0.send(Seen::Drawn(number, items.to_vec()));
        }

        fn log(&self, text: &str) {
            let _ = self.0.send(Seen::Logged(text.to_owned()));
        }
    }

    struct Running {
        messages: Option<mpsc::Sender<Message>>,
        seen: mpsc::Receiver<Seen>,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Running {
        fn start(files: &[(&str, &str)]) -> Self {
            Self::start_within(files, Duration::from_millis(200))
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
            let modules: HashMap<String, String> = files
                .iter()
                .map(|&(name, text)| (name.to_owned(), text.to_owned()))
                .collect();
            let package = Package {
                id: "test".into(),
                name: "Test".into(),
                icon: Vec::new(),
                dir: PathBuf::from("/plugins/test"),
                main: modules["main.luau"].clone(),
                modules,
                settings,
                data,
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
        local ticked, picked, level, presses = false, 2, 5, 0
        return Plugin.new({
            draw = function(panel)
                panel:value(Names.presses, presses)
                panel:checkbox("Tick", ticked, function(on) ticked = on end)
                panel:dropdown("Pick", { "a", "b", "c" }, picked, function(at) picked = at end)
                panel:slider("Level", 0, 9, level, function(value) level = value end)
                panel:button("Press", function() presses += 1 end)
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
        assert_eq!(items.len(), 6);
        for (item, value) in [(1, 1), (2, 2), (3, 8), (4, 0)] {
            plugin.send(Message::Press {
                drawing: number,
                item,
                value,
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
        assert!(matches!(changed[1], Item::Checkbox { checked: true, .. }));
        assert!(matches!(changed[2], Item::Dropdown { selected: 2, .. }));
        assert!(matches!(changed[3], Item::Slider { value: 8, .. }));
        assert_eq!(
            changed[5],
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

    #[test]
    fn banked_experience_counts_what_the_bank_can_become() {
        let mut package = bundled("banked_experience");
        package.data = std::env::temp_dir().join("no-such-plugin-data");
        let stop = Arc::new(AtomicBool::new(false));
        let (sent, seen) = mpsc::channel();
        let output = Rc::new(Sent(sent));
        let limit = Duration::from_secs(60);
        Script::start(&package, None, stop.clone(), output.clone(), limit).unwrap();
        package.main = r#"
            local Calculator = require("./calculator")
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
            check("level", Calculator.level_at(13034431), 99)
            check("below", Calculator.level_at(13034430), 98)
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
            return { render = function() end }
        "#
        .into();
        Script::start(&package, None, stop, output, limit).unwrap();
        assert!(matches!(seen.recv(), Ok(Seen::Logged(line)) if line == "all good"));
    }

    #[test]
    fn long_reasons_are_cut_into_lines_that_fit() {
        let lines = wrapped(&format!("a few words then {}", "x".repeat(90)));
        assert!(
            lines.iter().all(|line| line.len() <= LINE_LETTERS),
            "{lines:?}"
        );
        assert_eq!(lines.concat().matches('x').count(), 90);
    }
}
