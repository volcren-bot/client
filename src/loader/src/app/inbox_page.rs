use super::*;

use gpui_kit::Entity;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;

use crate::api::models::{Message, MessageReply, Messages, MessagesRead};
use crate::ui::{theme, widgets};

const POLL_EVERY: Duration = Duration::from_secs(5 * 60);
const REPORTS_READ_AFTER: Duration = Duration::from_secs(15);
const MAX_REPLY_CHARS: usize = 4000;
const REPLY_ROWS: (usize, usize) = (2, 10);

#[derive(Default)]
pub(super) struct Inbox {
    messages: Vec<Message>,
    unread: u32,
    unread_reports: u32,
    fresh: HashSet<i64>,
    loaded: bool,
    loading: bool,
    marking: bool,
    mark_failed: bool,
    error: Option<String>,
    next_fetch: Option<Instant>,
    fetch: u64,
    replies: HashMap<i64, Entity<TextareaState>>,
    sending: Option<i64>,
    reply_error: Option<(i64, String)>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Arrivals {
    titles: Vec<String>,
    answered: Vec<String>,
    credited: bool,
    reports: bool,
}

impl Inbox {
    pub(super) fn after(previous: &Self) -> Self {
        Self {
            fetch: previous.fetch + 1,
            ..Self::default()
        }
    }

    pub(super) fn unread(&self) -> u32 {
        self.unread
    }

    fn due(&self, now: Instant) -> bool {
        !self.loading && self.next_fetch.is_none_or(|at| now >= at)
    }

    fn received(&mut self, list: Messages) -> Arrivals {
        let unread: Vec<&Message> = list
            .messages
            .iter()
            .filter(|m| m.read_at.is_none())
            .collect();
        let (answered, sent): (Vec<&Message>, Vec<&Message>) = unread
            .iter()
            .copied()
            .filter(|m| self.loaded && !self.fresh.contains(&m.activity))
            .partition(|m| m.answered());
        let arrivals = Arrivals {
            titles: sent.iter().map(|m| m.title.clone()).collect(),
            answered: answered.iter().map(|m| m.title.clone()).collect(),
            credited: sent.iter().any(|m| m.microcredits > 0),
            reports: self.loaded && list.unread_reports > self.unread_reports,
        };
        self.fresh.extend(unread.iter().map(|m| m.activity));
        self.replies
            .retain(|id, _| list.messages.iter().any(|m| m.id == *id && m.open()));
        self.unread = list.unread;
        self.unread_reports = list.unread_reports;
        self.messages = list.messages;
        self.loaded = true;
        self.mark_failed = false;
        self.error = None;
        arrivals
    }

    fn reports_opened(&mut self, now: Instant) {
        self.next_fetch = Some(now + REPORTS_READ_AFTER);
    }

    fn to_mark(&self) -> Option<i64> {
        if self.marking || self.mark_failed || self.unread == 0 {
            return None;
        }
        self.messages.first().map(|m| m.activity)
    }

    fn replied(&mut self, message: i64, result: Result<(), ApiError>) {
        self.sending = None;
        match result {
            Ok(()) => {
                self.replies.remove(&message);
                self.reply_error = None;
                self.next_fetch = None;
            }
            Err(error) => self.reply_error = Some((message, error.to_string())),
        }
    }

    fn marked(&mut self, result: Result<MessagesRead, ApiError>) {
        self.marking = false;
        match result {
            Ok(read) => self.unread = self.unread.saturating_sub(read.read),
            Err(error) => {
                self.mark_failed = true;
                self.error = Some(format!("Couldn't mark your messages read: {error}"));
            }
        }
    }
}

impl LoaderApp {
    pub(super) fn poll_inbox(&mut self) {
        if self.auth.me().is_none() {
            return;
        }
        let now = Instant::now();
        if self.inbox.due(now) {
            self.inbox.loading = true;
            self.inbox.next_fetch = Some(now + POLL_EVERY);
            let fetch = self.inbox.fetch;
            self.api_job(move |api| Event::Messages {
                fetch,
                result: api.messages(),
            });
        }
        if let Some(at) = self.inbox.next_fetch {
            self.wake.wake_after(at.saturating_duration_since(now));
        }
    }

