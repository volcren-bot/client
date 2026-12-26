use super::*;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState, NumberInput};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::{Entity, Focusable};

use crate::ui::{theme, widgets};

const FIELD_MIN: Pixels = px(120.0);
const FIELD_MAX: Pixels = px(760.0);
const LOG_LINES_WIDTH: Pixels = px(120.0);
const LOG_LINES_STEP: f64 = 50.0;

#[derive(Clone, Copy)]
enum PathField {
    SdkDir,
    Helper,
}

impl PathField {
    fn label(self) -> &'static str {
        match self {
            Self::SdkDir => "SDK folder:",
            Self::Helper => "injector.exe:",
        }
    }

    fn tooltip(self) -> Option<&'static str> {
        match self {
            Self::SdkDir => Some(
                "Optional. Scripts you run from a file read require(\"@volcren/...\") from this folder's modules, e.g. your client checkout's sdk/luau, without rebuilding injector.exe. Store scripts always use the SDK built into their injector.",
            ),
            Self::Helper => None,
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Self::SdkDir => "empty: the SDK built into injector.exe",
            Self::Helper => "",
        }
    }

    fn of(self, settings: &mut Settings) -> &mut String {
        match self {
            Self::SdkDir => &mut settings.sdk_dir,
            Self::Helper => &mut settings.helper,
        }
    }

    fn browse(self, cx: &mut Context<LoaderApp>) {
        prompt_open(
            matches!(self, Self::SdkDir),
            move |app, path| *self.of(&mut app.settings) = path.display().to_string(),
            cx,
        );
    }

    fn shown() -> Vec<Self> {
        if cfg!(windows) {
            vec![Self::SdkDir]
        } else {
            vec![Self::SdkDir, Self::Helper]
        }
    }
}

const MIN_LEVEL_WIDTH: Pixels = px(90.0);
const KIND_URL_INDENT: Pixels = px(28.0);
const MIN_VALUE_WIDTH: Pixels = px(150.0);
const MIN_VALUE_STEP: f64 = 10_000.0;
const MIN_VALUE_MAX: f64 = 2_147_483_647.0;
const LABEL_TOOLTIP: &str = "What identifies the account in each message. The account's real name is never sent: a saved account shows the name you gave it under accounts/, and any other account the start of its hash.";

const LOG_LINES_TOOLTIP: &str = "How many lines each output tab keeps. A tab lays out all of its lines again whenever one is added, so more lines cost more CPU and memory.";
const AGENT_CREDITS_TOOLTIP: &str = "Agents can run store scripts through the MCP server. Unless this is on, a window asks you each time one would cost CREDIT. With it on, agents may start premium scripts when you don't expect it.";
const UI_FONT_TOOLTIP: &str = "The font of the pages, buttons and labels. The output, the editor, the terminal and the inspectors stay monospace.";

#[derive(Clone)]
struct Inputs {
    sdk_dir: Entity<InputState>,
    helper: Entity<InputState>,
    log_lines: Entity<InputState>,
    whitelist: Entity<InputState>,
    proxy: [Entity<InputState>; 5],
    webhook: Entity<InputState>,
    kind_webhooks: [Entity<InputState>; 4],
    min_level: Entity<InputState>,
    min_value: Entity<InputState>,
    impersonate: Entity<InputState>,
}

impl Inputs {
    fn path(&self, field: PathField) -> &Entity<InputState> {
        match field {
            PathField::SdkDir => &self.sdk_dir,
            PathField::Helper => &self.helper,
        }
    }

    fn webhook(&self, kind: Option<crate::notifications::Kind>) -> &Entity<InputState> {
        match kind {
            None => &self.webhook,
            Some(kind) => &self.kind_webhooks[kind as usize],
        }
    }
}

#[derive(Default)]
pub(super) struct Ui {
    inputs: Option<Inputs>,
    admin: Admin,
}

#[derive(Default)]
struct Admin {
    user: String,
    busy: bool,
    error: Option<String>,
}

fn sync_input(input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    if input.read(cx).value().as_ref() != value {
        let value = value.to_owned();
        input.update(cx, |state, cx| state.set_value(value, window, cx));
    }
}

