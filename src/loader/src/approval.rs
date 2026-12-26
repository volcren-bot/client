use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::{
    App, AppContext, ClickEvent, Context, Div, IntoElement, ParentElement, Render, Styled,
    TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    prelude::FluentBuilder, px, size,
};
use loader::backend;
use serde::{Deserialize, Serialize};

use crate::api::models::{balance_label, credits_label, fee_per_hour};
use crate::ui::{theme, widgets};

pub const COMMAND: &str = "approve";
const ANSWER_WITHIN: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(200);
const DONT_ASK: &str = "Don't ask me again, I understand agents will be able to spend my CREDIT with premium scripts and they may do it when I don't expect against my will";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub script: String,
    pub client: String,
    pub price: i64,
    pub fee: i64,
    pub minutes_per_month: i64,
    pub microcredits: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub run: bool,
    pub always: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Answered(Answer),
    Unanswered,
}

const DECLINED: Answer = Answer {
    run: false,
    always: false,
};

fn has_desktop() -> bool {
    !cfg!(target_os = "linux")
        || ["WAYLAND_DISPLAY", "DISPLAY"]
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

pub fn ask(ask: &Ask, closing: impl Fn() -> bool) -> Result<Reply, String> {
    if !has_desktop() {
        return Err("Couldn't open the approval window: the MCP server was started without WAYLAND_DISPLAY or DISPLAY, so it can't reach the desktop. Nothing was started. Ask the user to start the agent from a terminal on their desktop.".into());
    }
    let exe =
        std::env::current_exe().map_err(|e| format!("Can't find the loader's own path: {e}"))?;
    let mut command = Command::new(exe);
    command.arg(COMMAND);
    ask_with(command, ask, ANSWER_WITHIN, closing)
}

fn ask_with(
    mut command: Command,
    ask: &Ask,
    within: Duration,
    closing: impl Fn() -> bool,
) -> Result<Reply, String> {
    let failed = |e: String| format!("Couldn't open the approval window: {e}");
    let mut child = backend::no_window(&mut command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| failed(e.to_string()))?;
    let mut stdin = child.stdin.take().expect("piped");
    let stdout = child.stdout.take().expect("piped");
    let sent = writeln!(stdin, "{}", serde_json::json!(ask)).and_then(|()| stdin.flush());
    let (answered, answer) = channel();
    thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = answered.send(line);
    });
    let deadline = Instant::now() + within;
    let line = loop {
        match answer.recv_timeout(POLL) {
            Ok(line) => break Some(line),
            Err(RecvTimeoutError::Disconnected) => break Some(String::new()),
            Err(RecvTimeoutError::Timeout) if closing() || Instant::now() >= deadline => {
                break None;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    };
    drop(stdin);
    let Some(line) = line else {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(Reply::Unanswered);
    };
    if let Ok(answer) = serde_json::from_str(&line) {
        let _ = child.wait();
        return Ok(Reply::Answered(answer));
    }
    let status = child.wait().map_err(|e| failed(e.to_string()))?;
    sent.map_err(|e| failed(e.to_string()))?;
    if status.success() {
        Ok(Reply::Answered(DECLINED))
    } else {
        Err(failed(format!("it ended with {status}")))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Allowed {
    usernames: BTreeSet<String>,
}

fn allowed_path() -> Result<PathBuf, String> {
    crate::paths::project_dirs()
        .map(|dirs| dirs.data_dir().join("agent-credits.json"))
        .ok_or_else(|| "Can't find a data folder on this system.".into())
}

fn read_allowed(path: &Path) -> Allowed {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn always_allowed(username: &str) -> bool {
    allowed_path().is_ok_and(|path| read_allowed(&path).usernames.contains(username))
}

pub fn allow_always(username: &str, on: bool) -> Result<(), String> {
    set_allowed(&allowed_path()?, username, on)
}

fn set_allowed(path: &Path, username: &str, on: bool) -> Result<(), String> {
    let mut allowed = read_allowed(path);
    if on {
        allowed.usernames.insert(username.to_owned());
    } else {
        allowed.usernames.remove(username);
    }
    let bytes = serde_json::to_vec(&allowed).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(path, &bytes)
        .map_err(|e| format!("Couldn't write {}: {e}", path.display()))
}

struct Approval {
    ask: Ask,
    always: bool,
}

impl Approval {
    fn answer(&self, run: bool, cx: &mut App) {
        let answer = Answer {
            run,
            always: run && self.always,
        };
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{}", serde_json::json!(answer)).and_then(|()| out.flush());
        cx.quit();
    }

    fn costs(&self) -> Div {
        let ask = &self.ask;
        let fee = fee_per_hour(ask.fee, ask.minutes_per_month);
        let hourly = |amount: f64| widgets::credits(credits_label(amount), "/h", false);
        let mut rows = Vec::new();
        if ask.price > 0 {
            rows.push(("script price", hourly(ask.price as f64)));
        }
        if ask.fee > 0 {
            rows.push((
                "extra session fee",
                widgets::credits(credits_label(fee), "/h", false),
            ));
        }
        if ask.price > 0 && ask.fee > 0 {
            rows.push(("in total", hourly(ask.price as f64 + fee)));
        }
        rows.push((
            "your balance",
            widgets::credits(balance_label(ask.microcredits as f64), "", false),
        ));
        widgets::value_grid(rows)
    }
}

impl Render for Approval {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = |id: &'static str, label: &'static str, run: bool, cx: &mut Context<Self>| {
            widgets::button(
                id,
                label,
                true,
                cx.listener(move |view, _: &ClickEvent, _, cx| view.answer(run, cx)),
            )
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(theme::BG_FLOAT)
            .text_color(theme::FG)
            .text_size(theme::body())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(WIDTH))
                    .gap(px(10.0))
                    .p(px(16.0))
                    .child(widgets::heading("An agent wants to spend your CREDIT"))
                    .child(format!(
                        "It asks to run {} on {}. This is billed to your account for as long as the script runs.",
                        self.ask.script, self.ask.client
                    ))
                    .when(self.ask.price == 0, |this| {
                        this.child("The script is free, but another of your scripts is already running, so this one pays the extra session fee.")
                    })
                    .child(self.costs())
                    .child(
                        Checkbox::new("always")
                            .label(DONT_ASK)
                            .checked(self.always)
                            .on_click(cx.listener(|view, on: &bool, _, cx| {
                                view.always = *on;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(theme::ITEM_GAP)
                            .child(button("run", "Run and spend CREDIT", true, cx))
                            .child(button("decline", "Don't run", false, cx)),
                    ),
            )
    }
}

const WIDTH: f32 = 500.0;
const HEIGHT: f32 = 340.0;

fn window_options(cx: &mut App) -> WindowOptions {
    let bounds = size(px(WIDTH), px(HEIGHT));
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, bounds, cx)),
        window_min_size: Some(bounds),
        titlebar: Some(TitlebarOptions {
            title: Some("Volcren: agent approval".into()),
            ..Default::default()
        }),
        kind: WindowKind::Dialog,
        is_resizable: false,
        app_id: Some(crate::APP_ID.to_owned()),
        window_decorations: Some(WindowDecorations::Server),
        ..Default::default()
    }
}

pub fn serve() {
    let mut stdin = BufReader::new(std::io::stdin());
    let mut line = String::new();
    let ask: Ask = match stdin
        .read_line(&mut line)
        .map_err(|e| e.to_string())
        .and_then(|_| serde_json::from_str(&line).map_err(|e| e.to_string()))
    {
        Ok(ask) => ask,
        Err(error) => {
            eprintln!("Couldn't read what to ask: {error}");
            std::process::exit(2);
        }
    };
    let (gone, asker_gone) = async_channel::bounded::<()>(1);
    thread::spawn(move || {
        let _ = stdin.read_to_end(&mut Vec::new());
        drop(gone);
    });
    let ui_font = crate::storage::Storage::open()
        .get(crate::app::UI_FONT_KEY)
        .unwrap_or_default();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::install(cx, ui_font);
            let options = window_options(cx);
            let window = gpui_kit::open_window(options, cx, |_, cx| {
                cx.new(|_| Approval { ask, always: false })
            });
            cx.spawn(async move |_| {
                window.await.expect("the window opens");
            })
            .detach();
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            cx.activate(true);
            cx.spawn(async move |cx| {
                let _ = asker_gone.recv().await;
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Ask {
        Ask {
            script: "Tempoross".into(),
            client: "client 4120".into(),
            price: 180_000,
            fee: 3_000_000,
            minutes_per_month: 43_200,
            microcredits: 12_340_000,
        }
    }

    #[cfg(unix)]
    fn asked(script: &str, within: Duration, closing: bool) -> Result<Reply, String> {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        ask_with(command, &sample(), within, || closing)
    }

    #[cfg(unix)]
    #[test]
    fn only_an_explicit_yes_runs_the_script() {
        let long = Duration::from_secs(10);
        let yes = r#"read ask; echo '{"run":true,"always":true}'"#;
        assert_eq!(
            asked(yes, long, false),
            Ok(Reply::Answered(Answer {
                run: true,
                always: true
            }))
        );
        assert_eq!(
            asked("read ask", long, false),
            Ok(Reply::Answered(DECLINED))
        );
        assert!(asked("read ask; exit 101", long, false).is_err());
        assert_eq!(
            asked("exec sleep 30", Duration::ZERO, false),
            Ok(Reply::Unanswered)
        );
        assert_eq!(asked("exec sleep 30", long, true), Ok(Reply::Unanswered));
    }

    #[test]
    fn not_asking_again_is_kept_per_account_and_can_be_taken_back() {
        let dir = std::env::temp_dir().join(format!("volcren-approval-{}", std::process::id()));
        let path = dir.join("agent-credits.json");
        let has = |name: &str| read_allowed(&path).usernames.contains(name);
        assert!(!has("tester"));
        set_allowed(&path, "tester", true).unwrap();
        assert!(has("tester") && !has("someone"));
        set_allowed(&path, "tester", false).unwrap();
        assert!(!has("tester"));
        std::fs::write(&path, "broken").unwrap();
        assert!(!has("tester"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore = "writes a PNG of the approval window to SNAPSHOT_DIR"]
    fn snapshot() {
        use gpui_kit::{Bounds, HeadlessAppContext, test::TestWindowExt};
        let dir = PathBuf::from(std::env::var_os("SNAPSHOT_DIR").expect("SNAPSHOT_DIR"));
        let mut cx = HeadlessAppContext::with_platform(
            gpui_kit::platform::current_platform(true).text_system(),
            std::sync::Arc::new(gpui_kit::assets::Assets),
            gpui_kit::platform::current_headless_renderer,
        );
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::install(cx, theme::UiFont::default());
        });
        let free = Ask {
            price: 0,
            ..sample()
        };
        for (name, ask) in [("approval", sample()), ("approval-fee-only", free)] {
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(WIDTH), px(HEIGHT)),
                })),
                focus: false,
                show: false,
                ..Default::default()
            };
            let window = cx.update(|cx| {
                gpui_kit::open_window(options, cx, |_, cx| {
                    cx.new(|_| Approval { ask, always: true })
                })
            });
            let (handle, _) = cx.foreground_executor().block_test(window).unwrap();
            for _ in 0..3 {
                cx.run_until_parked();
                cx.update_window(handle, |_, window, cx| window.render_frame(cx))
                    .unwrap();
            }
            cx.capture_screenshot(handle)
                .unwrap()
                .save(dir.join(format!("{name}.png")))
                .unwrap();
        }
    }
}
