use super::*;

use crate::ui::{theme, widgets};
use gpui_kit::ScrollEvent;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;

const SIDEBAR_SLIDE: Duration = Duration::from_millis(200);
const SIDEBAR_INSET: Pixels = px(8.0);
pub(super) const SIDEBAR_PADDING: Pixels = px(6.0);
const LOGO_SIZE: Pixels = px(32.0);

pub(super) type Pick = (Page, Option<u64>);

pub(super) struct Node {
    pub(super) pick: Option<Pick>,
    label: String,
    color: Option<Rgba>,
    dim: bool,
    folds: bool,
    pub(super) script: Option<String>,
    list: Option<script_list::View>,
    pages: Option<f32>,
    pub(super) children: Vec<Node>,
}

impl Node {
    fn new(pick: Pick, label: impl Into<String>) -> Self {
        Self::inert(label).with_pick(Some(pick))
    }

    fn inert(label: impl Into<String>) -> Self {
        Self {
            pick: None,
            label: label.into(),
            color: None,
            dim: false,
            folds: false,
            script: None,
            list: None,
            pages: None,
            children: Vec::new(),
        }
    }

    fn page(pick: Pick, label: &str) -> Self {
        Self::new(pick, format!("{label}/"))
    }

    fn arrow(icon: &str, pages: f32) -> Self {
        Self {
            dim: true,
            pages: Some(pages),
            ..Self::inert(icon)
        }
    }

    fn with_pick(mut self, pick: Option<Pick>) -> Self {
        self.pick = pick;
        self
    }

    fn name(&self) -> &str {
        self.label
            .split_once(' ')
            .map_or(self.label.as_str(), |(_, name)| name)
    }

    fn contains(&self, pick: Pick) -> bool {
        self.pick == Some(pick) || self.children.iter().any(|child| child.contains(pick))
    }

    fn is_open(&self, current: Pick) -> bool {
        !self.folds || self.contains(current)
    }

    fn rows(&self, current: Pick) -> usize {
        let children = self.children.iter().filter(|_| self.is_open(current));
        1 + children.map(|child| child.rows(current)).sum::<usize>()
    }
}

struct Row {
    guide: String,
    node: Node,
    selected: bool,
}

fn flatten(nodes: Vec<Node>, guide: &str, current: Pick, rows: &mut Vec<Row>) {
    let count = nodes.len();
    for (i, mut node) in nodes.into_iter().enumerate() {
        let last = i + 1 == count;
        let open = node.is_open(current);
        let children = std::mem::take(&mut node.children);
        let selected =
            node.pick == Some(current) && !children.iter().any(|child| child.contains(current));
        rows.push(Row {
            guide: format!("{guide}{}", if last { "└╴" } else { "├╴" }),
            node,
            selected,
        });
        if open {
            flatten(
                children,
                &format!("{guide}{}", if last { "  " } else { "│ " }),
                current,
                rows,
            );
        }
    }
}

fn filter(nodes: Vec<Node>, query: &str) -> Vec<Node> {
    nodes
        .into_iter()
        .filter_map(|mut node| {
            node.children = filter(std::mem::take(&mut node.children), query);
            if !node.children.is_empty() {
                node.folds = false;
                return Some(node);
            }
            let matches = node.script.is_some() || node.name().to_lowercase().contains(query);
            matches.then_some(node)
        })
        .collect()
}

pub(super) struct Chrome {
    pub(super) focus: FocusHandle,
    drawer: widgets::Slide,
    queue_drawer: widgets::Slide,
    logo: Arc<gpui_kit::Image>,
    pub(super) script_list: script_list::ScriptList,
}

impl Chrome {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle(),
            drawer: widgets::Slide::new(SIDEBAR_SLIDE),
            queue_drawer: widgets::Slide::new(SIDEBAR_SLIDE),
            logo: Arc::new(gpui_kit::Image::from_bytes(
                gpui_kit::ImageFormat::Svg,
                include_bytes!("../../assets/volcren.svg").to_vec(),
            )),
            script_list: Default::default(),
        }
    }
}

impl LoaderApp {
    fn account_children(&self) -> Vec<Node> {
        crate::script::read(&self.accounts)
            .names()
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                Node::new(
                    (Page::Account(index, AccountTab::House), None),
                    format!("{name}/"),
                )
            })
            .collect()
    }
}

pub(super) fn sidebar_pick(page: Page, active_run: Option<u64>) -> Pick {
    match page {
        Page::Run(_) => (page, active_run),
        Page::Account(index, _) => (Page::Account(index, AccountTab::House), None),
        _ => (page, None),
    }
}

pub(super) fn sidebar_frame() -> Div {
    div()
        .size_full()
        .bg(theme::BG_DARK)
        .pl(SIDEBAR_INSET)
        .py(SIDEBAR_PADDING)
}

pub(super) fn sidebar_heading(title: &'static str) -> Div {
    div()
        .pt(px(4.0))
        .pb(px(2.0))
        .text_size(theme::small())
        .font_weight(FontWeight::BOLD)
        .text_color(theme::PURPLE)
        .child(title)
}

pub(super) fn sidebar_root(id: impl Into<ElementId>, label: String) -> Stateful<Div> {
    div()
        .id(id)
        .font_family(theme::MONO)
        .text_size(theme::sidebar_text())
        .text_color(theme::YELLOW)
        .child(label)
}

