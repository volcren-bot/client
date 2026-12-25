use std::{
    ops::RangeInclusive,
    sync::{
        atomic::{AtomicI32, Ordering},
        Arc,
    },
};

use decode::plugins::Cell;

use super::{
    color::{hues, shades, ColorPicker, HUES_SIZE, SHADE_SIZE},
    controls::{Control, Drag, Face, Font, Image, Label, Tabs},
    script::{op, Code},
    strip::{own_sprite, SpriteKey},
};

const VALUE_TAG: &str = "<col=ffffff>";
const SELECTED_COLOR: i32 = 0xffa82f;
const DIM_COLOR: i32 = 0x9f9f9f;
const WHITE: i32 = 0xffffff;
const BLACK: i32 = 0;
const DARK_LINE: i32 = 0x0e0e0c;
const LIGHT_LINE: i32 = 0x474745;
const TAB_LINE: i32 = 0x5d5848;

const HOVER_SCRIPT: i32 = 244;
const HOVER: i32 = 230;
const CLEAR: i32 = 255;

const UNCHECKED: i32 = 2847;
const CHECKED: i32 = 2848;
const BOX: i32 = 18;

const BACKGROUND: i32 = 297;
const LIST_CLOSED: i32 = 788;
const LIST_OPEN: i32 = 773;
const ARROW: i32 = 16;
const ROW: i32 = 20;
const ROW_SHADES: [i32; 2] = [220, 200];

const TRACK_LEFT: i32 = 2852;
const TRACK_START: i32 = 2853;
const TRACK_STEPS: [i32; 3] = [2861, 2862, 2854];
const TRACK_RIGHT: i32 = 2857;
const TRACK_TIP: i32 = 8;
const KNOB: i32 = 1201;
const PIECE: i32 = 16;

const TAB_END: i32 = 2285;
const TAB_MIDDLE: i32 = 2286;
const SELECTED_TAB_END: i32 = 2283;
const SELECTED_TAB_MIDDLE: i32 = 2284;
const TAB_END_WIDTH: i32 = 20;
const TAB_HEIGHT: i32 = 26;
const TAB_PADDING: i32 = 8;
const LETTER: i32 = 6;

const BUTTON_CORNERS: [i32; 4] = [913, 914, 915, 916];
const BUTTON_SIDES: [i32; 4] = [917, 918, 919, 920];
const CORNER: i32 = 9;
const BUTTON_HEIGHT: i32 = 28;

const SWATCH: i32 = 32;
const MARKER: i32 = 7;
const COLOR_CODE_WIDTH: i32 = 56;

const SCROLL_TRACK: i32 = 792;
const SCROLL_KNOB: i32 = 790;
const SCROLL_KNOB_TOP: i32 = 789;
const SCROLL_KNOB_BOTTOM: i32 = 791;
const SCROLL_WIDTH: i32 = 16;
const SCROLL_KNOB_END: i32 = 5;
const SCROLL_STEP: i32 = 40;

const ITEM_SIZE: [i32; 2] = [36, 32];
const CELL: i32 = 39;
const CELL_SHADE: i32 = 110;
const ITEM_SHADOW: i32 = 0x33_3333;

const MARGIN: i32 = 8;
const GAP: i32 = 4;
const LINE: i32 = 16;

const MAX_TEXT_WIDTH: i32 = 1000;
const NO_LIST: i32 = -1;

static OPEN_LIST: AtomicI32 = AtomicI32::new(NO_LIST);

pub fn close_list() {
    OPEN_LIST.store(NO_LIST, Ordering::Relaxed);
}

static SCROLLED: AtomicI32 = AtomicI32::new(0);
static SCROLL_ROOM: AtomicI32 = AtomicI32::new(0);

pub fn scroll_to_top() {
    SCROLLED.store(0, Ordering::Relaxed);
}

pub fn scroll_by(notches: i32) -> bool {
    let room = SCROLL_ROOM.load(Ordering::Relaxed);
    let before = SCROLLED.load(Ordering::Relaxed);
    let after = (before + notches * SCROLL_STEP).clamp(0, room);
    SCROLLED.store(after, Ordering::Relaxed);
    after != before
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    pub at: i32,
    pub bar: bool,
}

