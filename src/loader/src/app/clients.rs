use gpui_kit::component::scroll::ScrollableElement;

use super::*;
use crate::ui::{theme, widgets};

const COLUMN_GAP: Pixels = px(16.0);

fn status_of(client: &injector::Client, agent_version: Option<&str>) -> (String, Rgba, String) {
    if client.foreign_bot.is_some() {
        return (
            "Unsupported".to_owned(),
            theme::RED,
            "Being used by another platform".to_owned(),
        );
    }
    if let Some(module) = &client.loaded {
        let version = client.version.as_deref().unwrap_or("unknown version");
        let (text, color) = if agent_version.is_some_and(|v| v != version) {
            (format!("Loaded {version}, outdated"), theme::YELLOW)
        } else {
            (format!("Loaded {version}"), theme::GREEN)
        };
        let tip = format!("{text}\n{module}");
        return (text, color, tip);
    }
    let (text, color) = if client.is_64bit {
        ("Not loaded", theme::COMMENT)
    } else {
        ("32-bit, unsupported", theme::RED)
    };
    (text.to_owned(), color, text.to_owned())
}

impl LoaderApp {
    fn client_action(&mut self, pid: u32, action: ClientAction) {
        let Some(target) = self.target_of(pid).cloned() else {
            return;
        };
        match action {
            ClientAction::Load => self.load(target),
            ClientAction::Unload => self.unload(target),
        }
    }

    fn render_client_buttons(&self, pid: u32, window: &Window, cx: &mut Context<Self>) -> Div {
        let client = self.target_of(pid).map(|t| &t.client);
        let idle = !self.busy;
        let loaded = client.is_some_and(|c| c.loaded.is_some());
        let can_load = idle
            && self.agent_version.is_some()
            && client.is_some_and(|c| {
                c.is_64bit && (c.loaded.is_none() || c.version != self.agent_version)
            });
        let can_unload = idle && loaded;
        let (load_icon, load_label) = if loaded {
            (ICON_UPDATE, "Reload")
        } else {
            (ICON_LOAD, "Load")
        };
        let width = widgets::icon_button_width(
            window,
            &[
                (ICON_LOAD, "Load"),
                (ICON_UPDATE, "Reload"),
                (ICON_UNLOAD, "Unload"),
            ],
        );
        let button = |id: &'static str,
                      icon: &'static str,
                      label: &'static str,
                      enabled: bool,
                      action: ClientAction,
                      cx: &mut Context<Self>| {
            widgets::icon_button(
                id,
                icon,
                label,
                width,
                enabled,
                cx.listener(move |app, _: &ClickEvent, _, cx| {
                    app.client_action(pid, action);
                    cx.notify();
                }),
            )
        };
        widgets::button_group(false)
            .child(
                button(
                    "load",
                    load_icon,
                    load_label,
                    can_load,
                    ClientAction::Load,
                    cx,
                )
                .tooltip(widgets::tooltip(
                    "Loads the DLL from the settings, unloading another build first.",
                )),
            )
            .child(button(
                "unload",
                ICON_UNLOAD,
                "Unload",
                can_unload,
                ClientAction::Unload,
                cx,
            ))
    }

    fn render_client_proxy(&self, pid: u32, cx: &mut Context<Self>) -> Div {
        let app = cx.entity().downgrade();
        let current = self.assigned_proxies.name(pid).map(str::to_owned);
        let names = std::iter::once(None).chain(
            self.proxies
                .saved()
                .iter()
                .map(|saved| Some(saved.name.clone())),
        );
        let choices = names
            .map(|name| {
                let app = app.clone();
                let label = name.clone().unwrap_or_else(|| "None".into());
                widgets::Choice::new(label, name == current, move |_, cx| {
                    app.update(cx, |app, cx| {
                        if app.assigned_proxies.name(pid) != name.as_deref() {
                            app.set_client_proxy(pid, name.clone());
                            cx.notify();
                        }
                    })
                    .ok();
                })
            })
            .collect();
        let loaded = self
            .target_of(pid)
            .is_some_and(|t| t.client.loaded.is_some());
        let status = match self.assigned_proxies.shown(pid, loaded) {
            crate::proxies::Shown::Off => widgets::weak(if self.proxies.saved().is_empty() {
                "Add proxies in settings/network/."
            } else {
                "Connections go out directly."
            }),
            crate::proxies::Shown::Waiting => widgets::weak("Applying…"),
            crate::proxies::Shown::NoAgent => {
                widgets::weak("Applies when the agent is loaded. Load it before you log in.")
            }
            crate::proxies::Shown::On(status) => {
                let mut text = format!(
                    "On: {} connections through it, {} shut down to reconnect.",
                    status.proxied, status.dropped
                );
                if let Some(error) = status.last_error() {
                    text.push_str(&format!(" {} failed, last because {error}.", status.failed));
                }
                widgets::weak(text)
            }
            crate::proxies::Shown::Problem(why) => widgets::error(why),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme::ITEM_GAP)
            .child(
                div()
                    .id("client-proxy")
                    .child(widgets::combo(
                        "client-proxy-choice",
                        current.clone().unwrap_or_else(|| "None".into()),
                        choices,
                    ))
                    .tooltip(widgets::tooltip(crate::proxies::HINT)),
            )
            .child(status)
    }