pub(super) fn sidebar_row(
    id: impl Into<ElementId>,
    selected: bool,
    dim: bool,
    guide: String,
    label: (String, Option<Rgba>),
) -> Stateful<Div> {
    let text = if selected {
        theme::BLUE
    } else if dim {
        theme::COMMENT
    } else {
        theme::FG_DARK
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .h(theme::interact_height())
        .px(px(8.0))
        .font_family(theme::MONO)
        .text_size(theme::sidebar_text())
        .text_color(text)
        .cursor_pointer()
        .when(selected, |this| this.bg(theme::BG_HL))
        .when(!selected, |this| {
            this.hover(|style| {
                let style = style.bg(theme::BG_HL);
                if dim {
                    style
                } else {
                    style.text_color(theme::FG)
                }
            })
        })
        .child(
            div()
                .flex()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(div().flex_none().text_color(theme::COMMENT).child(guide))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .when_some(label.1, |this, color| this.text_color(color))
                        .child(label.0),
                ),
        )
}

impl LoaderApp {
    pub fn open_window(cx: &mut App, storage: Storage, instance: update::Instance) {
        let ui_font = storage.get(UI_FONT_KEY).unwrap_or_default();
        theme::install(cx, ui_font);
        let (wake, wakes) = Wake::channel();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(900.0), px(640.0)), cx)),
            window_min_size: Some(size(px(520.0), px(300.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("Volcren".into()),
                ..Default::default()
            }),
            app_id: Some(crate::APP_ID.to_owned()),
            window_decorations: Some(WindowDecorations::Server),
            ..Default::default()
        };
        let window = gpui_kit::open_window(options, cx, move |window, cx| {
            let gpu = window.gpu_specs().map(|gpu| {
                format!(
                    "{} ({}, {})",
                    gpu.device_name, gpu.driver_name, gpu.driver_info
                )
            });
            cx.new(|cx| {
                let mut app = Self::new(
                    storage,
                    Config::from_env(),
                    instance,
                    wake,
                    gpu,
                    Chrome::new(cx),
                );
                window.focus(&app.chrome.focus, cx);
                app.start();
                app.drive(wakes, cx);
                cx.on_app_quit(|app, _| {
                    app.on_exit();
                    async {}
                })
                .detach();
                app
            })
        });
        cx.spawn(async move |_| {
            window.await.expect("the window opens");
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    }

    fn drive(&mut self, wakes: async_channel::Receiver<Option<Duration>>, cx: &mut Context<Self>) {
        cx.spawn(async move |app, cx| {
            let mut due: Option<Instant> = None;
            loop {
                let wait = due.map(|at| at.saturating_duration_since(Instant::now()));
                let first = match wait {
                    None => match wakes.recv().await {
                        Ok(message) => Some(message),
                        Err(_) => return,
                    },
                    Some(wait) => {
                        let timer = cx.background_executor().timer(wait);
                        let message = std::pin::pin!(wakes.recv());
                        match futures::future::select(message, timer).await {
                            futures::future::Either::Left((Ok(message), _)) => Some(message),
                            futures::future::Either::Left((Err(_), _)) => return,
                            futures::future::Either::Right(_) => None,
                        }
                    }
                };
                let mut now = first.is_none();
                for message in first
                    .into_iter()
                    .chain(std::iter::from_fn(|| wakes.try_recv().ok()))
                {
                    match message {
                        None => now = true,
                        Some(delay) => {
                            let at = Instant::now() + delay;
                            due = Some(due.map_or(at, |due| due.min(at)));
                        }
                    }
                }
                if due.is_some_and(|at| at <= Instant::now()) {
                    now = true;
                }
                if now {
                    due = None;
                    if app
                        .update(cx, |app, cx| {
                            app.work();
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }
        })
        .detach();
    }

    fn pick_page(
        pick: Pick,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |app: &mut Self, _: &ClickEvent, _, cx| {
            app.go(pick.0, pick.1);
            cx.notify();
        })
    }

    pub(super) fn show_script(
        id: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |app: &mut Self, _: &ClickEvent, _, cx| {
            app.open_script = Some(id.clone());
            app.go(Page::Script, None);
            cx.notify();
        })
    }

    pub(super) fn left_sidebar_nodes(&self, query: &str) -> Vec<Node> {
        let unsupported = !self.client_supported();
        let mut accounts = Node::new((Page::Accounts, None), "\u{f007} accounts/");
        accounts.folds = true;
        accounts.children = self.account_children();
        let queue_page = self
            .selected_client()
            .filter(|_| !unsupported)
            .map(Page::Queue)
            .filter(|&page| self.page_shown(page));
        let mut queue = Node::inert(format!("{ICON_QUEUE} queue/"))
            .with_pick(queue_page.map(|page| (page, None)));
        queue.dim = queue.pick.is_none();
        let tab_node = |tab: SettingsTab, icon: &str, name: &str| {
            Node::new(
                (Page::Settings(tab), None),
                format!("{icon} {}/", name.to_lowercase()),
            )
        };
        let mut settings = Node::new(
            (Page::Settings(SettingsTab::System), None),
            format!("{ICON_SETTINGS} settings/"),
        );
        settings.folds = true;
        settings.children = self
            .settings_tabs()
            .map(|&(tab, icon, name)| {
                let mut node = tab_node(tab, icon, name);
                if let SettingsTab::Network(_) = tab {
                    node.children = settings_page::NETWORK_TABS
                        .iter()
                        .map(|&(sub, icon, name)| tab_node(SettingsTab::Network(sub), icon, name))
                        .collect();
                }
                node
            })
            .collect();
        let mut feedback = Node::new(
            (Page::Feedback(FeedbackTab::Bugs), None),
            "\u{f075} feedback/",
        );
        feedback.folds = true;
        feedback.children = feedback_page::FEEDBACK_TABS
            .iter()
            .map(|&(tab, icon, name)| {
                Node::new(
                    (Page::Feedback(tab), None),
                    format!("{icon} {}/", name.to_lowercase()),
                )
            })
            .collect();
        let unread = self.inbox.unread();
        let mut inbox = Node::new(
            (Page::Inbox, None),
            if unread == 0 {
                format!("{ICON_INBOX} inbox/")
            } else {
                format!("{ICON_INBOX} inbox/ ({unread})")
            },
        );
        inbox.color = (unread > 0).then_some(theme::YELLOW);
        let mut nodes = vec![
            accounts,
            inbox,
            Node::new((Page::Antiban, None), format!("{ICON_ANTIBAN} antiban/")),
            self.client_entry(),
            self.development_node(),
            feedback,
            Node::new((Page::History, None), format!("{ICON_HISTORY} history/")),
            queue,
            self.running_node(),
            settings,
        ];
        nodes.extend(Section::ALL.map(|section| self.section_node(section, query)));
        nodes.sort_by(|a, b| a.name().cmp(b.name()));
        if query.is_empty() {
            nodes
        } else {
            filter(nodes, query)
        }
    }

    fn section_node(&self, section: Section, query: &str) -> Node {
        let icon = match section {
            Section::Scripts => ICON_SCRIPTS,
            Section::Quests => ICON_QUESTS,
        };
        let unsupported = !self.client_supported();
        let mut node = Node::new(
            (Page::Store(section), None),
            format!("{icon} {}/", section.name()),
        );
        node.dim = unsupported;
        if query.is_empty() && section != self.store.section {
            return node;
        }
        let mut titles: Vec<(String, String)> = self
            .store
            .listed(section)
            .map(|script| (script.title.to_lowercase(), script.id.clone()))
            .filter(|(title, _)| title.contains(query))
            .collect();
        titles.sort();
        node.children = titles
            .into_iter()
            .map(|(title, id)| {
                let mut entry = Node::inert(sidebar_name(&title));
                entry.dim = unsupported;
                entry.script = Some(id);
                entry
            })
            .collect();
        if self.store.loading {
            let mut loading = Node::inert("Loading…");
            loading.dim = true;
            node.children.push(loading);
        }
        node
    }

    pub(super) fn fit_scripts(&mut self, nodes: &mut [Node], current: Pick, open: Option<&str>) {
        let rows: usize = nodes.iter().map(|node| node.rows(current)).sum();
        let mut sections: Vec<&mut Node> = nodes
            .iter_mut()
            .filter(|node| matches!(node.pick, Some((Page::Store(_), _))))
            .collect();
        let entries = || sections.iter().flat_map(|section| &section.children);
        let count = entries().count();
        let open = open.and_then(|id| {
            let entry = entries().position(|entry| entry.script.as_deref() == Some(id))?;
            Some((id, entry))
        });
        let view = self.chrome.script_list.view(rows - count, count, open);
        if view.limit() == 0 {
            return;
        }
        let shown = view.entries();
        let mut start = 0;
        for section in &mut sections {
            let end = start + section.children.len();
            let mut kept = Vec::new();
            if view.above() && (start..end).contains(&shown.start) {
                kept.push(Node::arrow(ICON_EXPAND, -1.0));
            }
            kept.extend(
                (start..)
                    .zip(section.children.drain(..))
                    .filter(|(entry, _)| shown.contains(entry))
                    .map(|(_, node)| node),
            );
            if view.below() && (start + 1..=end).contains(&shown.end) {
                kept.push(Node::arrow(ICON_COLLAPSE, 1.0));
            }
            for node in &mut kept {
                node.list = Some(view);
            }
            section.children = kept;
            start = end;
        }
    }

    fn scroll_scripts(&mut self, rows: f32, view: script_list::View, cx: &mut Context<Self>) {
        if self.chrome.script_list.scroll(rows, view) {
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn development_items(&self) -> [(&'static str, &'static str, Option<Pick>); 4] {
        let pid = self
            .selected_client()
            .filter(|&pid| self.client_loaded(pid));
        let tab = |tab: DevTab| pid.map(|pid| (Page::Development(pid, tab), None));
        let global = |page: Page| pid.map(|_| (page, None));
        [
            (ICON_EDITOR, "Editor", global(Page::Editor)),
            (ICON_INSPECTORS, "Inspectors", tab(DevTab::Inspectors)),
            (ICON_TERMINAL, "Terminal", global(Page::Terminal)),
            (ICON_TOOLS, "Tools", tab(DevTab::Tools)),
        ]
    }

    fn running_node(&self) -> Node {
        let label = format!("{ICON_RUNNING} running/");
        if !self.client_supported() {
            let mut node = Node::inert(label);
            node.dim = true;
            return node;
        }
        let Some(run) = self.selected_client().and_then(|pid| self.live_run_on(pid)) else {
            return Node::new((Page::Running, None), label);
        };
        let mut node = Node::new((Page::Run(RunPage::Overview), Some(run.id)), label);
        node.color = Some(run.state().color());
        node.folds = true;
        node.children = run
            .tabs()
            .into_iter()
            .map(|(tab, name)| Node::page((Page::Run(tab), Some(run.id)), &name.to_lowercase()))
            .collect();
        node
    }

    fn client_entry(&self) -> Node {
        Node::new((self.client_page(), None), format!("{ICON_CLIENT} client/"))
    }

    fn development_node(&self) -> Node {
        let items = self.development_items();
        let mut node =
            Node::inert(format!("{ICON_DEVELOPMENT} development/")).with_pick(items[0].2);
        node.dim = node.pick.is_none();
        node.folds = true;
        node.children = items
            .into_iter()
            .map(|(icon, name, pick)| {
                let mut child =
                    Node::inert(format!("{icon} {}/", name.to_lowercase())).with_pick(pick);
                child.dim = pick.is_none();
                child
            })
            .collect();
        node
    }

    fn render_tree(
        id: &'static str,
        nodes: Vec<Node>,
        (current, open): (Pick, Option<&str>),
        dimmed: Option<Pick>,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let mut rows = Vec::new();
        flatten(nodes, "", current, &mut rows);
        rows.into_iter()
            .enumerate()
            .map(
                |(
                    i,
                    Row {
                        guide,
                        node,
                        selected,
                    },
                )| {
                    let selected =
                        selected || node.script.is_some() && node.script.as_deref() == open;
                    let row =
                        sidebar_row((id, i), selected, node.dim, guide, (node.label, node.color))
                            .when_some(node.list, |row, view| {
                                row.relative().child(widgets::wheel_before_scroll_areas(
                                    cx.listener(move |app, event: &ScrollEvent, _, cx| {
                                        let height = theme::interact_height();
                                        let rows = event.delta.pixel_delta(height).y / height;
                                        app.scroll_scripts(-rows, view, cx);
                                    }),
                                ))
                            });
                    if let (Some(view), Some(pages)) = (node.list, node.pages) {
                        return row.on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                            app.scroll_scripts(pages * view.page(), view, cx);
                        }));
                    }
                    match (node.dim, node.script) {
                        (_, Some(script)) => row.on_click(Self::show_script(script, cx)),
                        (dim, None) => match if dim { dimmed } else { node.pick } {
                            Some(pick) => row.on_click(Self::pick_page(pick, cx)),
                            None => row.cursor_default(),
                        },
                    }
                },
            )
            .collect()
    }

    fn render_left_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.auth.me().is_some()
            && !self.store.loaded
            && !self.store.loading
            && self.store.error.is_none()
        {
            self.fetch_scripts();
        }
        let (search, _) = self.sidebar_search.get_or_insert_with(|| {
            let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
            let subscription = cx.subscribe(&search, |app, _, event: &InputEvent, cx| {
                if let InputEvent::Change = event {
                    app.chrome.script_list.reset();
                    cx.notify();
                }
            });
            (search, subscription)
        });
        let search = search.clone();
        let query = search.read(cx).value().to_lowercase();
        let open = self
            .open_script
            .clone()
            .filter(|_| self.page == Page::Script);
        let current = sidebar_pick(self.page, self.active_run);
        let mut nodes = self.left_sidebar_nodes(&query);
        self.fit_scripts(&mut nodes, current, open.as_deref());
        let rows = Self::render_tree(
            "left-sidebar-row",
            nodes,
            (current, open.as_deref()),
            Some((self.client_page(), None)),
            cx,
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::BG_DARK)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(widgets::measure(self.chrome.script_list.sidebar.clone()))
                    .child(
                        sidebar_frame()
                            .child(
                                div()
                                    .relative()
                                    .child(widgets::measure(self.chrome.script_list.header.clone()))
                                    .child(sidebar_heading("EXPLORER"))
                                    .child(self.render_sidebar_root()),
                            )
                            .children(rows)
                            .overflow_y_scrollbar()
                            .id("left-sidebar"),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .pl(SIDEBAR_INSET)
                    .pr(px(8.0))
                    .py(px(6.0))
                    .child(Input::new(&search).small()),
            )
    }

    fn render_sidebar_root(&self) -> Stateful<Div> {
        let site_url = self.api.config().site_url.clone();
        let link = !site_url.is_empty();
        sidebar_root("sidebar-root", "\u{f233} volcren/".into()).when(link, |this| {
            this.cursor_pointer()
                .hover(|style| style.text_color(theme::BLUE))
                .on_click(move |_, _, _| open_site(&site_url, ""))
        })
    }

    fn render_sidebar_handle(
        id: &'static str,
        open: f32,
        mirrored: bool,
        toggle: fn(&mut Self),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hovered_color = theme::FG;
        let color = if open > 0.5 {
            theme::FG
        } else {
            theme::FG_DARK
        };
        div()
            .id(id)
            .w(SIDEBAR_HANDLE_WIDTH_PX)
            .h_full()
            .flex_none()
            .bg(theme::BG_DARK)
            .cursor_pointer()
            .hover(|style| style.bg(theme::BG_HL))
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                toggle(app);
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let center = bounds.center();
                        let turn = if mirrored { 1.0 - open } else { open };
                        let (sin, cos) = (turn * std::f32::consts::PI).sin_cos();
                        let mut path = PathBuilder::stroke(px(2.0));
                        for (i, (x, y)) in [(-3.0f32, -7.0f32), (3.0, 0.0), (-3.0, 7.0)]
                            .into_iter()
                            .enumerate()
                        {
                            let point = point(
                                center.x + px(x * cos - y * sin),
                                center.y + px(x * sin + y * cos),
                            );
                            if i == 0 {
                                path.move_to(point);
                            } else {
                                path.line_to(point);
                            }
                        }
                        if let Ok(path) = path.build() {
                            let hovered = window.mouse_position();
                            let color = if bounds.contains(&hovered) {
                                hovered_color
                            } else {
                                color
                            };
                            window.paint_path(path, color);
                        }
                    },
                )
                .size_full(),
            )
    }

    fn render_client_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected_client();
        let choices = self
            .listed_clients()
            .into_iter()
            .map(|pid| {
                let app = cx.entity().downgrade();
                widgets::Choice::new(
                    format!("Client {pid}"),
                    selected == Some(pid),
                    move |_, cx| {
                        app.update(cx, |app, cx| {
                            app.select_client(pid);
                            cx.notify();
                        })
                        .ok();
                    },
                )
            })
            .collect();
        let text = selected.map_or("Client".to_owned(), |pid| format!("Client {pid}"));
        widgets::combo("topbar-clients", text, choices).into_any_element()
    }

    fn render_topbar(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let selected = self.selected_client();
        let clients = self.listed_clients();
        let tabs = clients
            .iter()
            .map(|&pid| {
                let color = match self.client_state(pid) {
                    nav::ClientState::Unloaded => theme::COMMENT,
                    nav::ClientState::Running => theme::GREEN,
                    nav::ClientState::Failed => theme::RED,
                    nav::ClientState::Idle => theme::FG,
                };
                let picked = selected == Some(pid);
                development::selectable(
                    ("topbar-client", pid as usize),
                    development::icon_label(ICON_CLIENT, format!("Client {pid}")),
                    picked,
                )
                .when(!picked, |this| this.text_color(color))
                .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                    app.select_client(pid);
                    cx.notify();
                }))
            })
            .collect::<Vec<_>>();
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(theme::ITEM_GAP)
            .px(px(8.0))
            .py(px(4.0))
            .border_b_1()
            .border_color(theme::BORDER)
            .bg(theme::BG_DARK)
            .when(clients.is_empty(), |this| {
                this.child(
                    development::selectable(
                        "topbar-no-client",
                        development::icon_label(ICON_CLIENT, "No client"),
                        true,
                    )
                    .on_click(Self::pick_page((Page::NoClient, None), cx)),
                )
            })
            .when(narrow && !clients.is_empty(), |this| {
                this.child(self.render_client_picker(cx))
            })
            .when(!narrow, |this| {
                this.child(div().flex().items_center().gap(px(2.0)).children(tabs))
            })
            .child(div().flex_1())
            .children(self.render_reports_badge(cx))
            .children(self.render_inbox_badge(cx))
    }

    fn render_brand(&self, stacked: bool) -> Stateful<Div> {
        let site_url = self.api.config().site_url.clone();
        let link = !site_url.is_empty();
        let version = self.version_text();
        div()
            .id("header-brand")
            .group("header-brand")
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::ITEM_GAP)
            .when(stacked, |this| this.flex_col())
            .child(
                img(ImageSource::Image(self.chrome.logo.clone()))
                    .size(LOGO_SIZE)
                    .flex_none(),
            )
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .when(link, |this| {
                        this.group_hover("header-brand", |style| style.text_color(theme::BLUE))
                    })
                    .child("VOLCREN"),
            )
            .tooltip(widgets::tooltip(version))
            .when(link, |this| {
                this.cursor_pointer()
                    .on_click(move |_, _, _| open_site(&site_url, ""))
            })
    }

    fn render_account(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let row = div().flex().items_center().gap(theme::ITEM_GAP).min_w_0();
        match &self.auth {
            Auth::SignedIn(me) => {
                let name = me.username.clone();
                let balance = crate::api::models::balance_label(me.microcredits as f64);
                let minutes_per_month = me.minutes_per_month;
                let rate: f64 = self
                    .store_runs()
                    .map(|s| s.rate_per_hour(minutes_per_month))
                    .sum();
                let site_url = self.api.config().site_url.clone();
                let sign_out_width =
                    widgets::icon_button_width(window, &[(ICON_SIGN_OUT, "Sign out")]);
                row.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::BOLD)
                        .child(name),
                )
                .child(if site_url.is_empty() {
                    widgets::credits(balance, "", false)
                        .id("balance")
                        .tooltip(widgets::tooltip("Your balance."))
                } else {
                    widgets::credits(balance, "", false)
                        .id("balance")
                        .cursor_pointer()
                        .hover(|style| style.text_color(theme::BLUE))
                        .tooltip(widgets::tooltip("Your balance. Click to add funds on the website."))
                        .on_click(move |_, _, _| open_site(&site_url, "/credits"))
                })
                .when(rate > 0.0, |this| {
                    this.child(
                        widgets::credits(crate::api::models::rate_label(rate), "/h", true)
                            .id("hourly-rate")
                            .tooltip(widgets::tooltip(
                                "What the scripts running from this loader cost an hour, prices and extra-session fees together.",
                            )),
                    )
                })
                .child(widgets::icon_button(
                    "sign-out",
                    ICON_SIGN_OUT,
                    "Sign out",
                    sign_out_width,
                    true,
                    cx.listener(|app, _: &ClickEvent, _, cx| {
                        app.sign_out(None);
                        cx.notify();
                    }),
                ))
            }
            Auth::SigningIn(cancel) => {
                let cancel = cancel.clone();
                row.child(Spinner::new())
                    .child("Signing in…")
                    .child(widgets::button(
                        "cancel-sign-in",
                        "Cancel",
                        true,
                        move |_, _, _| {
                            cancel.store(true, Ordering::Relaxed);
                        },
                    ))
            }
            Auth::Restoring => row.child(Spinner::new()),
            Auth::SignedOut => row.child(widgets::button(
                "sign-in",
                "Sign in",
                true,
                cx.listener(|app, _: &ClickEvent, _, cx| {
                    app.start_sign_in();
                    cx.notify();
                }),
            )),
        }
    }

    fn render_header(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let width = window.viewport_size().width;
        let wrap_account = width < px(HEADER_COMPACT_WINDOW);
        let stack_account = width < px(HEADER_STACK_WINDOW);
        let stack_brand = width < px(HEADER_TINY_WINDOW);
        let brand = self.render_brand(stack_brand);
        let account = self.render_account(window, cx);
        let header = div()
            .flex_none()
            .px(px(8.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme::BORDER);
        if !wrap_account {
            header
                .flex()
                .items_center()
                .h(LOGO_SIZE + px(12.0))
                .gap(theme::ITEM_GAP)
                .child(brand)
                .child(div().flex().flex_1().min_w_0().justify_end().child(account))
        } else {
            header
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .child(brand)
                .child(if stack_account {
                    account.flex_col()
                } else {
                    account
                })
        }
    }

    fn render_update_banner(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let available = self.update.as_ref()?;
        let (release, kind) = (available.release.clone(), available.kind);
        if kind == update::Kind::Dev {
            return None;
        }
        let running = self.start_in_progress();
        let failure = match &self.update_state {
            UpdateState::Failed(error) => Some(error.clone()),
            _ => None,
        };
        let main_button = match (&failure, kind) {
            (_, update::Kind::Manual) => "Download",
            (Some(_), _) => "Retry",
            _ => "Update and restart",
        };
        let enabled = kind == update::Kind::Manual || !running;
        let tip = if !enabled {
            Some("Stop running scripts to update.")
        } else if kind == (update::Kind::Auto { admin: true }) {
            Some("An administrator has to approve the update.")
        } else {
            None
        };
        let main = widgets::button(
            "update",
            main_button,
            enabled,
            cx.listener(move |app, _: &ClickEvent, _, cx| {
                if kind == update::Kind::Manual {
                    if let Some(url) = release.download_url(&app.api) {
                        let _ = webbrowser::open(&url);
                    }
                } else {
                    app.start_update(release.clone());
                }
                cx.notify();
            }),
        )
        .when_some(tip, |this, tip| this.tooltip(widgets::tooltip(tip)));
        let version = self.update.as_ref()?.release.version.clone();
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(theme::ITEM_GAP)
                .px(px(8.0))
                .py(px(2.0))
                .border_t_1()
                .border_color(theme::BORDER)
                .child(
                    div()
                        .id("update-version")
                        .min_w_0()
                        .truncate()
                        .text_color(theme::BLUE)
                        .tooltip(widgets::tooltip(format!(
                            "You have version {}",
                            update::VERSION
                        )))
                        .child(format!("Version {version} is available")),
                )
                .when_some(failure, |this, error| {
                    this.child(
                        div()
                            .id("update-error")
                            .min_w_0()
                            .truncate()
                            .text_color(theme::RED)
                            .tooltip(widgets::tooltip(error.clone()))
                            .child(error),
                    )
                })
                .child(div().flex_1())
                .child(main)
                .child(
                    div()
                        .id("dismiss-update")
                        .px(px(4.0))
                        .cursor_pointer()
                        .hover(|style| style.text_color(theme::BLUE))
                        .tooltip(widgets::tooltip("Dismiss"))
                        .on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                            app.update = None;
                            cx.notify();
                        }))
                        .child(widgets::icon(ICON_CANCEL)),
                ),
        )
    }

    fn render_updating(&mut self, cx: &mut Context<Self>) -> Div {
        let status = match &self.update_state {
            UpdateState::Downloading(progress) => progress_text(progress),
            _ => "Installing...".to_owned(),
        };
        let version = self.update.as_ref().map(|a| a.release.version.clone());
        let downloading = matches!(self.update_state, UpdateState::Downloading(_));
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(theme::LINE_GAP)
            .child(div().flex_none().h(relative(0.35)))
            .child(widgets::heading("Updating VOLCREN"))
            .when_some(version, |this, version| {
                this.child(format!("Version {version}"))
            })
            .child(status)
            .when(downloading, |this| {
                this.child(div().h(px(8.0))).child(widgets::button(
                    "skip-update",
                    "Skip for now",
                    true,
                    cx.listener(|app, _: &ClickEvent, _, cx| {
                        if let UpdateState::Downloading(progress) = &app.update_state {
                            progress.cancel();
                        }
                        app.update_state = UpdateState::Offered;
                        cx.notify();
                    }),
                ))
            })
    }

    fn render_login_gate(&mut self, cx: &mut Context<Self>) -> Div {
        let gate = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_none().h(relative(0.3)).min_h(px(8.0)))
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .child("Sign in to continue"),
            );
        match &self.auth {
            Auth::Restoring => gate.child(Spinner::new()).child(RESTORING_SIGN_IN),
            Auth::SigningIn(cancel) => {
                let cancel = cancel.clone();
                gate.child(Spinner::new())
                    .child(WAITING_FOR_BROWSER)
                    .child(widgets::button(
                        "cancel-sign-in",
                        "Cancel",
                        true,
                        move |_, _, _| {
                            cancel.store(true, Ordering::Relaxed);
                        },
                    ))
            }
            _ => gate
                .child("Volcren needs a Discord account. Your browser will open to sign in.")
                .child(
                    widgets::button(
                        "sign-in-discord",
                        "Sign in with Discord",
                        true,
                        cx.listener(|app, _: &ClickEvent, _, cx| {
                            app.start_sign_in();
                            cx.notify();
                        }),
                    )
                    .text_size(px(16.0))
                    .h(px(28.0)),
                ),
        }
    }

    pub(super) fn follow_tab(&mut self) {
        self.repair_page();
        if let Some(pid) = self.page_client() {
            self.focus_client = Some(pid);
        }
        self.repair_log_tab();
        let followed = (self.page, self.context_run());
        if followed != self.followed_tab {
            self.followed_tab = followed;
            self.log_collapsed = self.log_kept_collapsed
                || matches!(
                    self.page,
                    Page::Accounts
                        | Page::Account(..)
                        | Page::Settings(_)
                        | Page::Feedback(_)
                        | Page::Inbox
                        | Page::Antiban
                );
            self.log_tab = followed.1.map_or(LogTab::Loader, LogTab::Run);
        }
    }

    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let current = (self.page, None);
        let development = self
            .development_items()
            .iter()
            .any(|(.., pick)| *pick == Some(current));
        let page = self.render_page_body(window, cx);
        if !development {
            return page;
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .child(self.render_development_tabs(current, cx).flex_none())
            .child(widgets::separator().flex_none())
            .child(
                widgets::tab_content()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(page),
            )
            .into_any_element()
    }

    fn render_page_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Client(pid) => self.render_client(pid, window, cx),
            Page::NoClient => self.render_no_client(),
            Page::Store(section) => self.render_store(section, window, cx),
            Page::Script => self.render_script_page(window, cx),
            Page::Queue(pid) => self.render_queue(pid, window, cx),
            Page::Editor => self.render_editor(window, cx),
            Page::Development(pid, tab) => self.render_development(pid, tab, window, cx),
            Page::History => self.render_history(window, cx),
            Page::Running => div()
                .flex()
                .flex_col()
                .gap(theme::LINE_GAP)
                .child(widgets::heading("Running"))
                .child(widgets::weak(
                    "Nothing is running on this client. Start a queue or a script.",
                ))
                .into_any_element(),
            Page::Run(sub) => self.render_run(sub, window, cx),
            Page::Terminal => self.render_terminal(window, cx),
            Page::Accounts => self.render_accounts(window, cx),
            Page::Account(index, tab) => self.render_account_page(index, tab, window, cx),
            Page::Feedback(tab) => self.render_feedback(tab, window, cx),
            Page::Inbox => self.render_inbox(window, cx),
            Page::Antiban => self.render_antiban(cx),
            Page::Settings(tab) => self.render_settings(tab, window, cx),
        }
    }

    fn render_central(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let width = window.viewport_size().width;
        let margin = (width * 0.02).clamp(px(8.0), px(16.0));
        self.follow_tab();
        let page = self.render_page(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .relative()
            .p(margin)
            .child(div().flex().flex_col().flex_1().min_h_0().child(page))
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let viewport = window.viewport_size().width;
        let narrow = viewport < px(SIDEBAR_MIN_WINDOW);
        let central = self.render_central(window, cx);
        let queue = match self.page {
            Page::Queue(pid) => Some(pid),
            _ => None,
        };
        let queue_narrow = viewport < px(QUEUE_SIDEBAR_MIN_WINDOW);
        if !narrow {
            self.sidebar_open = false;
        }
        if queue.is_none() || !queue_narrow {
            self.queue_sidebar_open = false;
        }
        self.chrome.drawer.set(self.sidebar_open);
        self.chrome.queue_drawer.set(self.queue_sidebar_open);
        let width = px(SIDEBAR_WIDTH).min(viewport * 0.85);
        let docked = |sidebar: Div| {
            div()
                .w(px(SIDEBAR_WIDTH))
                .flex_none()
                .h_full()
                .child(sidebar)
        };
        let toggle_left: fn(&mut Self) = |app| app.sidebar_open = !app.sidebar_open;
        let toggle_right: fn(&mut Self) = |app| app.queue_sidebar_open = !app.queue_sidebar_open;
        let mut body = div().flex().flex_1().min_h_0().relative();
        let mut drawers = Vec::new();
        if narrow {
            let slide = self.chrome.drawer.value(window);
            body = body.child(Self::render_sidebar_handle(
                "sidebar-handle",
                slide,
                false,
                toggle_left,
                cx,
            ));
            if slide > 0.0 {
                let sidebar = self.render_left_sidebar(window, cx);
                let handle =
                    Self::render_sidebar_handle("sidebar-handle", slide, false, toggle_left, cx);
                drawers.push(
                    drawer("sidebar-backdrop", slide, toggle_left, cx).child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(-(width + SIDEBAR_HANDLE_WIDTH_PX) * (1.0 - slide))
                            .flex()
                            .child(div().w(width).h_full().occlude().child(sidebar))
                            .child(handle),
                    ),
                );
            }
        } else {
            body = body.child(docked(self.render_left_sidebar(window, cx)));
        }
        body = body.child(central);
        if let Some(pid) = queue {
            if queue_narrow {
                let slide = self.chrome.queue_drawer.value(window);
                body = body.child(Self::render_sidebar_handle(
                    "queue-sidebar-handle",
                    slide,
                    true,
                    toggle_right,
                    cx,
                ));
                if slide > 0.0 {
                    let sidebar = self.render_queue_sidebar(pid, cx);
                    let handle = Self::render_sidebar_handle(
                        "queue-sidebar-handle",
                        slide,
                        true,
                        toggle_right,
                        cx,
                    );
                    drawers.push(
                        drawer("queue-sidebar-backdrop", slide, toggle_right, cx).child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .right(-(width + SIDEBAR_HANDLE_WIDTH_PX) * (1.0 - slide))
                                .flex()
                                .child(handle)
                                .child(div().w(width).h_full().occlude().child(sidebar)),
                        ),
                    );
                }
            } else {
                body = body.child(docked(self.render_queue_sidebar(pid, cx)));
            }
        }
        body.children(drawers)
    }

    fn render_root(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .bg(theme::BG)
            .text_color(theme::FG)
            .text_size(theme::body())
            .font_family(theme::ui_family(self.ui_font))
            .track_focus(&self.chrome.focus)
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && (app.sidebar_open || app.queue_sidebar_open) {
                    app.sidebar_open = false;
                    app.queue_sidebar_open = false;
                    cx.notify();
                }
            }));
        let mut root = root;
        root.text_style().font_fallbacks = Some(theme::fallbacks());
        if matches!(
            self.update_state,
            UpdateState::Downloading(_) | UpdateState::Installing
        ) {
            return root.child(self.render_updating(cx));
        }
        let reload_prompt = self.render_reload_prompt(window, cx);
        let header = self.render_header(window, cx);
        let banner = self.render_update_banner(cx);
        let signed_in = self.auth.me().is_some();
        let body = if signed_in {
            self.render_body(window, cx)
        } else {
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(self.render_login_gate(cx))
        };
        let output = self.render_output(window, cx);
        let dialogs: Vec<AnyElement> = if signed_in {
            [
                self.render_start_prompt(window, cx),
                self.render_warning(window, cx),
                self.render_same_layout(window, cx),
            ]
            .into_iter()
            .flatten()
            .collect()
        } else {
            Vec::new()
        };
        let narrow = window.viewport_size().width < px(SIDEBAR_MIN_WINDOW);
        let topbar = signed_in.then(|| self.render_topbar(narrow, cx));
        root.child(header)
            .children(topbar)
            .child(body)
            .child(output)
            .children(banner)
            .children(dialogs)
            .children(reload_prompt)
    }
}

