use injector::plugins::{Plugin, State};

use super::*;
use crate::ui::{theme, widgets};

const COLUMN_GAP: Pixels = px(16.0);
const FOLDER_HINT: &str =
    "Put a plugin's folder in here, then press Reload plugins in the VOLCREN panel in the game.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Action {
    Read,
    Install(Vec<String>),
    Uninstall(Vec<String>),
}

pub(super) struct Plugins {
    pid: u32,
    waiting: bool,
    list: Result<Vec<Plugin>, String>,
}

impl LoaderApp {
    pub(super) fn read_plugins(&mut self) {
        let Page::Client(pid) = self.page else {
            self.plugins = None;
            return;
        };
        if self
            .plugins
            .as_ref()
            .is_none_or(|plugins| plugins.pid != pid)
            && self.target_of(pid).is_some()
        {
            self.plugins = Some(Plugins {
                pid,
                waiting: false,
                list: Ok(Vec::new()),
            });
            self.change_plugins(pid, Action::Read);
        }
    }

    fn change_plugins(&mut self, pid: u32, action: Action) {
        let Some(target) = self.target_of(pid).cloned() else {
            return;
        };
        let Some(plugins) = self.plugins.as_mut().filter(|plugins| !plugins.waiting) else {
            return;
        };
        plugins.waiting = true;
        self.background(move |settings| {
            let result = match &action {
                Action::Read => backend::plugins(&target, &settings),
                Action::Install(ids) => backend::install_plugins(&target, &settings, ids),
                Action::Uninstall(ids) => backend::uninstall_plugins(&target, &settings, ids),
            };
            Event::Plugins {
                pid,
                action,
                result,
            }
        });
    }

    pub(super) fn plugins_answered(
        &mut self,
        pid: u32,
        action: Action,
        result: Result<Vec<Plugin>, String>,
    ) {
        match (&action, &result) {
            (Action::Install(ids), Ok(_)) => {
                self.info(format!("Installed plugins: {}.", ids.join(", ")))
            }
            (Action::Uninstall(ids), Ok(_)) => {
                self.info(format!("Uninstalled plugins: {}.", ids.join(", ")))
            }
            (Action::Install(_) | Action::Uninstall(_), Err(error)) => self.error(error.clone()),
            (Action::Read, _) => {}
        }
        let Some(plugins) = self.plugins.as_mut().filter(|plugins| plugins.pid == pid) else {
            return;
        };
        plugins.waiting = false;
        if action == Action::Read || result.is_ok() {
            plugins.list = result;
        } else {
            self.change_plugins(pid, Action::Read);
        }
    }