pub fn scrolled(height: i32, draw: impl Fn(Scroll) -> Drawing) -> Drawing {
    let scroll = Scroll {
        at: SCROLLED.load(Ordering::Relaxed),
        bar: SCROLL_ROOM.load(Ordering::Relaxed) > 0,
    };
    let mut drawing = draw(scroll);
    let room = (drawing.height - height).max(0);
    let fits = Scroll {
        at: scroll.at.min(room),
        bar: room > 0,
    };
    if fits != scroll {
        drawing = draw(fits);
        let room = (drawing.height - height).max(0);
        SCROLLED.store(fits.at.min(room), Ordering::Relaxed);
    }
    SCROLL_ROOM.store((drawing.height - height).max(0), Ordering::Relaxed);
    drawing
}

#[derive(Clone, Copy)]
struct Area {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn inset(self, by: i32) -> Self {
        Self {
            left: self.left + by,
            top: self.top + by,
            width: self.width - by * 2,
            height: self.height - by * 2,
        }
    }

    fn middle(self, [width, height]: [i32; 2]) -> Self {
        Self {
            left: self.left + (self.width - width) / 2,
            top: self.top + (self.height - height) / 2,
            width,
            height,
        }
    }
}

#[derive(Clone, Copy)]
struct Hit<'a> {
    action: &'a str,
    name: &'a str,
    hover: bool,
}

struct List {
    area: Area,
    options: Vec<String>,
    selected: usize,
    change: Arc<dyn Fn(usize) + Send + Sync>,
}

pub struct Panel {
    code: Code,
    controls: Vec<Control>,
    component: i32,
    first_control: i32,
    children: i32,
    size: [i32; 2],
    left: i32,
    width: i32,
    top: i32,
    scroll: Scroll,
    lists: i32,
    list: Option<List>,
}

pub struct Drawing {
    pub code: Code,
    pub controls: Vec<Control>,
    pub height: i32,
}

impl Panel {
    pub fn new(component: i32, first_control: i32, size: [i32; 2], scroll: Scroll) -> Self {
        let right = if scroll.bar {
            SCROLL_WIDTH + GAP
        } else {
            MARGIN
        };
        let mut code = Code::default();
        code.int(component).run(op::DELETE_CHILDREN);
        Self {
            code,
            controls: Vec::new(),
            component,
            first_control,
            children: 0,
            size,
            left: MARGIN,
            width: size[0] - MARGIN - right,
            top: GAP - scroll.at,
            scroll,
            lists: 0,
            list: None,
        }
    }

    pub fn finish(mut self) -> Drawing {
        let height = self.top + self.scroll.at + GAP;
        if self.scroll.bar {
            self.scroll_bar(height);
        }
        if let Some(list) = self.list.take() {
            self.options(list);
        }
        Drawing {
            code: self.code,
            controls: self.controls,
            height,
        }
    }

    fn scroll_bar(&mut self, height: i32) {
        let [width, view] = self.size;
        let bar = Area {
            left: width - SCROLL_WIDTH,
            top: 0,
            width: SCROLL_WIDTH,
            height: view,
        };
        let square = Area {
            height: SCROLL_WIDTH,
            ..bar
        };
        let ends = [
            (square, LIST_OPEN, "Scroll up", -1),
            (
                Area {
                    top: view - SCROLL_WIDTH,
                    ..square
                },
                LIST_CLOSED,
                "Scroll down",
                1,
            ),
        ];
        for (area, sprite, action, notches) in ends {
            self.image(area, sprite);
            let hit = Hit {
                action,
                name: "",
                hover: false,
            };
            self.hit(
                area,
                hit,
                click(move || {
                    scroll_by(notches);
                }),
            );
        }
        let track = Area {
            top: SCROLL_WIDTH,
            height: view - SCROLL_WIDTH * 2,
            ..bar
        };
        self.tiled(track, SCROLL_TRACK);
        let room = (height - view).max(1);
        let length = (track.height * view / height.max(view)).max(SCROLL_WIDTH);
        let knob = Area {
            top: track.top + (track.height - length) * self.scroll.at.min(room) / room,
            height: length,
            ..track
        };
        self.tiled(knob, SCROLL_KNOB);
        let end = Area {
            height: SCROLL_KNOB_END,
            ..knob
        };
        self.image(end, SCROLL_KNOB_TOP);
        let bottom = Area {
            top: knob.top + length - SCROLL_KNOB_END,
            ..end
        };
        self.image(bottom, SCROLL_KNOB_BOTTOM);
        let drag = Drag {
            child: self.children,
            knob: [0.0, length as f32 / track.height as f32],
            moved: Arc::new(move |[_, down]| {
                SCROLLED.store((down * room as f32).round() as i32, Ordering::Relaxed)
            }),
        };
        let hit = Hit {
            action: "Scroll",
            name: "",
            hover: false,
        };
        self.hit(track, hit, Control::Drag(drag));
    }