const SIDEBAR_HANDLE_WIDTH_PX: Pixels = px(SIDEBAR_HANDLE_WIDTH);

fn drawer(
    backdrop: &'static str,
    slide: f32,
    toggle: fn(&mut LoaderApp),
    cx: &mut Context<LoaderApp>,
) -> Div {
    div().absolute().inset_0().child(
        div()
            .id(backdrop)
            .absolute()
            .inset_0()
            .bg(theme::alpha(gpui_kit::rgb(0x000000), 130.0 / 255.0 * slide))
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                toggle(app);
                cx.notify();
            })),
    )
}

impl Render for LoaderApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::fit(window, cx);
        self.tick();
        if self.quit {
            cx.quit();
        }
        if let Some(text) = self.copy.take() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        self.render_root(window, cx)
    }
}

#[cfg(test)]
pub(super) fn snapshots() -> Vec<super::snapshots::State> {
    vec![
        ("signed-out", |app| app.auth = Auth::SignedOut),
        ("explorer", explorer),
        ("explorer-loading", |app| {
            explorer(app);
            app.store.loading = true;
        }),
        ("explorer-scripts", many_scripts),
        ("explorer-quests", |app| {
            many_scripts(app);
            for script in app.store.scripts.iter_mut().skip(5) {
                script.categories = vec!["quests".into()];
            }
            app.go(Page::Store(Section::Quests), None);
        }),
        ("explorer-scripts-open", |app| {
            many_scripts(app);
            app.page = Page::Script;
            app.open_script = Some("script-20".into());
        }),
        ("explorer-scripts-end", |app| {
            many_scripts(app);
            app.page = Page::Script;
            app.open_script = Some("script-40".into());
        }),
        ("drawer", |app| {
            super::sessions::populated(app);
            app.page = Page::History;
            app.sidebar_open = true;
        }),
        ("running-idle", |app| {
            super::clients::populated(app);
            app.page = Page::Running;
        }),
        ("running", |app| running_on(app, 4120)),
        ("running-paused", |app| running_on(app, 6012)),
    ]
}

