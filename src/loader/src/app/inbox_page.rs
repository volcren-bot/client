use super::*;

use gpui_kit::component::scroll::ScrollableElement;

use crate::api::models::{Message, Messages, MessagesRead};
use crate::ui::{theme, widgets};

const POLL_EVERY: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub(super) struct Inbox {
    messages: Vec<Message>,
    unread: u32,
    fresh: HashSet<i64>,
    loaded: bool,
    loading: bool,
    marking: bool,
    mark_failed: bool,
    error: Option<String>,
    next_fetch: Option<Instant>,
    fetch: u64,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Arrivals {
    titles: Vec<String>,
    credited: bool,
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
        let new: Vec<&&Message> = unread
            .iter()
            .filter(|m| self.loaded && !self.fresh.contains(&m.id))
            .collect();
        let arrivals = Arrivals {
            titles: new.iter().map(|m| m.title.clone()).collect(),
            credited: new.iter().any(|m| m.microcredits > 0),
        };
        self.fresh.extend(unread.iter().map(|m| m.id));
        self.unread = list.unread;
        self.messages = list.messages;
        self.loaded = true;
        self.mark_failed = false;
        self.error = None;
        arrivals
    }

    fn to_mark(&self) -> Option<i64> {
        if self.marking || self.mark_failed || self.unread == 0 {
            return None;
        }
        self.messages.first().map(|m| m.id)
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

    pub(super) fn render_inbox_badge(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let unread = self.inbox.unread;
        (unread > 0).then(|| {
            let noun = if unread == 1 { "message" } else { "messages" };
            div()
                .id("topbar-inbox")
                .flex()
                .flex_none()
                .items_center()
                .h(theme::INTERACT_HEIGHT)
                .px(theme::BUTTON_PADDING)
                .whitespace_nowrap()
                .cursor_pointer()
                .bg(theme::YELLOW)
                .text_color(theme::BG_DARK)
                .font_weight(FontWeight::BOLD)
                .hover(|style| style.bg(theme::alpha(theme::YELLOW, 0.8)))
                .child(development::icon_label(
                    ICON_INBOX,
                    format!("{unread} new {noun}"),
                ))
                .on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                    app.go(Page::Inbox, None);
                    cx.notify();
                }))
        })
    }

    pub(super) fn render_inbox(&mut self) -> AnyElement {
        if let Some(up_to) = self.inbox.to_mark() {
            self.inbox.marking = true;
            let fetch = self.inbox.fetch;
            self.api_job(move |api| Event::MessagesRead {
                fetch,
                result: api.read_messages(up_to),
            });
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
        let cards = inbox
            .messages
            .iter()
            .map(|message| message_card(message, inbox.fresh.contains(&message.id)));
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
                            .text_size(theme::SMALL)
                            .font_weight(FontWeight::BOLD)
                            .child("NEW"),
                    )
                })
                .child(widgets::strong(message.title.clone()).flex_1())
                .child(widgets::weak(crate::feedback::short_time(&message.created_at)).flex_none()),
        )
        .child(div().child(message.body.clone()))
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

#[cfg(test)]
fn message(id: i64, title: &str, microcredits: i64, read: bool) -> Message {
    Message {
        id,
        title: title.into(),
        body: format!("{title} body.\nSecond line."),
        microcredits,
        created_at: "2026-12-12T09:30:00.000+00:00".into(),
        read_at: read.then(|| "2026-12-12T10:00:00.000+00:00".into()),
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
                    message(3, "Sorry for the outage", 5_000_000, false),
                    message(2, "Welcome to VOLCREN", 0, true),
                ],
                unread: 1,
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
        Messages { messages, unread }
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