    pub(super) fn messages_loaded(&mut self, fetch: u64, result: Result<Messages, ApiError>) {
        if fetch != self.inbox.fetch {
            return;
        }
        self.inbox.loading = false;
        match result {
            Ok(list) => {
                let arrivals = self.inbox.received(list);
                for title in &arrivals.titles {
                    self.info(format!(
                        "New message from the VOLCREN team: {title}. Open inbox/ to read it."
                    ));
                }
                for title in &arrivals.answered {
                    self.info(format!(
                        "The VOLCREN team replied to {title}. Open inbox/ to read it."
                    ));
                }
                if arrivals.reports {
                    self.info(
                        "Something new on your reports. Click the reports badge to read it on the website.",
                    );
                }
                if arrivals.credited {
                    self.api_job(|api| Event::Me(api.me()));
                }
            }
            Err(ApiError::Unauthorized | ApiError::SignedOut(_)) => {}
            Err(error) => self.inbox.error = Some(format!("Couldn't load your messages: {error}")),
        }
    }

    pub(super) fn messages_read(&mut self, fetch: u64, result: Result<MessagesRead, ApiError>) {
        if fetch == self.inbox.fetch {
            self.inbox.marked(result);
        }
    }

    pub(super) fn message_replied(
        &mut self,
        fetch: u64,
        message: i64,
        result: Result<(), ApiError>,
    ) {
        if fetch == self.inbox.fetch {
            self.inbox.replied(message, result);
            self.poll_inbox();
        }
    }

    fn send_reply(&mut self, message: i64, cx: &App) {
        let Some(input) = self.inbox.replies.get(&message) else {
            return;
        };
        let body = input.read(cx).value().trim().to_owned();
        if body.is_empty() || self.inbox.sending.is_some() {
            return;
        }
        self.inbox.sending = Some(message);
        self.inbox.reply_error = None;
        let fetch = self.inbox.fetch;
        self.api_job(move |api| Event::MessageReplied {
            fetch,
            message,
            result: api.reply_message(message, &body),
        });
    }

