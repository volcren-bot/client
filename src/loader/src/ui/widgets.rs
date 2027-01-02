use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    AnchoredPositionMode, AnyElement, App, ClickEvent, DispatchPhase, Div, ElementId, FontWeight,
    HitboxBehavior, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels,
    ScrollEvent, SharedString, Size, Stateful, StatefulInteractiveElement, Styled, TextRun, Window,
    anchored, canvas, deferred, div, font, point, prelude::FluentBuilder, px,
};

use super::theme;

pub fn text_width(window: &Window, text: &str, size: Pixels, bold: bool) -> Pixels {
    shaped_width(window, text, theme::current_ui_family(), size, bold)
}

fn shaped_width(
    window: &Window,
    text: &str,
    family: SharedString,
    size: Pixels,
    bold: bool,
) -> Pixels {
    let mut font = font(family);
    font.fallbacks = Some(theme::fallbacks());
    if bold {
        font.weight = FontWeight::BOLD;
    }
    let run = TextRun {
        len: text.len(),
        font,
        color: theme::FG.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_owned().into(), size, &[run], None)
        .width
}

pub fn widest(window: &Window, labels: &[&str], size: Pixels) -> Pixels {
    labels
        .iter()
        .map(|label| text_width(window, label, size, false))
        .fold(px(0.0), Pixels::max)
}

pub fn tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> gpui_kit::AnyView {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

const ICON_GAP: Pixels = px(6.0);

pub fn icon(glyph: &'static str) -> Div {
    div().font_family(theme::MONO).child(glyph)
}

pub fn icon_button_width(window: &Window, buttons: &[(&str, &str)]) -> Pixels {
    buttons
        .iter()
        .map(|(icon, label)| {
            shaped_width(window, icon, theme::MONO.into(), theme::body(), false)
                + ICON_GAP
                + text_width(window, label, theme::body(), false)
        })
        .fold(px(0.0), Pixels::max)
        + theme::BUTTON_PADDING * 2.0
}

fn button_frame(id: impl Into<ElementId>, enabled: bool, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .h(theme::interact_height())
        .px(theme::BUTTON_PADDING)
        .text_size(theme::body())
        .border_1()
        .border_color(theme::alpha(theme::BLUE, 0.0))
        .bg(if selected { theme::SEL } else { theme::BG_HL })
        .text_color(if enabled { theme::FG } else { theme::COMMENT })
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(theme::SEL).border_color(theme::BLUE))
                .active(|style| style.bg(theme::SEL).border_color(theme::BLUE))
        })
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button_frame(id, enabled, false)
        .child(label.into())
        .when(enabled, |this| this.on_click(on_click))
}

pub fn icon_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    label: impl Into<SharedString>,
    width: Pixels,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button_frame(id, enabled, false)
        .w(width)
        .justify_center()
        .gap(ICON_GAP)
        .child(self::icon(icon))
        .child(label.into())
        .when(enabled, |this| this.on_click(on_click))
}

pub fn icon_only_width(window: &Window, icons: &[&str]) -> Pixels {
    icons
        .iter()
        .map(|icon| shaped_width(window, icon, theme::MONO.into(), theme::heading(), false))
        .fold(px(0.0), Pixels::max)
        + theme::BUTTON_PADDING * 2.0
}

pub fn icon_only_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    width: Pixels,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button_frame(id, enabled, false)
        .w(width)
        .justify_center()
        .child(self::icon(icon).text_size(theme::heading()))
        .when(enabled, |this| this.on_click(on_click))
}

pub struct Slide {
    open: bool,
    from: f32,
    since: Instant,
    length: Duration,
}

impl Slide {
    pub fn new(length: Duration) -> Self {
        Self {
            open: false,
            from: 0.0,
            since: Instant::now() - length,
            length,
        }
    }

    pub fn set(&mut self, open: bool) {
        if open != self.open {
            self.from = self.value_at(Instant::now());
            self.open = open;
            self.since = Instant::now();
        }
    }

    fn value_at(&self, now: Instant) -> f32 {
        let t = (now.duration_since(self.since).as_secs_f32() / self.length.as_secs_f32()).min(1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        let to = if self.open { 1.0 } else { 0.0 };
        self.from + (to - self.from) * eased
    }

    pub fn value(&self, window: &mut Window) -> f32 {
        if self.since.elapsed() < self.length {
            window.request_animation_frame();
        }
        self.value_at(Instant::now())
    }
}

pub const SLIDE_LENGTH: Duration = Duration::from_millis(150);

#[derive(Clone, Copy)]
pub struct SlideButton {
    pub icon: &'static str,
    pub label: &'static str,
    pub enabled: bool,
    pub selected: bool,
}

pub fn slide_button(
    id: impl Into<ElementId>,
    button: SlideButton,
    open: f32,
    window: &Window,
    on_hover: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let SlideButton {
        icon,
        label,
        enabled,
        selected,
    } = button;
    let label_width = text_width(window, label, theme::body(), false);
    let shown = (ICON_GAP + label_width) * open;
    button_frame(id, enabled, selected)
        .overflow_hidden()
        .on_hover(on_hover)
        .child(self::icon(icon))
        .child(
            div()
                .w(shown)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(theme::alpha(
                    if enabled { theme::FG } else { theme::COMMENT },
                    open,
                ))
                .child(div().pl(ICON_GAP).child(label)),
        )
        .when(enabled, |this| this.on_click(on_click))
}

pub fn button_group(vertical: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .when(vertical, |this| this.flex_col())
        .gap(px(1.0))
        .p(px(1.0))
        .bg(theme::BORDER)
}

const TAB_PADDING: Pixels = px(10.0);

pub fn tab_value_width(window: &Window, label: &str) -> Pixels {
    text_width(window, label, theme::body(), false) + TAB_PADDING * 2.0
}

pub fn tab_value(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex_none()
        .px(TAB_PADDING)
        .py(px(4.0))
        .text_size(theme::body())
        .cursor_pointer()
        .text_color(if selected { theme::FG } else { theme::COMMENT })
        .when(selected, |this| {
            this.bg(theme::BG_HL).child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(2.0))
                    .bg(theme::BLUE),
            )
        })
        .when(!selected, |this| {
            this.hover(|style| style.text_color(theme::FG_DARK))
                .on_click(on_click)
        })
        .child(label.into())
}

