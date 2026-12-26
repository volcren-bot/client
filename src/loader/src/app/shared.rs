use gpui_kit::component::checkbox::Checkbox;

use super::*;
use crate::ui::{theme, widgets};

const TOGGLE_COLUMN: Pixels = px(240.0);
const TRACKER_WIDTH: Pixels = px(500.0);
const TRACKER_PADDING: Pixels = px(6.0);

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

pub(super) fn fit_row(fits: bool) -> Div {
    let row = div().flex().gap(crate::ui::theme::ITEM_GAP);
    if fits {
        row.items_center()
    } else {
        row.flex_col().gap(crate::ui::theme::LINE_GAP)
    }
}

pub(super) fn error_label(error: impl Into<gpui_kit::SharedString>) -> Div {
    crate::ui::widgets::error(error)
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
