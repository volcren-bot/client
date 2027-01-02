use gpui_kit::component::checkbox::Checkbox;

use super::*;
use crate::ui::{fields::Pick, theme, widgets};

const TOGGLE_COLUMN: Pixels = px(240.0);
const TRACKER_WIDTH: Pixels = px(500.0);
const TRACKER_PADDING: Pixels = px(6.0);

pub(super) fn on_click<F: Fn(&mut LoaderApp) + 'static>(
    cx: &Context<LoaderApp>,
    act: F,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<F> {
    let act = on_change(cx, move |app, ()| act(app));
    move |_, _, cx| act((), cx)
}

pub(super) fn on_change<V, F: Fn(&mut LoaderApp, V) + 'static>(
    cx: &Context<LoaderApp>,
    act: F,
) -> impl Fn(V, &mut App) + use<V, F> {
    let app = cx.entity().downgrade();
    move |value, cx| {
        app.update(cx, |app, cx| {
            act(app, value);
            cx.notify();
        })
        .ok();
    }
}

pub(super) fn pick(
    cx: &Context<LoaderApp>,
    label: impl Into<gpui_kit::SharedString>,
    selected: bool,
    act: impl Fn(&mut LoaderApp) + 'static,
) -> Pick {
    let act = on_change(cx, move |app, ()| act(app));
    Pick::new(label, selected, move |cx| act((), cx))
}

pub(super) fn tracker_cell(width: f32, text: impl Into<gpui_kit::SharedString>) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .text_right()
        .child(text.into())
}

pub(super) fn tracker_name(text: impl Into<gpui_kit::SharedString>) -> Div {
    div().flex_1().min_w_0().truncate().child(text.into())
}

pub(super) fn tracker_heads() -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::ITEM_GAP)
        .px(TRACKER_PADDING)
        .text_color(theme::COMMENT)
}

pub(super) fn tracker_row(id: impl Into<gpui_kit::ElementId>, index: usize) -> Stateful<Div> {
    widgets::striped(
        div()
            .id(id)
            .flex()
            .items_center()
            .min_h(theme::row_height())
            .gap(theme::ITEM_GAP)
            .px(TRACKER_PADDING),
        index,
    )
}

pub(super) fn tracker_section(
    title: impl Into<gpui_kit::SharedString>,
    color: gpui_kit::Rgba,
    empty: &'static str,
    heads: Div,
    rows: Vec<Stateful<Div>>,
) -> Div {
    let body = if rows.is_empty() {
        div().px(TRACKER_PADDING).child(widgets::weak(empty))
    } else {
        div().flex().flex_col().child(heads).children(rows)
    };
    div()
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .flex_basis(TRACKER_WIDTH)
        .min_w_0()
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
        .child(widgets::strong(title).text_color(color))
        .child(body)
}

pub(super) fn tracker_sections() -> Div {
    div().flex().flex_wrap().items_start().gap(px(24.0))
}

pub(super) fn divider() -> Div {
    div()
        .flex_none()
        .h(px(1.0))
        .w_full()
        .bg(crate::ui::theme::BORDER)
}

pub(super) fn overlay(
    id: &'static str,
    title: &'static str,
    width: Pixels,
    body: Div,
    window: &Window,
) -> AnyElement {
    let width = width
        .min(window.viewport_size().width - px(32.0))
        .max(px(0.0));
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::alpha(gpui_kit::rgb(0x000000), 130.0 / 255.0))
        .occlude()
        .child(
            div()
                .flex()
                .flex_col()
                .max_w(width)
                .bg(theme::BG_FLOAT)
                .border_1()
                .border_color(theme::BORDER)
                .child(
                    div()
                        .px(px(8.0))
                        .py(theme::LINE_GAP)
                        .text_size(theme::heading())
                        .child(title),
                )
                .child(divider())
                .child(body),
        )
        .into_any_element()
}

pub(super) fn page_margin(window_width: Pixels) -> Pixels {
    (window_width * 0.02).clamp(px(8.0), px(16.0))
}

pub(super) fn page_width(window: &Window) -> Pixels {
    let width = window.viewport_size().width;
    let side = if width < px(SIDEBAR_MIN_WINDOW) {
        px(SIDEBAR_HANDLE_WIDTH)
    } else {
        px(SIDEBAR_WIDTH)
    };
    width - side - page_margin(width) * 2.0
}

pub(super) fn fit_row(fits: bool) -> Div {
    let row = div().flex().gap(crate::ui::theme::ITEM_GAP);
    if fits {
        row.items_center()
    } else {
        row.flex_col().gap(crate::ui::theme::LINE_GAP)
    }
}

pub(super) fn two_columns(cells: Vec<Checkbox>) -> Div {
    let mut grid = div().flex().flex_col().gap(crate::ui::theme::LINE_GAP);
    let mut cells = cells.into_iter();
    while let Some(first) = cells.next() {
        grid = grid.child(
            div()
                .flex()
                .gap(crate::ui::theme::ITEM_GAP)
                .child(div().w(TOGGLE_COLUMN).child(first))
                .children(
                    cells
                        .next()
                        .map(|second| div().w(TOGGLE_COLUMN).child(second)),
                ),
        );
    }
    grid
}