    pub fn title(&mut self, text: &str) {
        let area = self.take(LINE);
        self.text(area, &Label::new(text).font(Font::Bold), true);
    }

    #[cfg(test)]
    pub fn bottom(&self) -> i32 {
        self.top
    }

    pub fn gap(&mut self, height: i32) {
        self.top += height;
    }

    pub fn header(&mut self, label: impl Into<Label>) {
        self.gap(GAP);
        let label = label.into().font(Font::Bold);
        let area = self.take(label.font.line());
        self.text(area, &label, false);
        for color in [DARK_LINE, LIGHT_LINE] {
            let line = self.take(1);
            self.fill(line, color, 0);
        }
        self.gap(GAP / 2);
    }

    pub fn label(&mut self, label: impl Into<Label>) {
        let label = label.into();
        let area = self.take(label.font.line());
        self.text(area, &label, label.centered);
    }

    pub fn value(&mut self, label: &str, value: &str) {
        self.label(format!("{label}: {VALUE_TAG}{value}"));
    }

    pub fn color_picker(
        &mut self,
        picker: &'static ColorPicker,
        name: &str,
        color: i32,
        change: impl Fn(i32) + Send + Sync + 'static,
    ) {
        let picked = picker.showing(color);
        let change = Arc::new(change);
        let row = self.take(SHADE_SIZE[1]);
        let whole = SHADE_SIZE[0] + GAP * 2 + HUES_SIZE[0] + GAP * 3 + COLOR_CODE_WIDTH;
        let shade = Area {
            left: row.left + (row.width - whole) / 2,
            width: SHADE_SIZE[0],
            ..row
        };
        let step = picked.hue_step();
        self.image(
            shade,
            own_sprite(SpriteKey::Shades(step), SHADE_SIZE, || shades(step)),
        );
        self.rectangle(shade, DARK_LINE, false, 0);
        let across = (picked.saturation * (shade.width - 1) as f32).round() as i32;
        let down = ((1.0 - picked.value) * (shade.height - 1) as f32).round() as i32;
        self.marker(Area {
            left: shade.left + across - MARKER / 2,
            top: shade.top + down - MARKER / 2,
            width: MARKER,
            height: MARKER,
        });
        let changed = change.clone();
        self.drag(shade, name, move |[across, down]| {
            changed(picker.pick(|color| {
                color.saturation = across;
                color.value = 1.0 - down;
            }))
        });

        let bar = Area {
            left: shade.left + shade.width + GAP * 2,
            width: HUES_SIZE[0],
            ..row
        };
        self.image(bar, own_sprite(SpriteKey::Hues, HUES_SIZE, hues));
        self.rectangle(bar, DARK_LINE, false, 0);
        let down = (picked.hue * (bar.height - 1) as f32).round() as i32;
        self.marker(Area {
            left: bar.left - 2,
            top: bar.top + down - 2,
            width: bar.width + 4,
            height: 5,
        });
        self.drag(bar, name, move |[_, down]| {
            change(picker.pick(|color| color.hue = down))
        });

        let swatch = Area {
            left: bar.left + bar.width + GAP * 3,
            width: SWATCH,
            height: SWATCH,
            ..row
        };
        self.fill(swatch, color, 0);
        self.rectangle(swatch, DARK_LINE, false, 0);
        let code = Area {
            top: swatch.top + SWATCH + GAP,
            width: COLOR_CODE_WIDTH,
            height: LINE,
            ..swatch
        };
        self.text(code, &Label::new(format!("#{color:06X}")), false);
        self.gap(GAP);
    }