    fn render_client_run(&self, pid: u32, cx: &mut Context<Self>) -> Option<Div> {
        let run = self.live_run_on(pid)?;
        let id = run.id;
        Some(div().flex().mt(px(20.0)).child(widgets::button(
            "client-run",
            run.title.clone(),
            true,
            cx.listener(move |app, _: &ClickEvent, _, cx| {
                app.go(Page::Run(RunPage::Overview), Some(id));
                cx.notify();
            }),
        )))
    }

    fn render_client_facts(&self, pid: u32) -> Div {
        let show_prefix = !cfg!(windows);
        let fact = |label: &'static str, value: Stateful<Div>| {
            div()
                .flex()
                .items_center()
                .gap(COLUMN_GAP)
                .child(
                    div()
                        .flex_none()
                        .w(px(70.0))
                        .text_color(theme::COMMENT)
                        .child(label),
                )
                .child(value.min_w_0())
        };
        let Some(target) = self.detected(pid) else {
            return div().child(widgets::weak(
                "This client has closed. Its runs stay here until you close them.",
            ));
        };
        let client = &target.client;
        let (status, color, tip) = status_of(client, self.agent_version.as_deref());
        let prefix = target.location.label().unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .child(fact(
                "Title",
                div()
                    .id("client-title")
                    .truncate()
                    .child(client.title.clone())
                    .tooltip(widgets::tooltip(client.exe.clone())),
            ))
            .when(show_prefix, |this| {
                this.child(fact(
                    "Prefix",
                    div()
                        .id("client-prefix")
                        .truncate()
                        .child(prefix.clone())
                        .tooltip(widgets::tooltip(prefix)),
                ))
            })
            .child(fact(
                "Agent",
                div()
                    .id("client-status")
                    .text_color(color)
                    .child(status)
                    .tooltip(widgets::tooltip(tip)),
            ))
    }

    pub(super) fn render_client(
        &mut self,
        pid: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let usable = self.target_of(pid).is_some_and(|t| t.client.is_64bit);
        let page = div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .pr(px(12.0))
            .child(widgets::heading(format!("Client {pid}")))
            .child(self.render_client_facts(pid));
        let page = if usable {
            page.child(
                div()
                    .flex()
                    .mt(theme::ITEM_GAP)
                    .child(self.render_client_buttons(pid, window, cx)),
            )
            .child(
                div()
                    .mt(px(6.0))
                    .flex()
                    .items_center()
                    .gap(COLUMN_GAP)
                    .child("Proxy")
                    .child(self.render_client_proxy(pid, cx)),
            )
            .child(self.render_plugins(pid, window, cx))
        } else {
            page
        };
        let page = page.children(self.render_client_run(pid, cx));
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(crate::logo::background())
            .child(
                div()
                    .id("client-page")
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(page),
            )
            .into_any_element()
    }

    pub(super) fn render_no_client(&self) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .child(crate::logo::background())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::LINE_GAP)
                    .child(widgets::heading("No client"))
                    .child("No game client is open.")
                    .child(widgets::weak(
                        "Only the game's native C++ client is supported. Once it's open it shows up here within a few seconds.",
                    )),
            )
            .into_any_element()
    }
}

#[cfg(test)]
pub(super) fn target(pid: u32, title: &str, loaded: Option<&str>, foreign: bool) -> Target {
    let location = if cfg!(windows) {
        serde_json::Value::Null
    } else {
        serde_json::json!({
            "prefix": "/home/tester/.local/share/launcher/game_wine_prefix",
            "wine": "/usr/bin/wine",
            "env": [],
        })
    };
    serde_json::from_value(serde_json::json!({
        "client": {
            "pid": pid,
            "exe": format!("C:\\Program Files\\Game\\{title}.exe"),
            "title": title,
            "is_64bit": true,
            "loaded": loaded.map(|_| "Z:\\home\\tester\\agent.dll"),
            "version": loaded,
            "foreign_bot": foreign.then_some("other"),
        },
        "location": location,
    }))
    .expect("a fake target")
}

#[cfg(test)]
pub(super) fn populated(app: &mut LoaderApp) {
    app.agent_version = Some("2026.11.20-abc1234".into());
    app.targets = vec![
        target(4120, "Game client", Some("2026.11.20-abc1234"), false),
        target(5388, "Game client - second account", None, false),
        target(6012, "Game client", Some("2026.10.02-0f0e0d0"), false),
        target(7301, "Game client", None, true),
    ];
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![
        ("client-loaded", |app| {
            populated(app);
            app.page = Page::Client(4120);
            app.plugins = Some(super::plugins::populated(4120));
        }),
        ("client-proxy", |app| {
            populated(app);
            app.page = Page::Client(4120);
            app.proxies = crate::proxies::Proxies::with(super::settings_page::snapshot_proxies());
            app.assigned_proxies
                .assign(4120, Some("Residential US".into()));
            app.assigned_proxies.answered(
                4120,
                Ok(injector::ProxyStatus {
                    written: 2,
                    adopted: 2,
                    state: injector::proxy_state::ON,
                    proxied: 5,
                    dropped: 2,
                    ..injector::ProxyStatus::default()
                }),
            );
        }),
        ("client-unloaded", |app| {
            populated(app);
            app.page = Page::Client(5388);
        }),
        ("client-running", |app| {
            super::sessions::populated(app);
            app.page = Page::Client(4120);
        }),
        ("client-none", |app| {
            app.page = Page::NoClient;
        }),
        ("client-busy", |app| {
            populated(app);
            app.page = Page::Client(4120);
            app.busy = true;
        }),
    ]
}
