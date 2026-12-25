use std::{cell::Cell, ops::Range, rc::Rc};

use gpui_kit::Size;

use super::*;

const MIN_SCRIPTS: usize = 8;
const MIN_ROOM: usize = MIN_SCRIPTS + 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct View {
    first: usize,
    room: usize,
    count: usize,
}

impl View {
    pub(super) fn limit(self) -> usize {
        self.count.saturating_sub(self.room)
    }

    pub(super) fn page(self) -> f32 {
        self.room.saturating_sub(2) as f32
    }

    pub(super) fn above(self) -> bool {
        self.first > 0
    }

    pub(super) fn below(self) -> bool {
        self.first < self.limit()
    }

    pub(super) fn entries(self) -> Range<usize> {
        let end = (self.first + self.room).min(self.count);
        self.first + usize::from(self.above())..end - usize::from(self.below())
    }

    fn revealing(self, entry: usize) -> Self {
        let shown = self.entries();
        let first = if entry < shown.start {
            entry.saturating_sub(1)
        } else if entry >= shown.end {
            (entry + 2).saturating_sub(self.room)
        } else {
            self.first
        };
        Self {
            first: first.min(self.limit()),
            ..self
        }
    }
}

#[derive(Default)]
pub(super) struct ScriptList {
    pub(super) sidebar: Rc<Cell<Size<Pixels>>>,
    pub(super) header: Rc<Cell<Size<Pixels>>>,
    position: f32,
    revealed: Option<(String, usize, usize)>,
}

impl ScriptList {
    pub(super) fn view(
        &mut self,
        other_rows: usize,
        count: usize,
        open: Option<(&str, usize)>,
    ) -> View {
        let height = self.sidebar.get().height - self.header.get().height - SIDEBAR_PADDING * 2.0;
        let rows = (height / crate::ui::theme::interact_height()).max(0.0) as usize;
        let room = rows.saturating_sub(other_rows).max(MIN_ROOM);
        let mut view = View {
            first: 0,
            room,
            count,
        };
        self.position = self.position.min(view.limit() as f32);
        view.first = self.position.round() as usize;
        let reveal = open.map(|(id, _)| (id.to_owned(), room, count));
        if reveal != self.revealed {
            if let Some((_, entry)) = open {
                let shown = view.revealing(entry);
                if shown != view {
                    view = shown;
                    self.position = view.first as f32;
                }
            }
            self.revealed = reveal;
        }
        view
    }

    pub(super) fn scroll(&mut self, rows: f32, view: View) -> bool {
        let rows = rows.clamp(-view.page(), view.page());
        let before = self.position;
        self.position = (before + rows).clamp(0.0, view.limit() as f32);
        self.position != before
    }