pub fn tab_strip() -> Div {
    div().flex().flex_wrap().items_end()
}

pub fn tab_content() -> Div {
    div().p(px(12.0))
}

pub fn tab_panel() -> Div {
    div().p(px(12.0)).border_1().border_color(theme::BORDER)
}

pub fn measure(cell: Rc<Cell<Size<Pixels>>>) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            if cell.get() != bounds.size {
                cell.set(bounds.size);
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub fn wheel_before_scroll_areas(
    listener: impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && hitbox.should_handle_scroll(window) {
                    listener(event, window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub fn card() -> Div {
    div().bg(theme::BG_FLOAT).p(px(12.0))
}

pub fn status_dot(color: gpui_kit::Rgba) -> Div {
    let size = theme::body();
    div()
        .flex_none()
        .w(size * 0.6)
        .h(size)
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(size * 0.5).rounded_full().bg(color))
}

pub fn credits(text: impl Into<SharedString>, suffix: &str, weak: bool) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .whitespace_nowrap()
        .text_color(if weak { theme::COMMENT } else { theme::FG })
        .child(text.into())
        .when(!suffix.is_empty(), |this| {
            this.child(
                div()
                    .text_size(theme::body() * 0.85)
                    .text_color(theme::COMMENT)
                    .child(suffix.to_owned()),
            )
        })
}

pub fn value_grid(rows: Vec<(&'static str, Div)>) -> Div {
    let column = || div().flex().flex_col().gap(theme::LINE_GAP);
    let cell = |content: Div| {
        div()
            .flex()
            .items_center()
            .h(theme::dense_row())
            .child(content)
    };
    let (labels, values): (Vec<Div>, Vec<Div>) = rows
        .into_iter()
        .map(|(label, value)| (cell(div().child(label)), cell(value)))
        .unzip();
    div()
        .flex()
        .gap(px(16.0))
        .child(column().children(labels))
        .child(column().children(values))
}

pub fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme::heading())
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

pub fn strong(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::BOLD).child(text.into())
}

pub fn weak(text: impl Into<SharedString>) -> Div {
    div().text_color(theme::COMMENT).child(text.into())
}

pub fn error(text: impl Into<SharedString>) -> Div {
    div().text_color(theme::RED).child(text.into())
}

pub fn table_row() -> Div {
    div()
        .flex()
        .items_center()
        .h(theme::row_height())
        .gap(theme::ITEM_GAP)
}

pub fn body_row(id: impl Into<ElementId>, index: usize) -> Stateful<Div> {
    striped(table_row().id(id), index)
}

pub fn striped(row: Stateful<Div>, index: usize) -> Stateful<Div> {
    row.when(index.is_multiple_of(2), |this| this.bg(theme::BG_FLOAT))
        .hover(|style| style.bg(theme::alpha(theme::BLUE, 0.12)))
}

pub fn warning(text: impl Into<SharedString>) -> Div {
    div().text_color(theme::YELLOW).child(text.into())
}

pub fn separator() -> Div {
    div().h(px(1.0)).my(theme::LINE_GAP).bg(theme::BORDER)
}

pub fn mono_font() -> gpui_kit::Font {
    font(theme::MONO)
}

const MENU_SCROLLS_PAST: usize = 12;

pub fn menu_scrolls(items: usize) -> bool {
    items > MENU_SCROLLS_PAST
}

const DIALOG_PADDING: Pixels = px(8.0);

pub fn form_dialog(
    name: &str,
    title: &'static str,
    width: Pixels,
    fields: Div,
    error: Option<&str>,
    viewport: Size<Pixels>,
    on_close: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id = |part: &str| ElementId::Name(format!("{name}-{part}").into());
    let on_close = Rc::new(on_close);
    let (save, cancel, escape) = (on_close.clone(), on_close.clone(), on_close);
    let card = div()
        .id(id("dialog"))
        .occlude()
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
        .w(width + DIALOG_PADDING * 2.0)
        .p(DIALOG_PADDING)
        .bg(theme::BG_FLOAT)
        .border_1()
        .border_color(theme::BORDER)
        .child(heading(title))
        .child(separator())
        .child(fields.flex().flex_col().gap(theme::LINE_GAP))
        .children(error.map(|why| self::error(why.to_owned())))
        .child(
            div()
                .pt(px(6.0))
                .flex()
                .justify_end()
                .gap(theme::ITEM_GAP)
                .child(button(
                    id("cancel"),
                    "Cancel",
                    true,
                    move |_, window, cx| cancel(false, window, cx),
                ))
                .child(button(id("save"), "Save", true, move |_, window, cx| {
                    save(true, window, cx)
                })),
        );
    deferred(
        anchored()
            .position(point(px(0.0), px(0.0)))
            .position_mode(AnchoredPositionMode::Window)
            .child(
                div()
                    .id(id("backdrop"))
                    .occlude()
                    .w(viewport.width)
                    .h(viewport.height)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(theme::alpha(theme::BG_DARK, 0.5))
                    .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            escape(false, window, cx);
                            cx.stop_propagation();
                        }
                    })
                    .child(card),
            ),
    )
    .with_priority(1)
    .into_any_element()
}
