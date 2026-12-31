use super::*;

use std::rc::Rc;

use gpui_kit::Entity;
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;

use crate::ui::widgets;

pub(super) const FEEDBACK_TABS: [(FeedbackTab, &str, &str); 3] = [
    (FeedbackTab::Bugs, ICON_BUG, "Bug reports"),
    (FeedbackTab::Features, ICON_FEATURE, "Feature requests"),
    (FeedbackTab::Ratings, ICON_RATINGS, "Ratings"),
];

#[derive(Default)]
pub(super) struct Ui {
    descriptions: HashMap<(ReportKind, String), Entity<TextareaState>>,
}

impl LoaderApp {
    fn feedback_description(
        &mut self,
        kind: ReportKind,
        session_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        let key = (kind, session_id.to_owned());
        let input = match self.feedback_page.descriptions.get(&key) {
            Some(input) => input.clone(),
            None => {
                let input = feedback::description_input(window, cx);
                let id = session_id.to_owned();
                cx.subscribe_in(
                    &input,
                    window,
                    move |app, input, event: &InputEvent, window, cx| {
                        if !matches!(event, InputEvent::Change) {
                            return;
                        }
                        let mut text = input.read(cx).value().to_string();
                        if let Some(limited) = feedback::limit_description(&text) {
                            text = limited;
                            let value = text.clone();
                            input.update(cx, |state, cx| state.set_value(value, window, cx));
                        }
                        app.feedback.draft(kind, &id).description = text;
                    },
                )
                .detach();
                self.feedback_page.descriptions.insert(key, input.clone());
                input
            }
        };
        let wanted = self.feedback.draft(kind, session_id).description.clone();
        if input.read(cx).value().as_ref() != wanted {
            input.update(cx, |state, cx| state.set_value(wanted, window, cx));
        }
        input
    }

    fn feedback_clicks(
        kind: ReportKind,
        cx: &mut Context<Self>,
    ) -> impl Fn(&str) -> feedback::OnClick + use<> {
        let app = cx.entity().downgrade();
        move |session_id| {
            let (app, session_id) = (app.clone(), session_id.to_owned());
            Rc::new(move |click, _, cx| {
                app.update(cx, |app, cx| {
                    let action = app.feedback.click(kind, &session_id, click);
                    app.apply_feedback_actions(action.into_iter().collect());
                    cx.notify();
                })
                .ok();
            })
        }
    }

    pub(super) fn feedback_rates(
        cx: &mut Context<Self>,
    ) -> impl Fn(&str) -> feedback::OnRate + use<> {
        let app = cx.entity().downgrade();
        move |session_id| {
            let (app, session_id) = (app.clone(), session_id.to_owned());
            Rc::new(move |score, _, cx| {
                app.update(cx, |app, cx| {
                    let action = app.feedback.rate(&session_id, score);
                    app.apply_feedback_actions(action.into_iter().collect());
                    cx.notify();
                })
                .ok();
            })
        }
    }