    fn reply_input(
        &mut self,
        message: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some(input) = self.inbox.replies.get(&message) {
            return input.clone();
        }
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(REPLY_ROWS.0, REPLY_ROWS.1)
                .placeholder("Reply to the VOLCREN team")
        });
        cx.subscribe_in(
            &input,
            window,
            |_, input, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let text = input.read(cx).value().to_string();
                if text.chars().count() > MAX_REPLY_CHARS {
                    let limited: String = text.chars().take(MAX_REPLY_CHARS).collect();
                    input.update(cx, |state, cx| state.set_value(limited, window, cx));
                }
                cx.notify();
            },
        )
        .detach();
        self.inbox.replies.insert(message, input.clone());
        input
    }

    pub(super) fn render_inbox_badge(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let unread = self.inbox.unread;
        (unread > 0).then(|| {
            let noun = if unread == 1 { "message" } else { "messages" };
            badge("topbar-inbox", ICON_INBOX, format!("{unread} new {noun}"))
                .on_click(on_click(cx, |app| app.go(Page::Inbox, None)))
        })
    }

    pub(super) fn render_reports_badge(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let unread = self.inbox.unread_reports;
        (unread > 0 && !self.api.config().site_url.is_empty()).then(|| {
            let noun = if unread == 1 { "report" } else { "reports" };
            badge("topbar-reports", ICON_REPORTS, format!("{unread} {noun}")).on_click(on_click(
                cx,
                |app| {
                    open_site(&app.api.config().site_url, "/reports/unread");
                    app.inbox.reports_opened(Instant::now());
                },
            ))
        })
    }

    pub(super) fn render_inbox(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(up_to) = self.inbox.to_mark() {
            self.inbox.marking = true;
            let fetch = self.inbox.fetch;
            self.api_job(move |api| Event::MessagesRead {
                fetch,
                result: api.read_messages(up_to),
            });
        }
        let open: Vec<i64> = self
            .inbox
            .messages
            .iter()
            .filter(|m| m.open())
            .map(|m| m.id)
            .collect();
        for id in open {
            self.reply_input(id, window, cx);
        }
        let inbox = &self.inbox;
        let status = if let Some(error) = &inbox.error {
            Some(widgets::error(error.clone()))
        } else if !inbox.loaded {
            Some(widgets::weak("Loading…"))
        } else if inbox.messages.is_empty() {
            Some(widgets::weak("No messages yet."))
        } else {
            None
        };
        let cards: Vec<Div> = inbox
            .messages
            .iter()
            .map(|message| {
                let card = message_card(message, inbox.fresh.contains(&message.activity));
                let Some(input) = inbox.replies.get(&message.id) else {
                    return card;
                };
                let id = message.id;
                let sending = inbox.sending == Some(id);
                let can_send = inbox.sending.is_none() && !input.read(cx).value().trim().is_empty();
                let error = inbox
                    .reply_error
                    .as_ref()
                    .filter(|(failed, _)| *failed == id)
                    .map(|(_, error)| widgets::error(format!("Couldn't send the reply: {error}")));
                card.child(Textarea::new(input).small().w_full().disabled(sending))
                    .child(
                        widgets::button(
                            ("inbox-reply", id as usize),
                            if sending { "Sending…" } else { "Reply" },
                            can_send,
                            cx.listener(move |app, _: &ClickEvent, _, cx| {
                                app.send_reply(id, cx);
                                cx.notify();
                            }),
                        )
                        .self_start(),
                    )
                    .children(error)
            })
            .collect();
        div()
            .id("inbox-page")
            .size_full()
            .min_h_0()
            .overflow_y_scrollbar()
            .child(
                widgets::tab_content()
                    .pr(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(theme::ITEM_GAP)
                    .child(widgets::heading("Inbox"))
                    .child(widgets::weak(
                        "Messages from the VOLCREN team. The website shows the same inbox.",
                    ))
                    .children(status)
                    .children(cards),
            )
            .into_any_element()
    }
}

fn badge(id: &'static str, icon: &'static str, label: String) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(theme::interact_height())
        .px(theme::BUTTON_PADDING)
        .whitespace_nowrap()
        .cursor_pointer()
        .bg(theme::YELLOW)
        .text_color(theme::BG_DARK)
        .font_weight(FontWeight::BOLD)
        .hover(|style| style.bg(theme::alpha(theme::YELLOW, 0.8)))
        .child(development::icon_label(icon, label))
}

fn message_card(message: &Message, fresh: bool) -> Div {
    widgets::card()
        .w_full()
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
        .border_1()
        .border_color(if fresh { theme::YELLOW } else { theme::BORDER })
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::ITEM_GAP)
                .when(fresh, |this| {
                    this.child(
                        div()
                            .flex_none()
                            .px(px(4.0))
                            .bg(theme::YELLOW)
                            .text_color(theme::BG_DARK)
                            .text_size(theme::small())
                            .font_weight(FontWeight::BOLD)
                            .child("NEW"),
                    )
                })
                .child(widgets::strong(message.title.clone()).flex_1())
                .child(widgets::weak(crate::feedback::short_time(&message.created_at)).flex_none()),
        )
        .child(div().child(message.body.clone()))
        .children(message.replies.iter().map(reply_card))
        .when(
            message.conversation && message.closed_at.is_some(),
            |this| this.child(widgets::weak("This conversation is closed.")),
        )
        .when(message.microcredits > 0, |this| {
            this.child(
                div()
                    .text_color(theme::GREEN)
                    .font_weight(FontWeight::BOLD)
                    .child(format!(
                        "+{} added to your balance",
                        crate::api::models::credits_label(message.microcredits as f64)
                    )),
            )
        })
}

