use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{
    Input, InputEvent, InputState, NumberInput, NumberInputEvent, StepAction,
};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, ElementId, Entity, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};

use super::{theme, widgets};

#[derive(Clone, Copy)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub integer: bool,
}

impl Range {
    pub fn new(range: std::ops::RangeInclusive<f64>) -> Self {
        Self {
            min: *range.start(),
            max: *range.end(),
            step: 1.0,
            integer: false,
        }
    }

    pub fn integer(self) -> Self {
        Self {
            integer: true,
            ..self
        }
    }

    pub fn step(self, step: f64) -> Self {
        Self { step, ..self }
    }

    fn fit(self, value: f64) -> f64 {
        let value = value.max(self.min).min(self.max);
        if self.integer { value.round() } else { value }
    }

    fn format(self, value: f64) -> String {
        if self.integer {
            format!("{}", value.round() as i64)
        } else {
            format!("{}", (value * 1e6).round() / 1e6)
        }
    }

    fn allows(self, text: &str) -> bool {
        text.chars()
            .all(|c| c.is_ascii_digit() || c == '-' || (c == '.' && !self.integer))
    }
}

fn parse(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn show(state: &Entity<InputState>, window: AnyWindowHandle, text: String, cx: &mut App) {
    let state = state.clone();
    window
        .update(cx, move |_, window, cx| {
            state.update(cx, |state, cx| state.set_value(text, window, cx));
        })
        .ok();
}

pub fn sync_input(input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut App) {
    if input.read(cx).value() != value {
        let value = value.to_owned();
        input.update(cx, |input, cx| input.set_value(value, window, cx));
    }
}

type OnNumber = Rc<dyn Fn(f64, bool, &mut App)>;

pub struct NumberField {
    state: Entity<InputState>,
    range: Rc<Cell<Range>>,
    shown: Rc<Cell<f64>>,
    _subscriptions: [Subscription; 2],
}

impl NumberField {
    pub fn new(
        range: Range,
        on_change: impl Fn(f64, bool, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let range = Rc::new(Cell::new(range));
        let state = {
            let range = range.clone();
            cx.new(|cx| {
                let mut state =
                    InputState::new(window, cx).validate(move |text, _| range.get().allows(text));
                state.set_step(None, window, cx);
                state
            })
        };
        let shown = Rc::new(Cell::new(f64::NAN));
        let handle = window.window_handle();
        let on_change: OnNumber = Rc::new(on_change);
        let typed = {
            let (shown, on_change, range) = (shown.clone(), on_change.clone(), range.clone());
            cx.subscribe(&state, move |state, event: &InputEvent, cx| {
                let range = range.get();
                let text = state.read(cx).value();
                match event {
                    InputEvent::Change => {
                        if let Some(value) = parse(&text) {
                            let value = range.fit(value);
                            shown.set(value);
                            on_change(value, false, cx);
                        }
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        let value = parse(&text).map(|v| range.fit(v)).unwrap_or(shown.get());
                        if value.is_finite() {
                            shown.set(value);
                            show(&state, handle, range.format(value), cx);
                            on_change(value, true, cx);
                        }
                    }
                    _ => {}
                }
            })
        };
        let stepped = {
            let (shown, range) = (shown.clone(), range.clone());
            cx.subscribe(&state, move |state, event: &NumberInputEvent, cx| {
                let range = range.get();
                let NumberInputEvent::Step(action) = event;
                let base = parse(&state.read(cx).value())
                    .or(Some(shown.get()).filter(|v| v.is_finite()))
                    .unwrap_or(0.0);
                let value = range.fit(match action {
                    StepAction::Increment => base + range.step,
                    StepAction::Decrement => base - range.step,
                });
                shown.set(value);
                show(&state, handle, range.format(value), cx);
                on_change(value, true, cx);
            })
        };
        Self {
            state,
            range,
            shown,
            _subscriptions: [typed, stepped],
        }
    }

    pub fn set_range(&self, range: Range) {
        self.range.set(range);
    }

    pub fn sync(&self, value: f64, window: &mut Window, cx: &mut App) {
        if self.state.focus_handle(cx).is_focused(window) {
            return;
        }
        self.shown.set(value);
        sync_input(&self.state, &self.range.get().format(value), window, cx);
    }

    pub fn input(&self, enabled: bool) -> NumberInput {
        NumberInput::new(&self.state)
            .small()
            .flex_none()
            .disabled(!enabled)
    }
}

pub struct TextField {
    state: Entity<InputState>,
    _subscription: Subscription,
}

impl TextField {
    pub fn new(
        placeholder: &str,
        on_change: impl Fn(String, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let placeholder = placeholder.to_owned();
        let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe(&state, move |state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let text = state.read(cx).value().to_string();
                on_change(text, cx);
            }
        });
        Self {
            state,
            _subscription: subscription,
        }
    }

    pub fn sync(&self, text: &str, window: &mut Window, cx: &mut App) {
        sync_input(&self.state, text, window, cx);
    }

    pub fn input(&self, enabled: bool) -> Input {
        Input::new(&self.state).small().disabled(!enabled)
    }
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    enabled: bool,
    on_change: impl Fn(bool, &mut App) + 'static,
) -> Checkbox {
    Checkbox::new(id)
        .label(label.into())
        .checked(checked)
        .small()
        .disabled(!enabled)
        .on_change(move |on, _, cx| on_change(*on, cx))
}

pub struct Pick {
    label: SharedString,
    selected: bool,
    refusal: Option<SharedString>,
    on_pick: Rc<dyn Fn(&mut App)>,
}

impl Pick {
    pub fn new(
        label: impl Into<SharedString>,
        selected: bool,
        on_pick: impl Fn(&mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            selected,
            refusal: None,
            on_pick: Rc::new(on_pick),
        }
    }

    pub fn refused(label: impl Into<SharedString>, why: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            selected: false,
            refusal: Some(why.into()),
            on_pick: Rc::new(|_| {}),
        }
    }
}