#[cfg(test)]
fn running_on(app: &mut LoaderApp, pid: u32) {
    super::sessions::populated(app);
    app.focus_client = Some(pid);
    app.page = Page::Run(RunPage::Overview);
    app.active_run = app.live_run_on(pid).map(|run| run.id);
}

#[cfg(test)]
pub(super) fn many_scripts(app: &mut LoaderApp) {
    super::clients::populated(app);
    app.page = Page::History;
    app.store.loaded = true;
    app.store.scripts = (1..=40)
        .map(|i| super::store_page::fake_script(&format!("Script {i:02}"), 0))
        .collect();
}

#[cfg(test)]
fn explorer(app: &mut LoaderApp) {
    super::sessions::populated(app);
    app.page = Page::Run(RunPage::Tools(ToolsTab::Settings));
    app.active_run = app.runs.iter().find(|r| r.is_running()).map(|r| r.id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Vec<Node> {
        let pick = (Page::Feedback(FeedbackTab::Bugs), None);
        let mut network = Node::page(pick, "\u{f0ac} network");
        network.children = vec![Node::page(pick, "\u{f0ac} proxies")];
        let mut settings = Node::page(pick, "\u{f013} settings");
        settings.folds = true;
        settings.children = vec![Node::page(pick, "\u{f108} system"), network];
        vec![Node::page(pick, "\u{f007} accounts"), settings]
    }

    fn labels(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .flat_map(|node| std::iter::once(node.name().to_owned()).chain(labels(&node.children)))
            .collect()
    }

    #[test]
    fn a_search_keeps_nested_matches_with_their_parents_open() {
        let found = filter(tree(), "prox");
        assert_eq!(labels(&found), ["settings/", "network/", "proxies/"]);
        assert!(!found[0].folds);
    }

    #[test]
    fn a_search_drops_the_children_that_do_not_match() {
        assert_eq!(labels(&filter(tree(), "settings")), ["settings/"]);
        assert!(filter(tree(), "nothing").is_empty());
    }
}