    fn marker(&mut self, area: Area) {
        self.rectangle(area, BLACK, false, 0);
        self.rectangle(area.inset(1), WHITE, false, 0);
    }

    fn drag(&mut self, area: Area, name: &str, moved: impl Fn([f32; 2]) + Send + Sync + 'static) {
        let drag = Drag {
            child: self.children,
            knob: [0.0, 0.0],
            moved: Arc::new(moved),
        };
        let hit = Hit {
            action: "Pick",
            name,
            hover: false,
        };
        self.hit(area, hit, Control::Drag(drag));
    }

    pub fn columns(&mut self, count: i32, mut draw: impl FnMut(&mut Self, i32)) {
        let (left, width, top) = (self.left, self.width, self.top);
        let column = (width - GAP * (count - 1)) / count;
        let mut bottom = top;
        for index in 0..count {
            self.left = left + (column + GAP) * index;
            self.width = column;
            self.top = top;
            draw(self, index);
            bottom = bottom.max(self.top);
        }
        (self.left, self.width, self.top) = (left, width, bottom);
    }

    pub fn checkbox(
        &mut self,
        label: impl Into<Label>,
        checked: bool,
        change: impl Fn(bool) + Send + Sync + 'static,
    ) {
        let label = label.into();
        let area = self.take(BOX);
        let sprite = if checked { CHECKED } else { UNCHECKED };
        self.image(Area { width: BOX, ..area }, sprite);
        let indent = BOX + GAP;
        let beside = Area {
            left: area.left + indent,
            width: area.width - indent,
            ..area
        };
        self.text(beside, &label, false);
        let hit = Hit {
            action: if checked { "Turn off" } else { "Turn on" },
            name: &label.text,
            hover: false,
        };
        self.hit(area, hit, click(move || change(!checked)));
    }

    pub fn button(&mut self, face: Face, name: &str, press: impl Fn() + Send + Sync + 'static) {
        let area = self.take(BUTTON_HEIGHT);
        self.tiled(area.inset(1), BACKGROUND);
        let (right, bottom) = (area.width - CORNER, area.height - CORNER);
        let place = |left, top, width, height| Area {
            left: area.left + left,
            top: area.top + top,
            width,
            height,
        };
        let (across, down) = (right - CORNER, bottom - CORNER);
        let sides = [
            place(0, CORNER, CORNER, down),
            place(CORNER, 0, across, CORNER),
            place(right, CORNER, CORNER, down),
            place(CORNER, bottom, across, CORNER),
        ];
        for (side, sprite) in sides.into_iter().zip(BUTTON_SIDES) {
            self.tiled(side, sprite);
        }
        let corners = [[0, 0], [right, 0], [0, bottom], [right, bottom]];
        for ([left, top], sprite) in corners.into_iter().zip(BUTTON_CORNERS) {
            self.image(place(left, top, CORNER, CORNER), sprite);
        }
        self.face(area, &face);
        let hit = Hit {
            action: "Select",
            name,
            hover: true,
        };
        self.hit(area, hit, click(press));
        self.gap(GAP);
    }

    pub fn dropdown(
        &mut self,
        name: &str,
        options: &[&str],
        selected: usize,
        change: impl Fn(usize) + Send + Sync + 'static,
    ) {
        let id = self.lists;
        self.lists += 1;
        let open = OPEN_LIST.load(Ordering::Relaxed) == id;
        let area = self.take(ROW);
        self.framed(area);
        let arrow = Area {
            left: area.left + area.width - ARROW - 2,
            top: area.top + 2,
            width: ARROW,
            height: ARROW,
        };
        self.image(arrow, if open { LIST_OPEN } else { LIST_CLOSED });
        let text = Area {
            width: area.width - ARROW - 4,
            ..area
        };
        let shown = options.get(selected).copied().unwrap_or_default();
        self.text(text, &shown.into(), true);
        let hit = Hit {
            action: "Select",
            name,
            hover: true,
        };
        self.hit(
            area,
            hit,
            click(move || OPEN_LIST.store(id, Ordering::Relaxed)),
        );
        if open {
            self.list = Some(List {
                area,
                options: options.iter().map(|&option| option.into()).collect(),
                selected,
                change: Arc::new(change),
            });
        }
        self.gap(GAP);
    }