pub fn select(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    picks: Vec<Pick>,
    enabled: bool,
    width: Option<Pixels>,
) -> impl IntoElement {
    let picks = Rc::new(picks);
    Button::new(id)
        .label(text.into())
        .small()
        .dropdown_caret(true)
        .disabled(!enabled || picks.is_empty())
        .when_some(width, |this, width| this.w(width))
        .dropdown_menu(move |menu, _, _| {
            picks.iter().enumerate().fold(
                menu.scrollable(widgets::menu_scrolls(picks.len())),
                |menu, (i, pick)| match &pick.refusal {
                    Some(why) => {
                        let (label, why) = (pick.label.clone(), why.clone());
                        let row = format!("pick-{i}");
                        menu.item(
                            PopupMenuItem::element(move |_, _| {
                                div()
                                    .id(row.clone())
                                    .text_color(theme::COMMENT)
                                    .tooltip(widgets::tooltip(why.clone()))
                                    .child(label.clone())
                            })
                            .disabled(true),
                        )
                    }
                    None => {
                        let on_pick = pick.on_pick.clone();
                        menu.item(
                            PopupMenuItem::new(pick.label.clone())
                                .checked(pick.selected)
                                .on_click(move |_, _, cx| on_pick(cx)),
                        )
                    }
                },
            )
        })
}

pub fn small_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    widgets::button(id, label, enabled, on_click)
        .h(gpui_kit::px(18.0))
        .px(gpui_kit::px(4.0))
        .text_size(theme::small())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{
        Bounds, Context, FocusHandle, MouseButton, Point, Render, TestAppContext, WindowBounds,
        WindowOptions, point, px, size,
    };

    use super::*;

    type Act<'a> = &'a dyn Fn(&mut Window, &mut App);

    struct Probe {
        field: Option<NumberField>,
        saved: Rc<RefCell<f64>>,
        home: FocusHandle,
    }

    impl Render for Probe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let saved = self.saved.clone();
            let field = self.field.get_or_insert_with(|| {
                NumberField::new(
                    Range::new(3.0..=25.0).integer(),
                    move |value, _, _| *saved.borrow_mut() = value,
                    window,
                    cx,
                )
            });
            field.sync(*self.saved.borrow(), window, cx);
            div()
                .size_full()
                .track_focus(&self.home)
                .child(field.input(true).w(px(100.0)))
        }
    }

    #[gpui_kit::test]
    fn a_number_box_never_settles_outside_its_limits(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let saved = Rc::new(RefCell::new(5.0));
        let probe_saved = saved.clone();
        let (window, probe) = crate::ui::open_test_window(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: size(px(400.0), px(300.0)),
                })),
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|cx| Probe {
                    field: None,
                    saved: probe_saved,
                    home: cx.focus_handle(),
                })
            },
        );
        let act = |cx: &mut TestAppContext, act: Act| {
            cx.update_window(window, |_, window, cx| act(window, cx))
                .unwrap();
            cx.run_until_parked();
            cx.update_window(window, |_, window, cx| window.render_frame(cx))
                .unwrap();
        };
        let shown = |cx: &mut TestAppContext| {
            probe.read_with(cx, |probe, cx| {
                let field = probe.field.as_ref().unwrap();
                field.state.read(cx).value().to_string()
            })
        };
        let enter = |window: &mut Window, cx: &mut App| window.press("enter", cx);
        let click_away = |window: &mut Window, cx: &mut App| {
            let empty = point(px(300.0), px(200.0));
            window.pointer_down(empty, MouseButton::Left, cx);
            window.pointer_up(empty, MouseButton::Left, cx);
        };
        act(cx, &|_, _| {});

        for expected in ["4", "3", "3", "3"] {
            act(cx, &|window, cx| window.click("decrement", cx));
            assert_eq!(shown(cx), expected);
        }
        assert_eq!(*saved.borrow(), 3.0);

        let edits: [(&str, Act, &str); 5] = [
            ("12", &click_away, "12"),
            ("0", &enter, "3"),
            ("1", &click_away, "3"),
            ("99", &enter, "25"),
            ("99", &click_away, "25"),
        ];
        for (typed, leave, expected) in edits {
            act(cx, &|window, cx| {
                let state = probe.read(cx).field.as_ref().unwrap().state.clone();
                state.update(cx, |state, cx| state.focus(window, cx));
            });
            act(cx, &|window, cx| {
                window.press("ctrl-a", cx);
                window.input(typed, cx);
            });
            assert_eq!(shown(cx), typed);
            act(cx, leave);
            assert_eq!(shown(cx), expected);
            assert_eq!(saved.borrow().to_string(), expected);
        }

        act(cx, &|window, cx| window.click("increment", cx));
        assert_eq!(shown(cx), "25");
    }
}