fn reply_card(reply: &MessageReply) -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
        .p(theme::ITEM_GAP)
        .border_1()
        .border_color(if reply.from_team {
            theme::BORDER
        } else {
            theme::BLUE
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::ITEM_GAP)
                .child(
                    widgets::strong(if reply.from_team {
                        "VOLCREN team"
                    } else {
                        "You"
                    })
                    .flex_1(),
                )
                .child(widgets::weak(crate::feedback::short_time(&reply.created_at)).flex_none()),
        )
        .child(div().child(reply.body.clone()))
}

#[cfg(test)]
fn message(id: i64, title: &str, microcredits: i64, read: bool) -> Message {
    Message {
        id,
        title: title.into(),
        body: format!("{title} body.\nSecond line."),
        microcredits,
        created_at: "2026-12-12T09:30:00.000+00:00".into(),
        read_at: read.then(|| "2026-12-12T10:00:00.000+00:00".into()),
        conversation: false,
        closed_at: None,
        activity: id,
        replies: Vec::new(),
    }
}

#[cfg(test)]
fn conversation(id: i64, activity: i64, replies: &[(bool, &str)], read: bool) -> Message {
    Message {
        conversation: true,
        activity,
        replies: replies
            .iter()
            .map(|&(from_team, body)| MessageReply {
                from_team,
                body: body.into(),
                created_at: "2026-12-12T11:00:00.000+00:00".into(),
            })
            .collect(),
        ..message(id, "How is it going?", 0, read)
    }
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![
        ("inbox-empty", |app| {
            app.page = Page::Inbox;
            app.inbox.received(Messages::default());
        }),
        ("inbox", |app| {
            app.page = Page::Inbox;
            app.inbox.received(Messages {
                messages: vec![
                    conversation(
                        4,
                        9,
                        &[
                            (false, "Running fine, thanks."),
                            (true, "Glad to hear it. Anything missing?"),
                        ],
                        false,
                    ),
                    message(3, "Sorry for the outage", 5_000_000, false),
                    Message {
                        closed_at: Some("2026-12-12T12:00:00.000+00:00".into()),
                        ..conversation(1, 1, &[(false, "All good.")], true)
                    },
                    message(2, "Welcome to VOLCREN", 0, true),
                ],
                unread: 2,
                unread_reports: 2,
            });
            app.inbox.marking = true;
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(messages: Vec<Message>) -> Messages {
        let unread = messages.iter().filter(|m| m.read_at.is_none()).count() as u32;
        Messages {
            messages,
            unread,
            unread_reports: 0,
        }
    }

    #[test]
    fn the_first_fetch_announces_nothing() {
        let mut inbox = Inbox::default();
        let arrivals = inbox.received(list(vec![message(1, "Hi", 1, false)]));
        assert_eq!(arrivals, Arrivals::default());
        assert_eq!(inbox.unread, 1);
    }

    #[test]
    fn a_later_fetch_announces_only_new_unread_messages() {
        let mut inbox = Inbox::default();
        inbox.received(list(vec![message(1, "Old", 0, false)]));
        let arrivals = inbox.received(list(vec![
            message(3, "Gift", 2_000_000, false),
            message(2, "Read elsewhere", 0, true),
            message(1, "Old", 0, false),
        ]));
        assert_eq!(arrivals.titles, ["Gift"]);
        assert!(arrivals.credited);
    }

    #[test]
    fn only_a_rise_in_unread_reports_after_the_first_fetch_is_announced() {
        let mut inbox = Inbox::default();
        let mut fetch = |unread_reports| {
            let arrivals = inbox.received(Messages {
                unread_reports,
                ..Messages::default()
            });
            (arrivals.reports, inbox.unread_reports)
        };
        assert_eq!(fetch(1), (false, 1));
        assert_eq!(fetch(1), (false, 1));
        assert_eq!(fetch(2), (true, 2));
        assert_eq!(fetch(0), (false, 0));
    }

    #[test]
    fn opening_the_reports_checks_again_soon() {
        let now = Instant::now();
        let mut inbox = Inbox {
            next_fetch: Some(now + POLL_EVERY),
            ..Inbox::default()
        };
        inbox.reports_opened(now);
        assert!(!inbox.due(now));
        assert!(inbox.due(now + REPORTS_READ_AFTER));
    }

    #[test]
    fn a_team_answer_to_a_read_conversation_is_announced_as_a_reply() {
        let mut inbox = Inbox::default();
        inbox.received(list(vec![conversation(1, 1, &[], false)]));
        let arrivals = inbox.received(list(vec![conversation(
            1,
            5,
            &[(false, "Hi"), (true, "Hello")],
            false,
        )]));
        assert_eq!(arrivals.answered, ["How is it going?"]);
        assert!(arrivals.titles.is_empty());
        assert!(inbox.fresh.contains(&5));
    }

    #[test]
    fn reading_marks_up_to_the_newest_activity_shown() {
        let mut inbox = Inbox::default();
        inbox.received(list(vec![
            conversation(2, 7, &[(true, "Hello")], false),
            message(3, "B", 0, false),
        ]));
        assert_eq!(inbox.to_mark(), Some(7));
    }

    #[test]
    fn a_sent_reply_fetches_again_and_a_failed_one_keeps_its_error() {
        let mut inbox = Inbox {
            sending: Some(2),
            next_fetch: Some(Instant::now() + POLL_EVERY),
            ..Inbox::default()
        };
        inbox.replied(
            2,
            Err(ApiError::Refused("This conversation is closed.".into())),
        );
        assert_eq!(inbox.sending, None);
        assert!(inbox.reply_error.as_ref().is_some_and(|(id, _)| *id == 2));
        assert!(!inbox.due(Instant::now()));
        inbox.replied(2, Ok(()));
        assert_eq!(inbox.reply_error, None);
        assert!(inbox.due(Instant::now()));
    }

    #[test]
    fn reading_marks_up_to_the_newest_shown_once() {
        let mut inbox = Inbox::default();
        inbox.received(list(vec![
            message(5, "B", 0, false),
            message(4, "A", 0, false),
        ]));
        assert_eq!(inbox.to_mark(), Some(5));
        inbox.marking = true;
        assert_eq!(inbox.to_mark(), None);
        inbox.marked(Ok(MessagesRead { read: 2 }));
        assert_eq!(inbox.unread, 0);
        assert_eq!(inbox.to_mark(), None);
        assert!(inbox.fresh.contains(&5));
    }

    #[test]
    fn a_failed_read_waits_for_the_next_fetch() {
        let mut inbox = Inbox::default();
        inbox.received(list(vec![message(1, "A", 0, false)]));
        inbox.marking = true;
        inbox.marked(Err(ApiError::Unauthorized));
        assert_eq!(inbox.to_mark(), None);
        inbox.received(list(vec![message(1, "A", 0, false)]));
        assert_eq!(inbox.to_mark(), Some(1));
    }

    #[test]
    fn a_poll_is_due_until_one_is_in_flight() {
        let now = Instant::now();
        let mut inbox = Inbox::default();
        assert!(inbox.due(now));
        inbox.loading = true;
        assert!(!inbox.due(now));
        inbox.loading = false;
        inbox.next_fetch = Some(now + POLL_EVERY);
        assert!(!inbox.due(now));
        assert!(inbox.due(now + POLL_EVERY));
    }
}