    pub fn slider(
        &mut self,
        name: &str,
        range: RangeInclusive<i32>,
        value: i32,
        change: impl Fn(i32) + Send + Sync + 'static,
    ) {
        let area = self.take(PIECE);
        let room = ((area.width - TRACK_TIP * 2) / PIECE).max(1);
        let cuts_a_notch = room % TRACK_STEPS.len() as i32 == 2;
        let pieces = room - i32::from(cuts_a_notch);
        let track = Area {
            left: area.left + TRACK_TIP,
            width: pieces * PIECE,
            ..area
        };
        let cap = |left| Area {
            left,
            width: PIECE,
            ..track
        };
        self.image(cap(track.left - PIECE), TRACK_LEFT);
        for piece in 0..pieces {
            let sprite = match piece {
                0 => TRACK_START,
                _ => TRACK_STEPS[(piece as usize - 1) % TRACK_STEPS.len()],
            };
            let at = Area {
                left: track.left + piece * PIECE,
                width: PIECE,
                ..track
            };
            self.image(at, sprite);
        }
        self.image(cap(track.left + track.width), TRACK_RIGHT);
        let (low, high) = (*range.start(), *range.end());
        let along = (value.clamp(low, high) - low) as f32 / (high - low).max(1) as f32;
        let knob = Area {
            left: track.left + (along * (track.width - PIECE) as f32).round() as i32,
            width: PIECE,
            ..area
        };
        self.image(knob, KNOB);
        let last = AtomicI32::new(value);
        let drag = Drag {
            child: self.children,
            knob: [PIECE as f32 / track.width as f32, 0.0],
            moved: Arc::new(move |[across, _]| {
                let value = low + (across * (high - low) as f32).round() as i32;
                if last.swap(value, Ordering::Relaxed) != value {
                    change(value);
                }
            }),
        };
        let hit = Hit {
            action: "Adjust",
            name,
            hover: false,
        };
        self.hit(track, hit, Control::Drag(drag));
        self.gap(GAP);
    }

    pub fn tabs(
        &mut self,
        tabs: &'static Tabs,
        faces: &[(&str, Face)],
        change: impl Fn(usize) + Send + Sync + 'static,
    ) -> usize {
        let selected = tabs.selected().min(faces.len().saturating_sub(1));
        self.tab_row(faces, selected, move |index| {
            tabs.select(index);
            change(index);
        });
        selected
    }

    pub fn tab_row(
        &mut self,
        faces: &[(&str, Face)],
        selected: usize,
        change: impl Fn(usize) + Send + Sync + 'static,
    ) {
        self.gap(GAP);
        let area = self.take(TAB_HEIGHT);
        let change = Arc::new(change);
        let weights: Vec<i32> = faces.iter().map(|(_, face)| tab_weight(face)).collect();
        let total: i32 = weights.iter().sum();
        let mut before = 0;
        for (index, (name, face)) in faces.iter().enumerate() {
            let left = area.width * before / total;
            before += weights[index];
            let right = area.width * before / total;
            let tab = Area {
                left: area.left + left,
                width: right - left - 1,
                ..area
            };
            let current = index == selected;
            self.tab(tab, current);
            self.face(tab, face);
            if !current {
                let under = Area {
                    top: tab.top + tab.height - 1,
                    width: right - left,
                    height: 1,
                    ..tab
                };
                self.fill(under, TAB_LINE, 0);
                let hit = Hit {
                    action: "Open",
                    name,
                    hover: true,
                };
                let change = change.clone();
                self.hit(
                    tab,
                    hit,
                    click(move || {
                        scroll_to_top();
                        change(index);
                    }),
                );
            }
        }
        self.gap(GAP);
    }