    pub(super) fn reset(&mut self) {
        self.position = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{
        AnyWindowHandle, Bounds, Entity, InputEvent, MouseButton, Point, ScrollDelta, ScrollEvent,
        TestAppContext,
    };

    use super::*;

    fn list(rows: usize) -> ScriptList {
        let list = ScriptList::default();
        let height = crate::ui::theme::interact_height() * rows as f32 + SIDEBAR_PADDING * 2.0;
        list.sidebar.set(size(px(200.0), height));
        list
    }

    #[test]
    fn scripts_take_the_rows_the_other_entries_leave() {
        let view = list(25).view(11, 30, None);
        assert_eq!(view.entries(), 0..13);
        assert!(view.below() && !view.above());
    }

    #[test]
    fn a_list_that_fits_has_no_arrows() {
        let view = list(20).view(11, 9, None);
        assert_eq!(view.entries(), 0..9);
        assert!(!view.below() && !view.above());
    }

    #[test]
    fn a_short_sidebar_still_lists_the_fewest_scripts_at_every_position() {
        let mut list = list(8);
        for position in 0..=20 {
            list.position = position as f32;
            let view = list.view(11, 30, None);
            assert!(view.entries().len() >= MIN_SCRIPTS, "{position}");
        }
        assert_eq!(list.view(11, MIN_SCRIPTS, None).entries(), 0..MIN_SCRIPTS);
    }

    #[test]
    fn paging_shows_every_script_once_and_ends_without_a_down_arrow() {
        let mut list = list(20);
        let mut seen = Vec::new();
        loop {
            let view = list.view(11, 30, None);
            seen.extend(
                view.entries()
                    .filter(|entry| seen.last().is_none_or(|last| entry > last))
                    .collect::<Vec<_>>(),
            );
            if !view.below() {
                assert!(view.above());
                break;
            }
            list.scroll(100.0, view);
        }
        assert_eq!(seen, (0..30).collect::<Vec<_>>());
    }

    #[test]
    fn opening_any_script_brings_it_into_view() {
        for start in [0.0, 10.0, 21.0] {
            for entry in 0..30 {
                let mut list = list(20);
                list.position = start;
                let view = list.view(11, 30, Some(("script", entry)));
                assert!(view.entries().contains(&entry), "{start} {entry}");
            }
        }
    }

    #[test]
    fn scrolling_away_from_the_open_script_is_allowed() {
        let mut list = list(20);
        let view = list.view(11, 30, Some(("script", 0)));
        list.scroll(5.0, view);
        let view = list.view(11, 30, Some(("script", 0)));
        assert!(!view.entries().contains(&0));
    }

    #[test]
    fn a_list_at_its_end_leaves_the_wheel_to_the_sidebar() {
        let mut list = list(8);
        let view = list.view(11, 30, None);
        assert!(!list.scroll(-1.0, view));
        assert!(list.scroll(1.0, view));
        list.position = view.limit() as f32;
        assert!(!list.scroll(1.0, view));
    }

    fn open_sidebar(
        cx: &mut TestAppContext,
        height: Pixels,
    ) -> (AnyWindowHandle, Entity<LoaderApp>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::install(cx, Default::default());
        });
        crate::ui::open_test_window(
            cx,
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: size(px(900.0), height),
                })),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    let mut app = LoaderApp::new(
                        Storage::at(None),
                        Config::from_env(),
                        update::Instance::none(),
                        Wake::default(),
                        None,
                        Chrome::new(cx),
                    );
                    app.auth = Auth::SignedIn(super::super::snapshots::me());
                    many_scripts(&mut app);
                    app
                })
            },
        )
    }

    fn settle(cx: &mut TestAppContext, window: AnyWindowHandle) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update_window(window, |_, window, cx| window.render_frame(cx))
                .unwrap();
        }
    }

    fn wheel_at(position: Point<Pixels>, lines: f32) -> impl Fn(&mut Window, &mut App) {
        move |window: &mut Window, cx: &mut App| {
            let event = ScrollEvent {
                position,
                delta: ScrollDelta::Lines(point(0.0, lines)),
                ..Default::default()
            };
            window.dispatch_event(event.to_platform_input(), cx);
        }
    }

    #[gpui_kit::test]
    fn the_wheel_and_the_arrows_move_the_list_and_settings_stays_in_view(cx: &mut TestAppContext) {
        let (window, app) = open_sidebar(cx, px(900.0));
        let act = |cx: &mut TestAppContext, act: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, window, cx| act(window, cx))
                .unwrap();
            settle(cx, window);
            app.read_with(cx, |app, _| app.chrome.script_list.position)
        };
        assert_eq!(act(cx, &|_, _| {}), 0.0);

        let row_height = crate::ui::theme::interact_height();
        let (rows_height, search) = app.read_with(cx, |app, _| {
            let list = &app.chrome.script_list;
            let height =
                list.sidebar.get().height - list.header.get().height - SIDEBAR_PADDING * 2.0;
            let (search, _) = app.sidebar_search.as_ref().unwrap();
            (height, ElementId::from(("input", search.entity_id())))
        });
        let room = (rows_height / row_height) as usize - 12;
        assert!(room >= MIN_ROOM);
        let (first, settings) = (11, 11 + room);
        let rows_top = cx
            .update_window(window, |_, window, _| {
                let sidebar_bottom = window.find(search).bounds().top() - px(6.0);
                sidebar_bottom - SIDEBAR_PADDING - rows_height
            })
            .unwrap();
        let row = |index: usize| point(px(60.0), rows_top + row_height * (index as f32 + 0.5));
        let wheel = |lines: f32| wheel_at(row(first + 1), lines);
        let click = |index: usize| {
            move |window: &mut Window, cx: &mut App| {
                window.pointer_down(row(index), MouseButton::Left, cx);
                window.pointer_up(row(index), MouseButton::Left, cx);
            }
        };
        assert_eq!(act(cx, &wheel(-1.0)), 1.0);
        assert_eq!(act(cx, &wheel(1.0)), 0.0);
        assert_eq!(act(cx, &click(settings - 1)), (room - 2) as f32);
        assert_eq!(act(cx, &click(first)), 0.0);
        act(cx, &click(settings));
        let page = app.read_with(cx, |app, _| app.page);
        assert_eq!(page, Page::Settings(SettingsTab::System));
    }

    #[gpui_kit::test]
    fn one_section_lists_its_scripts_and_a_search_lists_both(cx: &mut TestAppContext) {
        let (_, app) = open_sidebar(cx, px(900.0));
        app.update(cx, |app, _| {
            for script in app.store.scripts.iter_mut().take(30) {
                script.categories = vec!["quests".into()];
            }
            let listed = |app: &mut LoaderApp, query: &str| {
                let mut nodes = app.left_sidebar_nodes(query);
                app.fit_scripts(&mut nodes, (app.page, None), None);
                Section::ALL.map(|section| {
                    let pick = Some((Page::Store(section), None));
                    nodes
                        .iter()
                        .find(|node| node.pick == pick)
                        .map_or(0, |node| {
                            let entries = node.children.iter();
                            entries.filter(|entry| entry.script.is_some()).count()
                        })
                })
            };
            assert_eq!(listed(app, ""), [10, 0]);
            app.go(Page::Store(Section::Quests), None);
            let [scripts, quests] = listed(app, "");
            assert!(scripts == 0 && quests >= MIN_SCRIPTS);
            app.go(Page::History, None);
            assert_eq!(listed(app, "")[0], 0);
            app.open_script = Some("script-40".into());
            app.go(Page::Script, None);
            assert_eq!(listed(app, ""), [10, 0]);

            assert_eq!(listed(app, "script 30"), [0, 1]);
            assert_eq!(listed(app, "script 3"), [9, 1]);
            app.chrome.script_list.position = 100.0;
            let [scripts, quests] = listed(app, "script");
            assert!(scripts == 10 && quests < 30);
        });
    }

    #[gpui_kit::test]
    fn in_a_scrolling_sidebar_the_wheel_moves_the_list_to_its_end_before_the_sidebar(
        cx: &mut TestAppContext,
    ) {
        let (window, app) = open_sidebar(cx, px(582.0));
        settle(cx, window);
        let row_height = crate::ui::theme::interact_height();
        let (sidebar, header, search) = app.read_with(cx, |app, _| {
            let list = &app.chrome.script_list;
            let (search, _) = app.sidebar_search.as_ref().unwrap();
            (
                list.sidebar.get().height,
                list.header.get().height,
                ElementId::from(("input", search.entity_id())),
            )
        });
        let rows_top = cx
            .update_window(window, |_, window, _| {
                window.find(search).bounds().top() - px(6.0) - sidebar + header + SIDEBAR_PADDING
            })
            .unwrap();
        let script = point(px(60.0), rows_top + row_height * 12.5);
        let act = |cx: &mut TestAppContext, act: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, window, cx| act(window, cx))
                .unwrap();
            settle(cx, window);
            app.read_with(cx, |app, _| {
                (
                    app.chrome.script_list.position,
                    app.page,
                    app.open_script.clone(),
                )
            })
        };
        let click = |window: &mut Window, cx: &mut App| {
            window.pointer_down(script, MouseButton::Left, cx);
            window.pointer_up(script, MouseButton::Left, cx);
        };
        let (mut position, page, _) = act(cx, &click);
        assert_eq!(page, Page::Script);
        let mut moves = 0;
        loop {
            let (moved, ..) = act(cx, &wheel_at(script, -1.0));
            if moved == position {
                break;
            }
            position = moved;
            moves += 1;
            assert!(moves < 100);
        }
        assert!(moves > 0);
        let (_, page, open) = act(cx, &click);
        act(cx, &wheel_at(script, -10.0));
        let (_, page_after, open_after) = act(cx, &click);
        assert_ne!((page_after, open_after), (page, open));
    }
}
