use gpui_kit::component::scroll::ScrollableElement;

use super::*;
use crate::ui::{theme, widgets};

fn run_id(what: &str, run: &Run) -> ElementId {
    ElementId::Name(format!("session-{what}-{}", run.id).into())
}

impl LoaderApp {
    fn session_listener(
        id: u64,
        act: fn(&mut Self, u64),
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        on_click(cx, move |app| act(app, id))
    }

    pub(super) fn render_session_billing(&self, run: &Run, store: &StoreRun, rate: f64) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(theme::ITEM_GAP)
            .gap_y(theme::LINE_GAP)
            .child(
                div()
                    .id(run_id("rate", run))
                    .tooltip(widgets::tooltip(EXTRA_SESSION_FEE_HINT))
                    .child(
                        widgets::credits(crate::api::models::rate_label(rate), "/h", false)
                            .font_weight(FontWeight::BOLD),
                    ),
            )
            .when(store.fee > 0, |this| {
                this.child(
                    widgets::weak("includes the extra-session fee")
                        .text_size(theme::small())
                        .id(run_id("fee", run))
                        .tooltip(widgets::tooltip(EXTRA_SESSION_FEE_HINT)),
                )
            })
            .when(store.fee_charged > 0, |this| {
                this.child(
                    widgets::credits(
                        crate::api::models::credits_label(store.fee_charged as f64),
                        " in fees so far",
                        false,
                    )
                    .text_size(theme::small()),
                )
            })
    }

    fn render_session_card(
        &self,
        run: &Run,
        minutes_per_month: i64,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let client = run.target.as_ref().map_or("No client".to_owned(), |t| {
            format!("Client {}", t.client.pid)
        });
        let rate = run
            .store
            .as_ref()
            .map_or(0.0, |store| store.rate_per_hour(minutes_per_month));
        let billed = run
            .store
            .as_ref()
            .filter(|store| rate > 0.0 || store.fee_charged > 0);
        let state = run.state();
        let about = state.label().to_owned();
        let title = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(theme::ITEM_GAP)
            .gap_y(theme::LINE_GAP)
            .child(
                widgets::status_dot(state.color())
                    .id(run_id("dot", run))
                    .tooltip(widgets::tooltip(about.clone())),
            )
            .child(
                widgets::strong(run.title.clone())
                    .text_size(theme::heading())
                    .id(run_id("title", run))
                    .tooltip(widgets::tooltip(about)),
            )
            .child(widgets::weak(crate::xp::duration(run.run_time())))
            .child(widgets::weak(client.clone()))
            .when(billed.is_none(), |this| {
                this.child(
                    widgets::weak("free")
                        .text_size(theme::small())
                        .id(run_id("free", run))
                        .tooltip(widgets::tooltip(if run.store.is_some() {
                            "This session costs nothing."
                        } else {
                            "Run from a local file, not billed."
                        })),
                )
            });
        let buttons = widgets::button_group(false).child(widgets::icon_button(
            run_id("open", run),
            ICON_OPEN_RUN,
            "Open",
            width,
            true,
            Self::session_listener(
                run.id,
                |app, id| app.go(Page::Run(RunPage::Overview), Some(id)),
                cx,
            ),
        ));
        widgets::card()
            .flex()
            .flex_col()
            .items_start()
            .gap(theme::LINE_GAP)
            .child(title)
            .children(billed.map(|store| self.render_session_billing(run, store, rate)))
            .child(div().mt(theme::LINE_GAP).child(buttons))
    }

    pub(super) fn render_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let minutes_per_month = self.auth.me().map_or(43_200, |me| me.minutes_per_month);
        let width = widgets::icon_button_width(window, &[(ICON_OPEN_RUN, "Open")]);
        let cards: Vec<Div> = self
            .runs
            .iter()
            .filter(|run| !run.is_live())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|run| self.render_session_card(run, minutes_per_month, width, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(theme::LINE_GAP)
            .child(widgets::heading("History"))
            .when(cards.is_empty(), |this| {
                this.child(widgets::weak("No scripts have run yet."))
            })
            .child(
                div()
                    .id("history")
                    .flex_1()
                    .min_h_0()
                    .mt(px(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .pt(px(8.0))
                            .children(cards),
                    )
                    .overflow_y_scrollbar(),
            )
            .into_any_element()
    }
}

#[cfg(test)]
pub(super) fn fake_run(
    app: &mut LoaderApp,
    pid: u32,
    title: &str,
    script: Option<Script>,
    store: Option<(i64, i64, i64)>,
    minutes: u64,
) {
    let id = app.next_run_id();
    let store = store.map(|(price, fee, fee_charged)| StoreRun {
        session_id: format!("session-{id}"),
        script_id: title.to_lowercase(),
        community: false,
        closed: channel().1,
        price,
        rank: 1,
        fee,
        fee_charged,
        announcements: None,
    });
    let target = super::store_page::fake_target(pid);
    let mut run = Run::new(
        id,
        title.into(),
        script,
        Some(target),
        store,
        &Settings::default(),
    );
    run.started = Instant::now() - Duration::from_secs(minutes * 60 + 17);
    if run
        .script
        .as_ref()
        .is_some_and(|script| !script.is_running())
    {
        run.ended = Some(Instant::now());
    }
    app.runs.push(run);
}

#[cfg(test)]
pub(super) fn running(paused: bool) -> Option<Script> {
    Some(Script::stand_in(paused, false, false))
}

#[cfg(test)]
pub(super) fn populated(app: &mut LoaderApp) {
    super::clients::populated(app);
    fake_run(
        app,
        4120,
        "Tempoross",
        running(false),
        Some((180_000, 0, 0)),
        83,
    );
    fake_run(
        app,
        4120,
        "Raid helper",
        Some(Script::stand_in(false, false, true)),
        Some((120_000, 0, 0)),
        140,
    );
    if let Some(run) = app.runs.last_mut() {
        run.finished = Some((Err("the boss despawned".into()), false));
    }
    fake_run(
        app,
        6012,
        "Miner",
        running(true),
        Some((70_000, 2_000_000, 25_000)),
        12,
    );
    fake_run(app, 5388, "Fletcher", None, Some((90_000, 0, 0)), 0);
    app.targets[1] = super::clients::target(
        5388,
        "Game client - second account",
        Some("2026.11.20-abc1234"),
        false,
    );
    fake_run(
        app,
        6012,
        "old.luau",
        Some(Script::stand_in(false, false, true)),
        None,
        9,
    );
    fake_run(
        app,
        9100,
        "editor.luau",
        Some(Script::stand_in(false, true, false)),
        None,
        1,
    );
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![("history", |app| {
        populated(app);
        app.page = Page::History;
    })]
}