    pub fn item(&mut self, item: &Cell, text: &str) {
        let area = self.take(ITEM_SIZE[1]);
        self.item_image(
            Area {
                width: ITEM_SIZE[0],
                ..area
            },
            item,
        );
        let indent = ITEM_SIZE[0] + GAP;
        let line = Area {
            left: area.left + indent,
            width: area.width - indent,
            height: LINE,
            ..area
        };
        let second = Area {
            top: line.top + LINE,
            ..line
        };
        let title = Label::new(item.name.as_str()).color(item.color.unwrap_or(WHITE));
        self.text(line, &title, false);
        self.text(second, &Label::new(text).font(Font::Small), false);
        self.gap(GAP);
    }

    pub fn grid(&mut self, cells: &[Cell], change: impl Fn(usize) + Send + Sync + 'static) {
        let columns = (self.width / CELL).max(1);
        let rows = (cells.len() as i32 + columns - 1) / columns;
        let area = self.take(rows * CELL);
        let left = area.left + (area.width - columns * CELL) / 2;
        let change = Arc::new(change);
        for (index, cell) in cells.iter().enumerate() {
            let place = index as i32;
            let whole = Area {
                left: left + place % columns * CELL,
                top: area.top + place / columns * CELL,
                width: CELL,
                height: CELL,
            }
            .inset(1);
            if let Some(color) = cell.color {
                self.fill(whole, color, CELL_SHADE);
            }
            self.item_image(whole.middle(ITEM_SIZE), cell);
            let change = change.clone();
            let hit = Hit {
                action: "Select",
                name: &cell.name,
                hover: true,
            };
            self.hit(whole, hit, click(move || change(index)));
        }
        self.gap(GAP);
    }

    fn item_image(&mut self, area: Area, item: &Cell) {
        if self.outside(area) {
            return;
        }
        self.create(op::GRAPHIC, area);
        self.code
            .ints(&[item.id, item.count])
            .run(op::SET_ITEM)
            .int(1)
            .run(op::SET_OUTLINE)
            .int(ITEM_SHADOW)
            .run(op::SET_SPRITE_SHADOW);
    }

    fn tab(&mut self, area: Area, current: bool) {
        if self.outside(area) {
            return;
        }
        let (end, middle) = if current {
            (SELECTED_TAB_END, SELECTED_TAB_MIDDLE)
        } else {
            (TAB_END, TAB_MIDDLE)
        };
        let inner = Area {
            left: area.left + TAB_END_WIDTH,
            width: area.width - TAB_END_WIDTH * 2,
            ..area
        };
        self.tiled(inner, middle);
        let cap = Area {
            width: TAB_END_WIDTH,
            ..area
        };
        self.image(cap, end);
        self.image(
            Area {
                left: area.left + area.width - TAB_END_WIDTH,
                ..cap
            },
            end,
        );
        self.code.int(1).run(op::SET_FLIPPED);
    }

    fn options(&mut self, list: List) {
        let whole = Area {
            left: 0,
            top: 0,
            width: self.size[0],
            height: self.size[1],
        };
        let hit = Hit {
            action: "Close",
            name: "",
            hover: false,
        };
        self.hit(whole, hit, click(|| {}));
        let height = list.options.len() as i32 * ROW + 2;
        let below = list.area.top + list.area.height;
        let top = if below + height <= self.size[1] {
            below
        } else if height <= list.area.top {
            list.area.top - height
        } else {
            (self.size[1] - height).max(0)
        };
        let area = Area {
            top,
            height,
            ..list.area
        };
        self.framed(area);
        for (index, option) in list.options.into_iter().enumerate() {
            let row = Area {
                left: area.left + 1,
                top: area.top + 1 + index as i32 * ROW,
                width: area.width - 2,
                height: ROW,
            };
            let shade = ROW_SHADES[index % ROW_SHADES.len()];
            self.fill(row, WHITE, shade);
            if index == list.selected {
                self.text(row, &Label::new(option).color(DIM_COLOR), true);
                continue;
            }
            let change = list.change.clone();
            self.text(row, &Label::new(option.as_str()), true);
            let hit = Hit {
                action: "Select",
                name: &option,
                hover: true,
            };
            self.hit(row, hit, click(move || change(index)));
        }
    }