impl LoaderApp {
    fn settings_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Inputs {
        if let Some(inputs) = &self.settings_page.inputs {
            return inputs.clone();
        }
        let path = |field: PathField, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(field.placeholder()));
            cx.subscribe_in(
                &input,
                window,
                move |app, input, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        *field.of(&mut app.settings) = input.read(cx).value().to_string();
                        cx.notify();
                    }
                },
            )
            .detach();
            input
        };
        let sdk_dir = path(PathField::SdkDir, window, cx);
        let helper = path(PathField::Helper, window, cx);
        let log_lines = cx.new(|cx| {
            InputState::new(window, cx)
                .step(LOG_LINES_STEP)
                .min(*backend::LOG_LINES.start() as f64)
                .max(*backend::LOG_LINES.end() as f64)
        });
        cx.subscribe_in(
            &log_lines,
            window,
            |app, input, event: &InputEvent, _, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let Ok(keep) = input.read(cx).value().trim().parse::<usize>() else {
                    return;
                };
                if backend::LOG_LINES.contains(&keep) && keep != app.settings.log_lines {
                    app.set_log_lines(keep);
                    cx.notify();
                }
            },
        )
        .detach();
        let whitelist =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g. api.example.com"));
        cx.subscribe_in(
            &whitelist,
            window,
            |app, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    app.whitelist_page
                        .set_draft_input(input.read(cx).value().to_string());
                }
                InputEvent::PressEnter { .. } => {
                    app.whitelist_click(crate::whitelist::Click::Save, window, cx);
                }
                InputEvent::Focus | InputEvent::Blur => {}
            },
        )
        .detach();
        let proxy = crate::proxies::Field::ALL.map(|field| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(field.placeholder()));
            if field == crate::proxies::Field::Password {
                input.update(cx, |state, cx| state.set_masked(true, window, cx));
            }
            cx.subscribe_in(
                &input,
                window,
                move |app, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        let value = input.read(cx).value().to_string();
                        app.proxies.set_draft_value(field, value);
                    }
                    InputEvent::PressEnter { .. } => {
                        app.proxies_click(crate::proxies::Click::Save, window, cx);
                    }
                    InputEvent::Focus | InputEvent::Blur => {}
                },
            )
            .detach();
            input
        });
        let webhook = |kind: Option<crate::notifications::Kind>,
                       window: &mut Window,
                       cx: &mut Context<Self>| {
            let placeholder = match kind {
                None => "https://discord.com/api/webhooks/…",
                Some(_) => "empty: the webhook URL above",
            };
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            input.update(cx, |state, cx| state.set_masked(true, window, cx));
            cx.subscribe_in(
                &input,
                window,
                move |app, input, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        *app.notifier.settings.url_mut(kind) =
                            input.read(cx).value().trim().to_owned();
                        cx.notify();
                    }
                },
            )
            .detach();
            input
        };
        let kind_webhooks =
            crate::notifications::Kind::ALL.map(|kind| webhook(Some(kind), window, cx));
        let webhook = webhook(None, window, cx);
        let number = |step: f64,
                      range: std::ops::RangeInclusive<f64>,
                      set: fn(&mut crate::notifications::Settings, f64),
                      window: &mut Window,
                      cx: &mut Context<Self>| {
            let (min, max) = (*range.start(), *range.end());
            let input = cx.new(|cx| InputState::new(window, cx).step(step).min(min).max(max));
            cx.subscribe_in(
                &input,
                window,
                move |app, input, event: &InputEvent, _, cx| {
                    if !matches!(event, InputEvent::Change) {
                        return;
                    }
                    if let Ok(value) = input.read(cx).value().trim().parse::<f64>()
                        && (min..=max).contains(&value)
                    {
                        set(&mut app.notifier.settings, value);
                        cx.notify();
                    }
                },
            )
            .detach();
            input
        };
        let min_level = number(
            1.0,
            1.0..=99.0,
            |settings, value| settings.min_level = value as i64,
            window,
            cx,
        );
        let min_value = number(
            MIN_VALUE_STEP,
            0.0..=MIN_VALUE_MAX,
            |settings, value| settings.min_value = value as u64,
            window,
            cx,
        );
        let impersonate =
            cx.new(|cx| InputState::new(window, cx).placeholder("UUID or exact username"));
        cx.subscribe_in(
            &impersonate,
            window,
            |app, input, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    app.settings_page.admin.user = input.read(cx).value().to_string();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    app.impersonate();
                    cx.notify();
                }
                InputEvent::Focus | InputEvent::Blur => {}
            },
        )
        .detach();
        let inputs = Inputs {
            sdk_dir,
            helper,
            log_lines,
            whitelist,
            proxy,
            webhook,
            kind_webhooks,
            min_level,
            min_value,
            impersonate,
        };
        self.settings_page.inputs = Some(inputs.clone());
        inputs
    }

    fn set_log_lines(&mut self, keep: usize) {
        self.settings.log_lines = keep;
        self.loader_log.set_keep(keep);
        for run in &mut self.runs {
            run.log.set_keep(keep);
        }
        for log in self.agent_logs_mut() {
            log.set_keep(keep);
        }
    }

    fn whitelist_click(
        &mut self,
        click: crate::whitelist::Click,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let adding = matches!(click, crate::whitelist::Click::Add);
        self.whitelist_page
            .click(click, &mut crate::script::write(&self.http_whitelist));
        if adding && let Some(inputs) = &self.settings_page.inputs {
            inputs.whitelist.update(cx, |state, cx| {
                state.set_value("", window, cx);
                state.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn proxies_click(
        &mut self,
        click: crate::proxies::Click,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opening = matches!(
            click,
            crate::proxies::Click::Add | crate::proxies::Click::Edit(_)
        );
        let assigned = &self.assigned_proxies;
        let change = self
            .proxies
            .click(click, &|name: &str| assigned.user_of(name));
        if let Some(change) = change {
            self.proxies_changed(change);
        }
        if opening && let Some(inputs) = &self.settings_page.inputs {
            for (field, input) in crate::proxies::Field::ALL.iter().zip(&inputs.proxy) {
                let value = self.proxies.draft_value(*field).unwrap_or_default();
                sync_input(input, value, window, cx);
            }
            inputs.proxy[0].update(cx, |state, cx| state.focus(window, cx));
        }
        cx.notify();
    }

    pub(super) fn settings_tabs(
        &self,
    ) -> impl Iterator<Item = &'static (SettingsTab, &'static str, &'static str)> + use<> {
        let admin = self.auth.me().is_some_and(Me::is_admin);
        SETTINGS_TABS
            .iter()
            .filter(move |(tab, _, _)| admin || *tab != SettingsTab::Admin)
    }

    fn can_impersonate(&self) -> bool {
        let admin = &self.settings_page.admin;
        !admin.busy && !admin.user.trim().is_empty() && !self.start_pending()
    }

    fn impersonate(&mut self) {
        if !self.can_impersonate() {
            return;
        }
        let user = self.settings_page.admin.user.trim().to_owned();
        self.settings_page.admin.busy = true;
        self.settings_page.admin.error = None;
        self.api_job(move |api| Event::Impersonated(api.impersonate(&user)));
    }

    pub(super) fn impersonated(&mut self, result: Result<crate::api::Impersonation, ApiError>) {
        self.settings_page.admin.busy = false;
        match result {
            Ok(login) => {
                self.leave_account();
                self.settings_page.admin.user.clear();
                self.auth = Auth::Restoring;
                self.info(format!("Logging in as {}…", login.username));
                self.api_job(move |api| {
                    api.set_tokens(login.tokens);
                    Event::SignedIn(api.me().map_err(|e| e.to_string()))
                });
            }
            Err(ApiError::SignedOut(why)) => self.sign_out(Some(why)),
            Err(error) => self.settings_page.admin.error = Some(error.to_string()),
        }
    }

    pub(super) fn render_settings(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inputs = self.settings_inputs(window, cx);
        let tabs = development::page_tabs(
            "settings-tab",
            self.settings_tabs().map(|&(shown, icon, name)| {
                let selected = std::mem::discriminant(&shown) == std::mem::discriminant(&tab);
                (icon, name, Some((Page::Settings(shown), None)), selected)
            }),
            cx,
        );
        let (body, dialog) = match tab {
            SettingsTab::System => (self.render_system_settings(&inputs, window, cx), None),
            SettingsTab::Interface => (self.render_interface_settings(&inputs, window, cx), None),
            SettingsTab::Transportation => (self.render_transport_settings(), None),
            SettingsTab::Admin => (self.render_admin_settings(&inputs, window, cx), None),
            SettingsTab::Network(sub) => {
                let (body, dialog) = self.render_network(sub, &inputs, window, cx);
                let tabs = development::page_tabs(
                    "network-tab",
                    NETWORK_TABS.iter().map(|&(shown, icon, name)| {
                        (
                            icon,
                            name,
                            Some((Page::Settings(SettingsTab::Network(shown)), None)),
                            shown == sub,
                        )
                    }),
                    cx,
                );
                let body = div()
                    .flex()
                    .flex_col()
                    .child(tabs)
                    .child(widgets::separator())
                    .child(widgets::tab_content().child(body));
                (body, dialog)
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(tabs.flex_none())
            .child(widgets::separator().flex_none())
            .child(
                div()
                    .id("settings-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(widgets::tab_content().pr(px(12.0)).child(body)),
            )
            .children(dialog)
            .into_any_element()
    }

    fn render_interface_settings(
        &mut self,
        inputs: &Inputs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !inputs
            .log_lines
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
        {
            sync_input(
                &inputs.log_lines,
                &self.settings.log_lines.to_string(),
                window,
                cx,
            );
        }
        let app = cx.entity().downgrade();
        let fonts = crate::ui::theme::UiFont::ALL
            .into_iter()
            .map(|font| {
                let app = app.clone();
                widgets::Choice::new(font.label(), font == self.ui_font, move |_, cx| {
                    app.update(cx, |app, cx| {
                        if app.ui_font != font {
                            app.ui_font = font;
                            crate::ui::theme::set_ui_font(cx, font);
                        }
                        cx.notify();
                    })
                    .ok();
                })
            })
            .collect();
        settings_form(vec![
            (
                label("Output lines:", Some(LOG_LINES_TOOLTIP)),
                grid_cell().child(
                    div()
                        .w(LOG_LINES_WIDTH)
                        .child(NumberInput::new(&inputs.log_lines).small()),
                ),
            ),
            (
                label("Interface font:", Some(UI_FONT_TOOLTIP)),
                grid_cell().child(widgets::combo("ui-font", self.ui_font.label(), fonts)),
            ),
        ])
    }

    fn render_system_settings(
        &mut self,
        inputs: &Inputs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut rows: Vec<(Div, Div)> = PathField::shown()
            .into_iter()
            .map(|field| {
                let value = field.of(&mut self.settings).clone();
                sync_input(inputs.path(field), &value, window, cx);
                let control = grid_cell()
                    .gap(theme::ITEM_GAP)
                    .child(
                        div()
                            .flex_1()
                            .min_w(FIELD_MIN)
                            .max_w(FIELD_MAX)
                            .child(Input::new(inputs.path(field)).small()),
                    )
                    .child(widgets::button(
                        (field.label(), 1usize),
                        "Browse…",
                        true,
                        cx.listener(move |_, _: &ClickEvent, _, cx| {
                            field.browse(cx);
                        }),
                    ));
                (label(field.label(), field.tooltip()), control)
            })
            .collect();
        if let Some(username) = self.auth.me().map(|me| me.username.clone()) {
            let allowed = Checkbox::new("agent-credits")
                .label("Let agents spend my CREDIT without asking")
                .small()
                .checked(crate::approval::always_allowed(&username))
                .on_click(cx.listener(move |app, on: &bool, _, cx| {
                    if let Err(error) = crate::approval::allow_always(&username, *on) {
                        app.error(error);
                    }
                    cx.notify();
                }));
            rows.push((
                label("Agents:", Some(AGENT_CREDITS_TOOLTIP)),
                grid_cell().child(allowed),
            ));
        }
        settings_form(rows)
    }

    fn render_network(
        &mut self,
        tab: NetworkTab,
        inputs: &Inputs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Div, Option<AnyElement>) {
        match tab {
            NetworkTab::Http => {
                if let Some(text) = self.whitelist_page.draft_input().map(str::to_owned) {
                    sync_input(&inputs.whitelist, &text, window, cx);
                }
                let on_click = cx.entity().downgrade();
                self.whitelist_page.render(
                    &crate::script::read(&self.http_whitelist),
                    &inputs.whitelist,
                    window,
                    std::rc::Rc::new(move |click, window, cx| {
                        on_click
                            .update(cx, |app, cx| app.whitelist_click(click, window, cx))
                            .ok();
                    }),
                )
            }
            NetworkTab::Proxies => {
                for (field, input) in crate::proxies::Field::ALL.iter().zip(&inputs.proxy) {
                    if let Some(value) = self.proxies.draft_value(*field) {
                        sync_input(input, value, window, cx);
                    }
                }
                let on_click = cx.entity().downgrade();
                self.proxies.render(
                    &inputs.proxy,
                    window,
                    std::rc::Rc::new(move |click, window, cx| {
                        on_click
                            .update(cx, |app, cx| app.proxies_click(click, window, cx))
                            .ok();
                    }),
                )
            }
            NetworkTab::Announcements => (self.render_announcements(cx), None),
            NetworkTab::Webhooks => (self.render_webhooks(inputs, window, cx), None),
        }
    }

    fn render_announcements(&mut self, cx: &mut Context<Self>) -> Div {
        use crate::notifications::Announce;
        use crate::ui::fields;
        let settings = self.notifier.settings.clone();
        let app = cx.entity().downgrade();
        let change = |edit: fn(&mut crate::notifications::Settings, bool)| {
            let app = app.clone();
            move |on: bool, cx: &mut App| {
                app.update(cx, |app, cx| {
                    edit(&mut app.notifier.settings, on);
                    cx.notify();
                })
                .ok();
            }
        };
        let choices = Announce::ALL
            .into_iter()
            .map(|choice| {
                let app = app.clone();
                widgets::Choice::new(choice.text(), choice == settings.discord, move |_, cx| {
                    app.update(cx, |app, cx| {
                        app.notifier.settings.discord = choice;
                        cx.notify();
                    })
                    .ok();
                })
            })
            .collect();
        let explanation = match settings.discord {
            Announce::Anonymous => Some(
                "Anonymous posts won't mention your name but will report the exact level your account reached.",
            ),
            Announce::Named => Some(
                "You'll be mentioned in the message, and it will only say you got a level and in which skill.",
            ),
            Announce::Off => None,
        };
        let on = settings.discord != Announce::Off;
        div()
            .flex()
            .flex_col()
            .gap(FIELD_GAP)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::LINE_GAP)
                    .child(widgets::heading("VOLCREN Discord"))
                    .child(widgets::weak(
                        "Shares your level-ups and drops in the achievements channel of the VOLCREN Discord.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::LINE_GAP)
                    .child(label("Announce:", None))
                    .child(grid_cell().child(widgets::combo(
                        "notifications-discord",
                        settings.discord.text(),
                        choices,
                    )))
                    .children(explanation.map(widgets::weak)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(grid_cell().child(fields::checkbox(
                        "announce-levels",
                        "Level-ups",
                        settings.discord_levels,
                        on,
                        change(|s, on| s.discord_levels = on),
                    )))
                    .child(grid_cell().child(fields::checkbox(
                        "announce-drops",
                        "Drops",
                        settings.discord_drops,
                        on,
                        change(|s, on| s.discord_drops = on),
                    ))),
            )
    }

    fn render_webhooks(
        &mut self,
        inputs: &Inputs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        use crate::notifications::{Kind, Label};
        use crate::ui::fields;
        let unfocused = |input: &Entity<InputState>, window: &Window, cx: &App| {
            !input.read(cx).focus_handle(cx).is_focused(window)
        };
        let settings = self.notifier.settings.clone();
        for kind in std::iter::once(None).chain(Kind::ALL.map(Some)) {
            let input = inputs.webhook(kind);
            if unfocused(input, window, cx) {
                sync_input(input, settings.url(kind), window, cx);
            }
        }
        if unfocused(&inputs.min_level, window, cx) {
            sync_input(
                &inputs.min_level,
                &settings.min_level.to_string(),
                window,
                cx,
            );
        }
        if unfocused(&inputs.min_value, window, cx) {
            sync_input(
                &inputs.min_value,
                &settings.min_value.to_string(),
                window,
                cx,
            );
        }
        let app = cx.entity().downgrade();
        let change = move |edit: fn(&mut crate::notifications::Settings, bool)| {
            let app = app.clone();
            move |on: bool, cx: &mut App| {
                app.update(cx, |app, cx| {
                    edit(&mut app.notifier.settings, on);
                    cx.notify();
                })
                .ok();
            }
        };
        let status = match &self.notifier.last {
            Some(outcome) => match &outcome.result {
                Ok(()) if outcome.test => Some(widgets::weak("The test message was sent.")),
                Ok(()) => Some(widgets::weak("The last notification was sent.")),
                Err(error) => Some(widgets::error(format!(
                    "The last notification failed: {error}"
                ))),
            },
            None => None,
        };
        let app = cx.entity().downgrade();
        let labels = Label::ALL
            .into_iter()
            .map(|label| {
                let app = app.clone();
                widgets::Choice::new(label.text(), label == settings.label, move |_, cx| {
                    app.update(cx, |app, cx| {
                        app.notifier.settings.label = label;
                        cx.notify();
                    })
                    .ok();
                })
            })
            .collect();
        let threshold = |checkbox: Checkbox,
                         text: &'static str,
                         input: &Entity<InputState>,
                         width: Pixels,
                         enabled: bool| {
            grid_cell()
                .gap(theme::ITEM_GAP)
                .child(checkbox)
                .child(div().pl(px(12.0)).child(widgets::weak(text)))
                .child(
                    div()
                        .w(width)
                        .child(NumberInput::new(input).small().disabled(!enabled)),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap(FIELD_GAP)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::LINE_GAP)
                    .child(widgets::heading("Webhooks"))
                    .child(widgets::weak(
                        "Messages about your runs, sent by this loader to a webhook of yours, such as a Discord channel's. Each kind can go to its own webhook. The URLs stay on this computer, and scripts can't reach them.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(label("Webhook URL:", None))
                    .child(self.webhook_field(inputs, None, cx))
                    .children(status),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(label("Account in messages:", Some(LABEL_TOOLTIP)))
                    .child(grid_cell().child(widgets::combo(
                        "notifications-label",
                        settings.label.text(),
                        labels,
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(label("Send:", None))
                    .child(threshold(
                        fields::checkbox(
                            "notify-level-ups",
                            "Level ups",
                            settings.level_ups,
                            true,
                            change(|s, on| s.level_ups = on),
                        ),
                        "from level",
                        &inputs.min_level,
                        MIN_LEVEL_WIDTH,
                        settings.level_ups,
                    ))
                    .child(self.webhook_field(inputs, Some(Kind::LevelUps), cx))
                    .child(threshold(
                        fields::checkbox(
                            "notify-drops",
                            "Drops scripts report",
                            settings.drops,
                            true,
                            change(|s, on| s.drops = on),
                        ),
                        "worth at least",
                        &inputs.min_value,
                        MIN_VALUE_WIDTH,
                        settings.drops,
                    ))
                    .child(self.webhook_field(inputs, Some(Kind::Drops), cx))
                    .child(grid_cell().child(fields::checkbox(
                        "notify-run-ended",
                        "Runs that finish, can't go on or fail",
                        settings.run_ended,
                        true,
                        change(|s, on| s.run_ended = on),
                    )))
                    .child(self.webhook_field(inputs, Some(Kind::RunEnded), cx))
                    .child(grid_cell().child(fields::checkbox(
                        "notify-messages",
                        "Messages from scripts",
                        settings.messages,
                        true,
                        change(|s, on| s.messages = on),
                    )))
                    .child(self.webhook_field(inputs, Some(Kind::Messages), cx)),
            )
    }

    fn webhook_field(
        &self,
        inputs: &Inputs,
        kind: Option<crate::notifications::Kind>,
        cx: &mut Context<Self>,
    ) -> Div {
        use crate::notifications::Kind;
        let settings = &self.notifier.settings;
        let enabled = kind.is_none_or(|kind| settings.enabled(kind));
        let own = settings.url(kind);
        let problem = crate::notifications::check_url(own).err();
        let target = settings.target(kind);
        let can_test = enabled
            && !self.notifier.testing()
            && !target.is_empty()
            && crate::notifications::check_url(target).is_ok();
        let id = match kind {
            None => "notifications-test",
            Some(Kind::LevelUps) => "notifications-test-level-ups",
            Some(Kind::Drops) => "notifications-test-drops",
            Some(Kind::RunEnded) => "notifications-test-run-ended",
            Some(Kind::Messages) => "notifications-test-messages",
        };
        let cell = grid_cell()
            .gap(theme::ITEM_GAP)
            .when(kind.is_some(), |this| {
                this.pl(KIND_URL_INDENT).child(widgets::weak("URL:"))
            })
            .child(
                div()
                    .flex_1()
                    .min_w(FIELD_MIN)
                    .max_w(FIELD_MAX)
                    .child(Input::new(inputs.webhook(kind)).small().disabled(!enabled)),
            )
            .child(widgets::button(
                id,
                if kind.is_none() { "Send test" } else { "Test" },
                can_test,
                cx.listener(move |app, _: &ClickEvent, _, cx| {
                    if let Err(error) = app.notifier.test(kind) {
                        app.error(error);
                    }
                    cx.notify();
                }),
            ))
            .when(self.notifier.testing_for(kind), |this| {
                this.child(Spinner::new().small())
            });
        div().flex().flex_col().child(cell).when_some(
            problem.filter(|_| enabled),
            |this, problem| {
                this.child(
                    div()
                        .when(kind.is_some(), |this| this.pl(KIND_URL_INDENT))
                        .child(widgets::error(problem)),
                )
            },
        )
    }

    fn render_admin_settings(
        &mut self,
        inputs: &Inputs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        sync_input(
            &inputs.impersonate,
            &self.settings_page.admin.user,
            window,
            cx,
        );
        let admin = &self.settings_page.admin;
        let running = self.runs.iter().any(Run::is_live);
        let enabled = self.can_impersonate();
        div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .child(widgets::heading("Log in as a user"))
            .child(widgets::weak(
                "Replaces your own sign-in, here and in the MCP server, until you sign out. Every login is recorded. Administrators can't be logged in as.",
            ))
            .when(running, |this| {
                this.child(widgets::weak(
                    "Your running scripts and queues stop first.",
                ))
            })
            .child(
                grid_cell()
                    .pt(px(6.0))
                    .gap(theme::ITEM_GAP)
                    .child(
                        div()
                            .flex_1()
                            .min_w(FIELD_MIN)
                            .max_w(FIELD_MAX)
                            .child(Input::new(&inputs.impersonate).small()),
                    )
                    .child(widgets::button(
                        "admin-impersonate",
                        "Log in as",
                        enabled,
                        cx.listener(|app, _: &ClickEvent, _, cx| {
                            app.impersonate();
                            cx.notify();
                        }),
                    ))
                    .when(admin.busy, |this| this.child(Spinner::new().small())),
            )
            .children(admin.error.clone().map(widgets::error))
    }

    fn render_transport_settings(&mut self) -> Div {
        let data = crate::transports::status();
        if data.busy {
            self.wake.wake_after(Duration::from_millis(250));
        }
        let update_enabled = !data.busy;
        let roll_back_enabled = data.can_roll_back && !data.busy;
        div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .child(widgets::heading("Transportation"))
            .child(widgets::weak(
                "The data scripts use to get around. Which types each account may use is on its page under accounts/.",
            ))
            .child(div().pt(px(6.0)).child(format!("Data: {}", data.version)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::ITEM_GAP)
                    .child(
                        widgets::button(
                            "transports-update",
                            "Check for update",
                            update_enabled,
                            |_, _, _| crate::transports::update_now(),
                        )
                        .when(update_enabled, |this| {
                            this.tooltip(widgets::tooltip(
                                "Asks for the newest data now. The loader also does this once a day.",
                            ))
                        }),
                    )
                    .child(
                        widgets::button(
                            "transports-roll-back",
                            "Roll back",
                            roll_back_enabled,
                            |_, _, _| crate::transports::roll_back_now(),
                        )
                        .when(roll_back_enabled, |this| {
                            this.tooltip(widgets::tooltip(
                                "Goes back to the version before this one, if this one causes trouble.",
                            ))
                        }),
                    )
                    .when(data.busy, |this| this.child(Spinner::new().small())),
            )
            .when(!data.message.is_empty(), |this| {
                this.child(widgets::weak(data.message.clone()))
            })
    }
}

const FIELD_GAP: Pixels = px(16.0);

pub(super) const SETTINGS_TABS: [(SettingsTab, &str, &str); 5] = [
    (SettingsTab::System, ICON_SYSTEM, "System"),
    (SettingsTab::Interface, ICON_INTERFACE, "Interface"),
    (
        SettingsTab::Network(NetworkTab::Http),
        ICON_NETWORK,
        "Network",
    ),
    (
        SettingsTab::Transportation,
        ICON_TRANSPORTATION,
        "Transportation",
    ),
    (SettingsTab::Admin, ICON_ADMIN, "Admin"),
];

pub(super) const NETWORK_TABS: [(NetworkTab, &str, &str); 4] = [
    (NetworkTab::Http, ICON_HTTP, "HTTP"),
    (NetworkTab::Proxies, ICON_PROXIES, "Proxies"),
    (
        NetworkTab::Announcements,
        ICON_ANNOUNCEMENTS,
        "Announcements",
    ),
    (NetworkTab::Webhooks, ICON_WEBHOOKS, "Webhooks"),
];

fn grid_cell() -> Div {
    div().flex().items_center().h(theme::interact_height())
}

fn label(text: &'static str, tooltip: Option<&'static str>) -> Div {
    grid_cell().child(
        div()
            .id(text)
            .whitespace_nowrap()
            .child(text)
            .when_some(tooltip, |this, tooltip| {
                this.tooltip(widgets::tooltip(tooltip))
            }),
    )
}

fn settings_form(rows: Vec<(Div, Div)>) -> Div {
    div().flex().flex_col().gap(FIELD_GAP).children(
        rows.into_iter()
            .map(|(label, control)| div().flex().flex_col().child(label).child(control)),
    )
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![
        ("settings", |app| {
            app.page = Page::Settings(SettingsTab::System)
        }),
        ("settings-interface", |app| {
            app.page = Page::Settings(SettingsTab::Interface)
        }),
        ("network-http", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Http))
        }),
        ("network-proxies-empty", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Proxies))
        }),
        ("network-announcements", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Announcements));
            app.notifier.settings.discord = crate::notifications::Announce::Named;
            app.notifier.settings.discord_drops = false;
        }),
        ("network-webhooks", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Webhooks));
            app.notifier.settings.url = "https://discord.com/api/webhooks/1/token".into();
            app.notifier.settings.min_value = 100_000;
            app.notifier.settings.drops_url = "https://discord.com/api/webhooks/2/token".into();
            app.notifier.settings.messages = false;
        }),
        ("settings-transportation", |app| {
            app.page = Page::Settings(SettingsTab::Transportation)
        }),
        ("settings-admin", |app| {
            app.page = Page::Settings(SettingsTab::Admin);
            if let Some(me) = app.auth.me_mut() {
                me.role = "administrator".into();
            }
            app.settings_page.admin.user = "someone".into();
        }),
        ("network-proxies", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Proxies));
            app.proxies = crate::proxies::Proxies::with(snapshot_proxies());
        }),
        ("network-proxy-dialog", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Proxies));
            app.proxies = crate::proxies::Proxies::with(snapshot_proxies());
            app.proxies.click(
                crate::proxies::Click::Edit("Residential US".into()),
                &|_| None,
            );
        }),
        ("network-whitelist", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Http));
            let mut list = crate::script::write(&app.http_whitelist);
            list.add("api.example.com").unwrap();
            list.add("*.example.org").unwrap();
            drop(list);
            app.whitelist_page.click(
                crate::whitelist::Click::Delete("*.example.org".into()),
                &mut crate::script::write(&app.http_whitelist),
            );
        }),
        ("network-whitelist-dialog", |app| {
            app.page = Page::Settings(SettingsTab::Network(NetworkTab::Http));
            let mut list = crate::script::write(&app.http_whitelist);
            app.whitelist_page
                .click(crate::whitelist::Click::Add, &mut list);
            app.whitelist_page.set_draft_input("not a host".into());
            app.whitelist_page
                .click(crate::whitelist::Click::Save, &mut list);
        }),
    ]
}

#[cfg(test)]
pub(super) fn snapshot_proxies() -> Vec<crate::proxies::Saved> {
    vec![
        crate::proxies::Saved {
            name: "Residential US".into(),
            host: "us.proxy.example.com".into(),
            port: 1080,
            username: "alt-one".into(),
            password: "secret".into(),
        },
        crate::proxies::Saved {
            name: "Home server".into(),
            host: "203.0.113.7".into(),
            port: 9050,
            username: String::new(),
            password: String::new(),
        },
    ]
}
