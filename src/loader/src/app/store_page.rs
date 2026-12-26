use std::{cell::Cell, rc::Rc};

use gpui_kit::component::Sizable;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::{Entity, SharedString, Size, Subscription};

use super::*;
use crate::store::Action;
use crate::ui::{theme, widgets};

const CARD_GAP: Pixels = px(12.0);
const CARD_MIN_WIDTH: Pixels = px(300.0);

pub(super) struct Ui {
    search: Entity<InputState>,
    code: Entity<InputState>,
    size: Rc<Cell<Size<Pixels>>>,
    _subscriptions: [Subscription; 2],
}

impl Ui {
    fn new(store: &Store, window: &mut Window, cx: &mut Context<LoaderApp>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search")
                .default_value(store.search.clone())
        });
        let code = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Paste a share code")
                .default_value(store.code.clone())
        });
        let subscriptions = [
            cx.subscribe_in(&search, window, |app, input, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    app.store.search = input.read(cx).value().to_string();
                    cx.notify();
                }
            }),
            cx.subscribe_in(&code, window, |app, input, event: &InputEvent, _, cx| {
                match event {
                    InputEvent::Change => app.store.code = input.read(cx).value().to_string(),
                    InputEvent::PressEnter { .. } => app.redeem_code(),
                    _ => return,
                }
                cx.notify();
            }),
        ];
        Self {
            search,
            code,
            size: Rc::new(Cell::new(window.viewport_size())),
            _subscriptions: subscriptions,
        }
    }

    fn sync(&self, store: &Store, window: &mut Window, cx: &mut App) {
        for (input, value) in [(&self.search, &store.search), (&self.code, &store.code)] {
            if input.read(cx).value().as_ref() != value.as_str() {
                let value = SharedString::from(value.clone());
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }
}

fn card_columns(width: Pixels) -> u16 {
    ((width + CARD_GAP) / (CARD_MIN_WIDTH + CARD_GAP)).max(1.0) as u16
}

fn script_id(what: &str, script: &StoreScript) -> ElementId {
    ElementId::Name(format!("store-{what}-{}", script.id).into())
}

impl LoaderApp {
    fn store_action(&mut self, action: Action) {
        match action {
            Action::OpenSite(path) => open_site(&self.api.config().site_url, &path),
            Action::Refresh => {
                self.fetch_scripts();
                self.api_job(|api| Event::Me(api.me()));
            }
            Action::Run(script, pid) => {
                if let Some(target) = self.free_client(pid).cloned() {
                    self.open_store_script(*script, target);
                }
            }
            Action::Redeem(code) => {
                self.store.redeeming = true;
                self.store.redeem_result = None;
                self.api_job(move |api| Event::Redeemed(api.redeem(&code)));
            }
            Action::RemoveGrant(script) => {
                let id = script.id.clone();
                self.api_job(move |api| Event::GrantRemoved {
                    result: api.remove_grant(&id),
                    id,
                });
            }
        }
    }

    fn redeem_code(&mut self) {
        if let Some(action) = self.store.redeem() {
            self.store_action(action);
        }
    }

    pub(super) fn act(
        action: impl Fn() -> Action + 'static,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |app, _: &ClickEvent, _, cx| {
            app.store_action(action());
            cx.stop_propagation();
            cx.notify();
        })
    }

    fn render_store_signed_out(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match self.auth {
            Auth::Restoring => div().child(RESTORING_SIGN_IN),
            Auth::SigningIn(_) => div().child(WAITING_FOR_BROWSER),
            _ => div()
                .flex()
                .flex_col()
                .items_start()
                .gap(theme::LINE_GAP)
                .child("Sign in with Discord to browse and run scripts.")
                .child(widgets::button(
                    "store-sign-in",
                    "Sign in",
                    true,
                    cx.listener(|app, _: &ClickEvent, _, cx| {
                        app.start_sign_in();
                        cx.notify();
                    }),
                )),
        }
        .into_any_element()
    }

    fn render_store_filters(
        &self,
        section: Section,
        me: &Me,
        search: &Entity<InputState>,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let app = cx.entity().downgrade();
        let category = |name: String, label: String, selected: bool| {
            let app = app.clone();
            widgets::Choice::new(label, selected, move |_, cx| {
                let name = name.clone();
                app.update(cx, |app, cx| {
                    app.store.category = name;
                    cx.notify();
                })
                .ok();
            })
        };
        let choices = std::iter::once(category(
            String::new(),
            "All categories".into(),
            self.store.category.is_empty(),
        ))
        .chain(self.store.categories().into_iter().map(|name| {
            let selected = name == self.store.category;
            category(name.clone(), name, selected)
        }))
        .collect();
        let current = if self.store.category.is_empty() {
            "All categories".to_owned()
        } else {
            self.store.category.clone()
        };
        let community = me.is_tester_or_above().then(|| {
            let app = app.clone();
            Checkbox::new("store-community")
                .label("Community")
                .checked(self.store.community)
                .tooltip(
                    "List every community script you can see. They stay out of the default list.",
                )
                .small()
                .on_click(move |checked, _, cx| {
                    let checked = *checked;
                    app.update(cx, |app, cx| {
                        app.store.community = checked;
                        app.store_action(Action::Refresh);
                        cx.notify();
                    })
                    .ok();
                })
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(theme::ITEM_GAP)
            .gap_y(theme::LINE_GAP)
            .child(
                Input::new(search)
                    .small()
                    .w((width * 0.4).clamp(px(100.0), px(220.0))),
            )
            .when(section == Section::Scripts, |this| {
                this.child(widgets::combo("store-category", current, choices))
            })
            .child(widgets::button(
                "store-refresh",
                "Refresh",
                !self.store.loading,
                Self::act(|| Action::Refresh, cx),
            ))
            .children(community)
            .when(self.store.loading, |this| this.child(Spinner::new()))
    }

    fn render_store_redeem(
        &self,
        code: &Entity<InputState>,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let result = self.store.redeem_result.as_ref().map(|(ok, message)| {
            div()
                .text_color(if *ok { theme::GREEN } else { theme::RED })
                .child(message.clone())
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(theme::ITEM_GAP)
            .gap_y(theme::LINE_GAP)
            .child(
                Input::new(code)
                    .small()
                    .disabled(self.store.redeeming)
                    .w((width - px(190.0)).clamp(px(120.0), px(420.0))),
            )
            .child(widgets::button(
                "store-redeem",
                "Redeem",
                self.store.can_redeem(),
                cx.listener(|app, _: &ClickEvent, _, cx| {
                    app.redeem_code();
                    cx.notify();
                }),
            ))
            .when(self.store.redeeming, |this| this.child(Spinner::new()))
            .children(result)
    }

    fn render_store_details(&self, script: &StoreScript, cx: &mut Context<Self>) -> Div {
        let origin = div()
            .id(script_id("origin", script))
            .text_size(theme::small())
            .text_color(crate::store::origin_color(script))
            .tooltip(widgets::tooltip(crate::store::origin_hint(script)))
            .child(crate::store::origin_label(script));
        let tags = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(theme::ITEM_GAP)
            .gap_y(theme::LINE_GAP)
            .child(widgets::strong(script.title.clone()).text_size(theme::heading()))
            .child(widgets::weak(format!("by {}", script.author)))
            .child(div().text_size(theme::small()).child(script.stage.clone()))
            .child(origin)
            .when(script.granted, |this| {
                this.child(
                    div()
                        .text_size(theme::small())
                        .text_color(theme::GREEN)
                        .child("shared with you"),
                )
            });
        let grant =
            script.granted.then(|| {
                let row = div().flex().w_full().items_center().gap(theme::ITEM_GAP);
                if self.store.removing.as_deref() == Some(script.id.as_str()) {
                    let removed = script.clone();
                    row.child(div().flex_1().min_w_0().child(
                        "Remove it from your account? You'll need a new code to get it back.",
                    ))
                    .child(widgets::button(
                        script_id("remove", script),
                        "Remove",
                        true,
                        Self::act(move || Action::RemoveGrant(Box::new(removed.clone())), cx),
                    ))
                    .child(widgets::button(
                        script_id("keep", script),
                        "Keep",
                        true,
                        cx.listener(|app, _: &ClickEvent, _, cx| {
                            app.store.removing = None;
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ))
                } else {
                    let id = script.id.clone();
                    row.child(
                        widgets::button(
                            script_id("start-remove", script),
                            "Remove from my account",
                            true,
                            cx.listener(move |app, _: &ClickEvent, _, cx| {
                                app.store.removing = Some(id.clone());
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .h(px(18.0)),
                    )
                }
            });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(theme::LINE_GAP)
            .child(tags)
            .child(format!("{} online", script.online))
            .child(crate::store::price(script))
            .when(!script.description.is_empty(), |this| {
                this.child(widgets::weak(script.description.clone()))
            })
            .children(grant)
    }

    fn render_run_action(
        &self,
        me: &Me,
        script: &StoreScript,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let pid = self.selected_client().filter(|_| self.client_supported());
        let block = match pid {
            Some(pid) => self.run_block(self.free_client(pid)),
            None => Some("Pick a client with the agent loaded in the topbar.".to_owned()),
        };
        let blocked = block.or_else(|| script.blocked(me.microcredits, me.min_balance_minutes));
        let has_site = !self.api.config().site_url.is_empty();
        if has_site && script.short_of_funds(me.microcredits, me.min_balance_minutes) {
            let reason = script
                .blocked(me.microcredits, me.min_balance_minutes)
                .unwrap_or_default();
            return widgets::icon_button(
                script_id("add-funds", script),
                crate::store::ICON_ADD_FUNDS,
                "Add funds",
                width,
                true,
                Self::act(|| Action::OpenSite("/credits".to_owned()), cx),
            )
            .tooltip(widgets::tooltip(reason));
        }
        let run = script.clone();
        widgets::icon_button(
            script_id("run", script),
            ICON_START,
            "Run",
            width,
            blocked.is_none(),
            cx.listener(move |app, _: &ClickEvent, _, cx| {
                if let Some(pid) = pid {
                    app.store_action(Action::Run(Box::new(run.clone()), pid));
                }
                cx.notify();
            }),
        )
        .when_some(blocked, |this, reason| {
            this.tooltip(widgets::tooltip(reason))
        })
    }

    pub(super) fn code_path(&self, script: &StoreScript) -> Option<String> {
        let readable =
            self.auth.me()?.can_read_code(script) && !self.api.config().site_url.is_empty();
        let revision = script.revision.filter(|_| readable)?;
        Some(format!(
            "/{}/{}/code?revision={revision}",
            Section::of(script).name(),
            script.url
        ))
    }

    pub(super) fn render_script_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(me) = self.auth.me().cloned() else {
            return self.render_store_signed_out(cx);
        };
        let Some(script) = self.shown_script().cloned() else {
            let message = if self.store.loading {
                "Loading the script\u{2026}"
            } else {
                "This script isn't in the store any more."
            };
            return widgets::weak(message).into_any_element();
        };
        let section = Section::of(&script);
        self.fetch_script_content(&script.id);
        let content = match self.store.contents.get(&script.id) {
            Some(crate::store::Content::Loaded(text)) if !text.trim().is_empty() => {
                Some(div().child(text.clone()))
            }
            Some(crate::store::Content::Failed(message)) => Some(error_label(message.clone())),
            Some(crate::store::Content::Loading) => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::ITEM_GAP)
                    .child(Spinner::new())
                    .child(widgets::weak("Loading the script's page\u{2026}")),
            ),
            _ => None,
        };
        let width = widgets::icon_button_width(
            window,
            &[
                (ICON_BACK, "Back"),
                (crate::store::ICON_WEBSITE, "Website"),
                (crate::store::ICON_CODE, "Code"),
                (ICON_QUEUE, "Queue"),
                (ICON_START, "Run"),
                (crate::store::ICON_ADD_FUNDS, "Add funds"),
            ],
        );
        let back = widgets::icon_button(
            "script-back",
            ICON_BACK,
            "Back",
            width,
            true,
            cx.listener(move |app, _: &ClickEvent, _, cx| {
                app.go(Page::Store(section), None);
                cx.notify();
            }),
        );
        let website = (!self.api.config().site_url.is_empty()).then(|| {
            let path = format!("/{}/{}", section.name(), script.url);
            widgets::icon_button(
                script_id("page-website", &script),
                crate::store::ICON_WEBSITE,
                "Website",
                width,
                true,
                Self::act(move || Action::OpenSite(path.clone()), cx),
            )
            .tooltip(widgets::tooltip("Opens the script's page on the website."))
        });
        let code = self.code_path(&script).map(|path| {
            widgets::icon_button(
                script_id("page-code", &script),
                crate::store::ICON_CODE,
                "Code",
                width,
                true,
                Self::act(move || Action::OpenSite(path.clone()), cx),
            )
            .tooltip(widgets::tooltip("Opens the script's code on the website."))
        });
        let fact = |label: &'static str, value: String| {
            div()
                .flex()
                .gap(theme::ITEM_GAP)
                .child(
                    div()
                        .flex_none()
                        .w(px(100.0))
                        .text_color(theme::COMMENT)
                        .child(label),
                )
                .child(div().min_w_0().child(value))
        };
        let categories = if script.categories.is_empty() {
            "None".to_owned()
        } else {
            script.categories.join(", ")
        };
        let revision = script
            .revision
            .map_or("Not released".to_owned(), |revision| format!("#{revision}"));
        let updated = script
            .updated_at
            .as_deref()
            .and_then(|at| at.get(..10))
            .unwrap_or("Unknown")
            .to_owned();
        let queueable = if script.queueable { "Yes" } else { "No" };
        let access = if script.can_access {
            "You can run it"
        } else {
            "You can't run it"
        };
        let facts = div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .child(fact("Categories", categories))
            .child(fact("Revision", revision))
            .child(fact("Updated", updated))
            .child(fact("Queueable", queueable.to_owned()))
            .child(fact("Access", access.to_owned()));
        let actions = widgets::button_group(false)
            .child(widgets::icon_button(
                script_id("page-queue", &script),
                ICON_QUEUE,
                "Queue",
                width,
                false,
                |_, _, _| {},
            ))
            .child(self.render_run_action(&me, &script, width, cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(theme::LINE_GAP)
            .child(
                div()
                    .id("script-page")
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .gap(theme::ITEM_GAP)
                                    .child(back)
                                    .child(
                                        div()
                                            .flex()
                                            .gap(theme::ITEM_GAP)
                                            .children(code)
                                            .children(website),
                                    ),
                            )
                            .child(self.render_store_details(&script, cx))
                            .children(content)
                            .child(widgets::separator())
                            .child(facts),
                    )
                    .overflow_y_scrollbar(),
            )
            .child(div().flex().justify_end().child(actions))
            .into_any_element()
    }

    fn render_script_entry(&self, script: &StoreScript, cx: &mut Context<Self>) -> Stateful<Div> {
        widgets::card()
            .id(script_id("entry", script))
            .cursor_pointer()
            .hover(|style| style.bg(theme::BG_HL))
            .on_click(Self::show_script(script.id.clone(), cx))
            .child(self.render_store_details(script, cx))
    }

    pub(super) fn render_store(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.auth.me().is_none() {
            return self.render_store_signed_out(cx);
        }
        if !self.store.loaded && !self.store.loading && self.store.error.is_none() {
            self.fetch_scripts();
        }
        let ui = self
            .store_page
            .get_or_insert_with(|| Ui::new(&self.store, window, cx));
        ui.sync(&self.store, window, cx);
        let (search, code, cell) = (ui.search.clone(), ui.code.clone(), ui.size.clone());
        let width = cell.get().width;
        let Some(me) = self.auth.me().cloned() else {
            return div().into_any_element();
        };
        let cards: Vec<AnyElement> = self
            .store
            .visible(section)
            .map(|script| self.render_script_entry(script, cx).into_any_element())
            .collect();
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(theme::LINE_GAP)
            .child(widgets::measure(cell))
            .child(self.render_store_filters(section, &me, &search, width, cx))
            .child(
                self.render_store_redeem(&code, width, cx)
                    .mb(theme::LINE_GAP),
            )
            .children(self.store.error.clone().map(error_label))
            .when(
                self.store.loaded
                    && !self.store.loading
                    && self.store.error.is_none()
                    && self.store.listed(section).next().is_none(),
                |this| this.child(format!("No {} available.", section.name())),
            )
            .child(
                div()
                    .id("store-scripts")
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .grid()
                            .grid_cols(card_columns(width))
                            .gap(CARD_GAP)
                            .pt(px(8.0))
                            .children(cards),
                    )
                    .overflow_y_scrollbar(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
pub(super) fn fake_script(title: &str, price: i64) -> StoreScript {
    StoreScript {
        id: title.to_lowercase().replace(' ', "-"),
        url: title.to_lowercase().replace(' ', "-"),
        title: title.into(),
        description: String::new(),
        categories: Vec::new(),
        stage: "stable".into(),
        price,
        revision: Some(3),
        updated_at: Some("2026-11-28T01:32:12.123+00:00".into()),
        cover_url: None,
        can_access: true,
        author: "volcren".into(),
        online: 0,
        community: false,
        granted: false,
        queueable: false,
    }
}

#[cfg(test)]
pub(super) fn fake_target(pid: u32) -> Target {
    serde_json::from_value(serde_json::json!({
        "client": {
            "pid": pid,
            "exe": "client.exe",
            "title": "the client",
            "is_64bit": true,
            "loaded": "agent",
        },
        "location": { "prefix": "/nonexistent/prefix", "wine": "wine", "env": [] },
    }))
    .expect("a target")
}

#[cfg(test)]
fn fake_scripts() -> Vec<StoreScript> {
    let free = StoreScript {
        description: "Plays the fishing minigame from start to finish and banks the rewards."
            .into(),
        categories: vec!["fishing".into()],
        online: 41,
        ..fake_script("Tempoross", 0)
    };
    let paid = StoreScript {
        description:
            "Mines and banks ore at a dozen sites, with world hopping when rocks are taken.".into(),
        categories: vec!["mining".into()],
        online: 7,
        ..fake_script("Miner", 180_000)
    };
    let community = StoreScript {
        description: "Keeps the braziers lit and fletches kindling between rounds.".into(),
        categories: vec!["firemaking".into()],
        community: true,
        author: "someone".into(),
        stage: "beta".into(),
        online: 2,
        ..fake_script("Brazier helper", 70_000)
    };
    let granted = StoreScript {
        description: "A private build shared with a share code.".into(),
        granted: true,
        community: true,
        author: "friend".into(),
        stage: "alpha".into(),
        ..fake_script("Shared farm run", 0)
    };
    let expensive = StoreScript {
        description: "Needs more CREDIT than the account holds.".into(),
        can_access: false,
        online: 1,
        ..fake_script("Raid helper", 100_000_000)
    };
    let unreleased = StoreScript {
        revision: None,
        can_access: false,
        stage: "draft".into(),
        ..fake_script("Unreleased", 120_000)
    };
    let quest = StoreScript {
        description: "Fetches the egg, milk and flour and finishes the quest.".into(),
        categories: vec!["quests".into()],
        online: 3,
        ..fake_script("Cook's Assistant", 0)
    };
    vec![free, paid, community, granted, expensive, unreleased, quest]
}

#[cfg(test)]
fn populated(app: &mut LoaderApp) {
    app.page = Page::Store(Section::Scripts);
    app.store.scripts = fake_scripts();
    app.store.loaded = true;
    app.targets = vec![fake_target(4242)];
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![
        ("store", populated),
        ("quests", |app| {
            populated(app);
            app.go(Page::Store(Section::Quests), None);
        }),
        ("script", |app| {
            populated(app);
            app.page = Page::Script;
            app.open_script = Some("miner".into());
            app.store.contents.insert(
                "miner".into(),
                crate::store::Content::Loaded(
                    "Picks the closest free rock and banks when the inventory is full.\n\nSupports copper, tin, iron, coal and gold.".into(),
                ),
            );
        }),
        ("script-unsupported", |app| {
            populated(app);
            app.targets[0].client.loaded = None;
            app.page = Page::Script;
            app.open_script = Some("miner".into());
            app.store
                .contents
                .insert("miner".into(), crate::store::Content::Loaded(String::new()));
        }),
        ("script-loading", |app| {
            populated(app);
            app.page = Page::Script;
            app.open_script = Some("miner".into());
            app.store
                .contents
                .insert("miner".into(), crate::store::Content::Loading);
        }),
        ("script-client-busy", |app| {
            populated(app);
            app.starting = Some(4242);
            app.page = Page::Script;
            app.open_script = Some("miner".into());
        }),
        ("store-tester-busy", |app| {
            populated(app);
            app.auth = Auth::SignedIn(Me {
                role: "tester".into(),
                ..super::snapshots::me()
            });
            app.store.community = true;
            app.store.loading = true;
            app.store.redeeming = true;
            app.store.code = "ab".repeat(32);
            app.store.search = "e".into();
            app.store.removing = Some("shared-farm-run".into());
        }),
        ("store-redeem-error", |app| {
            populated(app);
            app.store.code = "not a code".into();
            app.store.redeem_result = Some((
                false,
                "A share code is 64 characters: the digits 0-9 and the letters a-f.".into(),
            ));
            app.store.category = "mining".into();
        }),
        ("store-error", |app| {
            app.page = Page::Store(Section::Scripts);
            app.targets = vec![fake_target(4242)];
            app.store.loaded = true;
            app.store.error = Some("Couldn't reach the server: connection refused".into());
        }),
        ("store-empty", |app| {
            app.page = Page::Store(Section::Scripts);
            app.targets = vec![fake_target(4242)];
            app.store.loaded = true;
        }),
    ]
}