    fn take(&mut self, height: i32) -> Area {
        let area = Area {
            left: self.left,
            top: self.top,
            width: self.width,
            height,
        };
        self.top += height;
        area
    }

    fn outside(&self, area: Area) -> bool {
        area.top >= self.size[1] || area.top + area.height <= 0
    }

    fn create(&mut self, kind: i32, area: Area) {
        self.code
            .create(self.component, kind, self.children)
            .size([area.width, area.height], [0, 0])
            .position([area.left, area.top], [0, 0]);
        self.children += 1;
    }

    fn image(&mut self, area: Area, sprite: i32) {
        if self.outside(area) {
            return;
        }
        self.create(op::GRAPHIC, area);
        self.code.int(sprite).run(op::SET_GRAPHIC);
    }

    fn tiled(&mut self, area: Area, sprite: i32) {
        if self.outside(area) {
            return;
        }
        self.image(area, sprite);
        self.code.int(1).run(op::SET_TILED);
    }

    fn rectangle(&mut self, area: Area, color: i32, filled: bool, transparency: i32) {
        if self.outside(area) {
            return;
        }
        self.create(op::RECTANGLE, area);
        self.code
            .int(color)
            .run(op::SET_COLOR)
            .int(filled as i32)
            .run(op::SET_FILLED)
            .int(transparency)
            .run(op::SET_TRANSPARENCY);
    }

    fn fill(&mut self, area: Area, color: i32, transparency: i32) {
        self.rectangle(area, color, true, transparency);
    }

    fn framed(&mut self, area: Area) {
        self.tiled(area, BACKGROUND);
        self.rectangle(area, DARK_LINE, false, 0);
        self.rectangle(area.inset(1), LIGHT_LINE, false, 0);
    }

    fn text(&mut self, area: Area, label: &Label, centered: bool) {
        if self.outside(area) {
            return;
        }
        self.create(op::TEXT, area);
        self.code
            .string(&label.text)
            .run(op::SET_TEXT)
            .int(label.font.id())
            .run(op::SET_FONT)
            .int(label.color)
            .run(op::SET_COLOR)
            .ints(&[centered as i32, 1, 0])
            .run(op::SET_TEXT_ALIGN)
            .int(label.shadow as i32)
            .run(op::SET_TEXT_SHADOW);
    }

    fn face(&mut self, area: Area, face: &Face) {
        if self.outside(area) {
            return;
        }
        let (Image { sprite, size }, label) = match (face.image, &face.label) {
            (Some(image), Some(label)) => (image, label),
            (Some(image), None) => return self.image(area.middle(image.size), image.sprite),
            (None, Some(label)) => return self.text(area, label, true),
            (None, None) => return,
        };
        let indent = size[0] + GAP;
        let icon = area.middle([indent, size[1]]);
        self.image(
            Area {
                width: size[0],
                ..icon
            },
            sprite,
        );
        self.beside_center(icon.left, icon.top, label);
        let beside = Area {
            left: icon.left + indent,
            ..area
        };
        self.text(beside, label, false);
        self.beside_center(beside.left, beside.top, label);
    }

    fn beside_center(&mut self, left: i32, top: i32, label: &Label) {
        self.code
            .int(left)
            .string(&label.text)
            .ints(&[MAX_TEXT_WIDTH, label.font.id()])
            .run(op::TEXT_WIDTH)
            .int(2)
            .run(op::DIVIDE)
            .run(op::SUBTRACT)
            .ints(&[top, 0, 0])
            .run(op::SET_POSITION);
    }

    fn hit(&mut self, area: Area, hit: Hit, control: Control) {
        if self.outside(area) {
            return;
        }
        let child = self.children;
        self.fill(area, if hit.hover { WHITE } else { BLACK }, CLEAR);
        self.code.int(1).run(op::SET_BLOCKS_CLICKS);
        self.code.name(hit.name).action(hit.action);
        if hit.hover {
            for (transparency, event) in [(HOVER, op::ON_MOUSE_ENTER), (CLEAR, op::ON_MOUSE_LEAVE)]
            {
                self.code
                    .ints(&[HOVER_SCRIPT, self.component, child, transparency, -1])
                    .string("iiii")
                    .run(event);
            }
        }
        self.code
            .on_click(self.first_control + self.controls.len() as i32);
        self.controls.push(control);
    }
}

