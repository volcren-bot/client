use gpui_kit::component::checkbox::Checkbox;

use super::*;

const TOGGLE_COLUMN: Pixels = px(240.0);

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