    pub(super) fn render_feedback(
        &mut self,
        tab: FeedbackTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs = development::page_tabs(
            "feedback-tab",
            FEEDBACK_TABS.iter().map(|&(shown, icon, name)| {
                (
                    icon,
                    name,
                    Some((Page::Feedback(shown), None)),
                    shown == tab,
                )
            }),
            cx,
        );
        let page = div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(tabs.flex_none())
            .child(widgets::separator().flex_none());
        if self.auth.me().is_none() {
            return page
                .child(
                    widgets::tab_content()
                        .child("Sign in to report bugs, request features and rate scripts."),
                )
                .into_any_element();
        }
        self.fetch_sessions_if_stale();
        let running: Vec<String> = self.store_runs().map(|s| s.session_id.clone()).collect();
        let on_refresh = cx.listener(|app, _: &ClickEvent, _, cx| {
            app.apply_feedback_actions(vec![feedback::Action::Refresh]);
            cx.notify();
        });
        let content = match tab {
            FeedbackTab::Ratings => {
                self.feedback
                    .render_ratings(&running, on_refresh, Self::feedback_rates(cx))
            }
            FeedbackTab::Bugs | FeedbackTab::Features => {
                let kind = if tab == FeedbackTab::Bugs {
                    ReportKind::Bug
                } else {
                    ReportKind::Feature
                };
                let ids: Vec<String> = [feedback::CLIENT.to_owned()]
                    .into_iter()
                    .chain(self.feedback.sessions.iter().map(|s| s.session_id.clone()))
                    .collect();
                self.feedback_page
                    .descriptions
                    .retain(|(_, id), _| ids.contains(id));
                for id in &ids {
                    self.feedback_description(kind, id, window, cx);
                }
                let include_system = (kind == ReportKind::Bug).then(|| {
                    feedback::include_system_box(
                        self.settings.include_system_info,
                        cx.listener(|app, on: &bool, _, cx| {
                            app.settings.include_system_info = *on;
                            cx.notify();
                        }),
                    )
                });
                self.feedback.render_reports(
                    kind,
                    include_system,
                    &running,
                    &self.feedback_page.descriptions,
                    on_refresh,
                    Self::feedback_clicks(kind, cx),
                )
            }
        };
        page.child(
            div()
                .id("feedback-page")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(widgets::tab_content().pr(px(12.0)).child(content)),
        )
        .into_any_element()
    }
}

#[cfg(test)]
pub(super) fn session(
    id: &str,
    title: &str,
    score: Option<u8>,
    scorable: bool,
    bug_reported: bool,
) -> crate::api::models::RecentSession {
    crate::api::models::RecentSession {
        session_id: id.into(),
        script_id: format!("script-{title}"),
        title: title.into(),
        url: title.to_lowercase(),
        revision: 4,
        started_at: "2026-11-21T09:12:40.000+00:00".into(),
        ended_at: Some("2026-11-21T10:02:11.000+00:00".into()),
        score,
        scorable,
        bug_reported,
        feature_requested: false,
        bug_answered: false,
        feature_answered: false,
    }
}

#[cfg(test)]
fn fake_sessions(app: &mut LoaderApp, tab: FeedbackTab) {
    app.page = Page::Feedback(tab);
    app.feedback.finish(
        Ok(vec![
            session("a", "Firemaking", Some(8), true, false),
            session("b", "Farming", None, true, false),
            session("c", "Fishing", None, false, true),
        ]),
        Instant::now(),
    );
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![
        ("feedback", |app| {
            app.page = Page::Feedback(FeedbackTab::Bugs)
        }),
        ("feedback-bugs", |app| {
            fake_sessions(app, FeedbackTab::Bugs);
            let draft = app.feedback.draft(ReportKind::Bug, "c");
            draft.description = "It stood still after the last log was burnt.".into();
            app.settings.include_system_info = true;
        }),
        ("feedback-answered", |app| {
            app.page = Page::Feedback(FeedbackTab::Bugs);
            let mut answered = session("c", "Fishing", None, false, true);
            answered.bug_answered = true;
            app.feedback.finish(Ok(vec![answered]), Instant::now());
        }),
        ("feedback-requests", |app| {
            fake_sessions(app, FeedbackTab::Features);
            let draft = app.feedback.draft(ReportKind::Feature, "a");
            draft.target = crate::api::models::ReportTarget::Sdk;
            draft.description = "A helper that walks around closed doors.".into();
            let client = app.feedback.draft(ReportKind::Feature, feedback::CLIENT);
            client.description = "A button that reloads the agent.".into();
        }),
        ("feedback-ratings", |app| {
            fake_sessions(app, FeedbackTab::Ratings);
            app.feedback.scored("a", Ok(8));
            app.feedback.rating("b").pending = Some(6);
        }),
        ("feedback-sending", |app| {
            fake_sessions(app, FeedbackTab::Bugs);
            let draft = app.feedback.draft(ReportKind::Bug, "c");
            draft.sending = true;
            draft.description = "Crashed on the second wave.".into();
            app.feedback.draft(ReportKind::Bug, "a").message =
                Some(Err("The server is unreachable.".into()));
        }),
    ]
}