fn tab_weight(face: &Face) -> i32 {
    let image = face.image.map_or(0, |image| image.size[0] + GAP);
    let text = face
        .label
        .as_ref()
        .map_or(0, |label| label.text.len() as i32 * LETTER);
    image + text + TAB_PADDING
}

fn click(press: impl Fn() + Send + Sync + 'static) -> Control {
    Control::Click(Arc::new(press))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn panel() -> Panel {
        Panel::new(1, 100, [264, 480], Scroll::default())
    }

    fn press(drawing: &Drawing, index: usize) {
        match &drawing.controls[index] {
            Control::Click(press) => press(),
            Control::Drag(drag) => (drag.moved)([1.0, 1.0]),
        }
    }

    #[test]
    fn every_control_calls_back_with_its_new_value() {
        static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());
        static TABS: Tabs = Tabs::new();
        let call = |what: String| CALLS.lock().unwrap().push(what);
        let draw = || {
            let mut panel = panel();
            let page = panel.tabs(
                &TABS,
                &[("a", Face::text("a")), ("b", Face::text("b"))],
                move |tab| call(format!("tab {tab}")),
            );
            panel.checkbox("box", true, move |on| call(format!("box {on}")));
            panel.button(Face::text("go"), "go", move || call("button".into()));
            panel.slider("slide", 0..=9, 3, move |value| {
                call(format!("slide {value}"))
            });
            panel.dropdown("list", &["x", "y", "z"], 1, move |option| {
                call(format!("list {option}"))
            });
            (page, panel.finish())
        };
        close_list();
        let (page, drawing) = draw();
        assert_eq!((page, drawing.controls.len()), (0, 5));
        for index in 0..5 {
            press(&drawing, index);
        }
        let (page, opened) = draw();
        assert_eq!((page, opened.controls.len()), (1, 5 + 1 + 2));
        press(&opened, 7);
        close_list();
        assert_eq!(draw().1.controls.len(), 5);
        assert_eq!(
            *CALLS.lock().unwrap(),
            ["tab 1", "box false", "button", "slide 9", "list 2"]
        );
    }

    #[test]
    fn a_long_panel_scrolls_and_draws_only_what_shows() {
        static PICKED: AtomicI32 = AtomicI32::new(-1);
        let cell = Cell {
            id: 995,
            count: 2,
            name: "Coins".into(),
            color: None,
        };
        let draw = |rows: usize| {
            let cells = vec![cell.clone(); rows * 6];
            scrolled(480, move |scroll| {
                let mut panel = Panel::new(1, 100, [264, 480], scroll);
                panel.grid(&cells, |index| {
                    PICKED.store(index as i32, Ordering::Relaxed)
                });
                panel.finish()
            })
        };
        assert!(!scroll_by(1));
        assert_eq!(draw(3).controls.len(), 18);
        let first = draw(60);
        assert!(first.height > 480 && first.controls.len() < 6 * 14 + 3);
        press(&first, first.controls.len() - 1);
        press(&draw(60), 0);
        let last = draw(60);
        assert!(PICKED.load(Ordering::Relaxed) > 200);
        assert_eq!(last.height, first.height);
        assert!(!scroll_by(1) && scroll_by(-1));
        assert_eq!(draw(3).controls.len(), 18);
        assert!(!scroll_by(1));
    }

    #[test]
    fn columns_share_the_width_and_end_at_the_longest() {
        let mut panel = panel();
        let (width, top) = (panel.width, panel.top);
        panel.columns(2, |panel, column| {
            assert_eq!(panel.top, top);
            assert_eq!(panel.width, (width - GAP) / 2);
            for _ in 0..=column {
                panel.label("line");
            }
        });
        assert_eq!((panel.width, panel.top), (width, top + LINE * 2));
    }
}