    fn open_plugins_folder(&mut self, pid: u32, cx: &mut Context<Self>) {
        let Some(target) = self.target_of(pid).cloned() else {
            return;
        };
        let settings = self.settings.clone();
        let folder = cx
            .background_executor()
            .spawn(async move { backend::plugins_folder(&target, &settings) });
        cx.spawn(async move |app, cx| {
            let folder = folder.await;
            app.update(cx, |app, cx| {
                match folder {
                    Ok(folder) => cx.open_with_system(&folder),
                    Err(error) => app.error(format!("Cannot open the plugins folder: {error}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn render_plugin(
        &self,
        pid: u32,
        index: usize,
        plugin: &Plugin,
        widths: (Pixels, Pixels),
        idle: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let (name_width, button_width) = widths;
        let button = |key: &'static str, icon, label: &'static str, action: Action| {
            widgets::icon_button(
                (key, index),
                icon,
                label,
                button_width,
                idle,
                cx.listener(move |app, _: &ClickEvent, _, cx| {
                    app.change_plugins(pid, action.clone());
                    cx.notify();
                }),
            )
        };
        let install = |label| {
            button(
                "install-plugin",
                if label == "Install" {
                    ICON_LOAD
                } else {
                    ICON_UPDATE
                },
                label,
                Action::Install(vec![plugin.id.clone()]),
            )
        };
        let uninstall = || {
            button(
                "uninstall-plugin",
                ICON_CLEAR,
                "Uninstall",
                Action::Uninstall(vec![plugin.id.clone()]),
            )
            .tooltip(widgets::tooltip("Its settings and saved data are kept."))
        };
        let buttons = widgets::button_group(false);
        let buttons = match plugin.state {
            State::Missing => buttons.child(install("Install")),
            State::Current => buttons.child(uninstall()),
            State::Outdated => buttons.child(install("Update")).child(uninstall()),
        };
        div()
            .flex()
            .items_center()
            .gap(COLUMN_GAP)
            .child(div().flex_none().w(name_width).child(plugin.name.clone()))
            .child(widgets::weak(plugin.version.clone()))
            .child(buttons)
    }

    fn render_all_plugins(
        &self,
        pid: u32,
        list: &[Plugin],
        window: &Window,
        idle: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ids = |wanted: fn(State) -> bool| -> Vec<String> {
            list.iter()
                .filter(|plugin| wanted(plugin.state))
                .map(|plugin| plugin.id.clone())
                .collect()
        };
        let install = (ICON_LOAD, "Install plugins");
        let uninstall = (ICON_CLEAR, "Uninstall plugins");
        let width = widgets::icon_button_width(window, &[install, uninstall]);
        let button = |key: &'static str,
                      (icon, label): (&'static str, &'static str),
                      ids: Vec<String>,
                      action: fn(Vec<String>) -> Action| {
            let enabled = idle && !ids.is_empty();
            widgets::icon_button(
                key,
                icon,
                label,
                width,
                enabled,
                cx.listener(move |app, _: &ClickEvent, _, cx| {
                    app.change_plugins(pid, action(ids.clone()));
                    cx.notify();
                }),
            )
        };
        div().flex().child(
            widgets::button_group(false)
                .child(
                    button(
                        "install-plugins",
                        install,
                        ids(|state| state != State::Current),
                        Action::Install,
                    )
                    .tooltip(widgets::tooltip(
                        "Installs every plugin below and updates the outdated ones.",
                    )),
                )
                .child(
                    button(
                        "uninstall-plugins",
                        uninstall,
                        ids(|state| state != State::Missing),
                        Action::Uninstall,
                    )
                    .tooltip(widgets::tooltip(
                        "Uninstalls every plugin below. Settings, saved data and plugins you added yourself are kept.",
                    )),
                ),
        )
    }

    pub(super) fn render_plugins(&self, pid: u32, window: &Window, cx: &mut Context<Self>) -> Div {
        let section = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .mt(px(20.0))
            .child(widgets::strong("Plugins"))
            .child(widgets::weak(
                "Panels in the game's own sidebar. All your clients share them.",
            ));
        let plugins = self.plugins.as_ref().filter(|plugins| plugins.pid == pid);
        let idle = plugins.is_some_and(|plugins| !plugins.waiting);
        let section = match plugins.map(|plugins| &plugins.list) {
            Some(Ok(list)) => {
                let names: Vec<&str> = list.iter().map(|plugin| plugin.name.as_str()).collect();
                let widths = (
                    widgets::widest(window, &names, theme::body()).ceil(),
                    widgets::icon_button_width(
                        window,
                        &[
                            (ICON_LOAD, "Install"),
                            (ICON_UPDATE, "Update"),
                            (ICON_CLEAR, "Uninstall"),
                        ],
                    ),
                );
                section
                    .child(self.render_all_plugins(pid, list, window, idle, cx))
                    .children(list.iter().enumerate().map(|(index, plugin)| {
                        self.render_plugin(pid, index, plugin, widths, idle, cx)
                    }))
            }
            Some(Err(error)) => section.child(widgets::error(error.clone())),
            None => section,
        };
        section.child(
            div().flex().child(
                widgets::button(
                    "plugins-folder",
                    "Open plugins folder",
                    true,
                    cx.listener(move |app, _: &ClickEvent, _, cx| {
                        app.open_plugins_folder(pid, cx);
                    }),
                )
                .tooltip(widgets::tooltip(FOLDER_HINT)),
            ),
        )
    }
}

#[cfg(test)]
pub(super) fn populated(pid: u32) -> Plugins {
    let plugin = |name: &str, state| Plugin {
        id: name.to_lowercase().replace(' ', "_"),
        name: name.into(),
        version: "1.0.0".into(),
        state,
    };
    Plugins {
        pid,
        waiting: false,
        list: Ok(vec![
            plugin("Banked Experience", State::Current),
            plugin("Another", State::Missing),
            plugin("Older", State::Outdated),
        ]),
    }
}
