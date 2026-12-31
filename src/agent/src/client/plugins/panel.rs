use std::{
    ops::RangeInclusive,
    sync::{
        atomic::{AtomicI32, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};

use decode::plugins::{ButtonStyle, Cell, Column, Part, Row};
use ipc::plugins::MAX_TEXT;

use super::{
    color::{hues, shades, ColorPicker, HUES_SIZE, SHADE_SIZE},
    controls::{Control, Drag, Face, Font, Image, Label, Tabs, TEXT_COLOR},
    flame,
    format::grouped,
    raised::{self, Sign},
    script::{op, Code},
    strip::{own_sprite, SpriteKey},
    typing::{self, Change, Edit},
    wordmark,
};

mod native;

pub use native::{Amount, Entry, IconButton, Slot, Tracker, TrackerBar};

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
const LIST_ICON: [i32; 2] = [13, 13];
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

const EDIT_PADDING: i32 = 5;
const EDIT_HEIGHT: i32 = 22;
const EDIT_LETTER: i32 = 8;
const LABEL_ROOM: i32 = 60;
const NUMBER_WIDTH: i32 = 84;
const STEP_WIDTH: i32 = 22;
const CARET_HEIGHT: i32 = 14;
const SELECTED_SHADE: i32 = 140;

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
const SPRITE_SIZE: [i32; 2] = [25, 25];
const CELL: i32 = 39;
const CELL_SHADE: i32 = 110;
const ITEM_SHADOW: i32 = 0x33_3333;
const COUNT_COLOR: i32 = 0xffff00;
const COUNT_STEPS: [(i32, i32, &str, i32); 2] = [
    (10_000_000, 1_000_000, "M", 0x00ff80),
    (100_000, 1_000, "K", WHITE),
];
const COUNT_HEIGHT: i32 = 12;

const PARAGRAPH_LETTERS: usize = 44;
const NOTE_LETTERS: usize = 38;
const NUMBER_ROOM: i32 = 24;
const PICTURE_WIDTH: i32 = 16;
const PICTURE_GAP: i32 = 2;
const BARRED_COLOR: i32 = 0x3e_3529;
const BARRED_CLEARNESS: i32 = 90;
const DETAIL_LETTER: i32 = 5;

const TOOLTIP_LETTERS: usize = 32;
const TOOLTIP_LINE: i32 = 14;
const TOOLTIP_PADDING: i32 = 3;
const TOOLTIP_SHADE: i32 = 64;

const MARGIN: i32 = 8;
const GAP: i32 = 4;
const BOX_PADDING: i32 = 6;
const BOX_SHADE: i32 = 215;
const MIN_BOX_HEIGHT: i32 = 100;
const FLAME_ROOM: i32 = 600;
const WINDOW_CORNERS: [i32; 4] = [310, 311, 312, 313];
const WINDOW_CORNER: [i32; 2] = [25, 30];
const WINDOW_SIDES: [i32; 4] = [172, 314, 315, 173];
const WINDOW_SIDE: i32 = 36;
const WINDOW_OUTSIDE: i32 = 15;
const WINDOW_DIVIDER: i32 = 2546;
const WINDOW_TITLE: i32 = 40;
const WINDOW_PADDING: i32 = 14;
const WINDOW_BUTTON: [i32; 2] = [80, 26];
const DIMMED: i32 = 110;
const YES_COLOR: i32 = 0x0d_c10d;
const TABLE_ROW: i32 = 18;
const RIGHT: i32 = 2;
const STRIPE_SHADE: i32 = 244;
pub const TAB_MARGIN: i32 = 12;
const COLUMN_GAP: i32 = 8;
const HEADER_GAP: i32 = 8;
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
    boxes().clear();
}

#[derive(Default)]
struct BoxScroll {
    at: i32,
    room: i32,
    stops: Vec<i32>,
    child: Option<i32>,
}

impl BoxScroll {
    fn last(&self) -> i32 {
        let last = self.stops.iter().find(|&&stop| stop >= self.room);
        last.copied().unwrap_or(self.room)
    }

    fn nearest(&self, wanted: i32) -> i32 {
        let stops = self.stops.iter().copied().chain([0, self.last()]);
        stops
            .filter(|&stop| stop <= self.last())
            .min_by_key(|stop| stop.abs_diff(wanted))
            .unwrap_or(0)
    }

    fn step(&self, notches: i32) -> i32 {
        let wanted = self.at + notches * SCROLL_STEP;
        let mut stops = self.stops.iter().copied();
        if notches > 0 {
            let next = stops.find(|&stop| stop >= wanted);
            next.unwrap_or(self.room).min(self.last())
        } else {
            stops.rfind(|&stop| stop <= wanted).unwrap_or(0)
        }
    }
}

static BOXES: Mutex<Vec<BoxScroll>> = Mutex::new(Vec::new());

fn boxes() -> MutexGuard<'static, Vec<BoxScroll>> {
    BOXES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn place_box(index: usize, stops: Vec<i32>, room: i32, child: Option<i32>) -> i32 {
    let mut boxes = boxes();
    if boxes.len() <= index {
        boxes.resize_with(index + 1, BoxScroll::default);
    }
    let scroll = &mut boxes[index];
    (scroll.stops, scroll.room, scroll.child) = (stops, room, child);
    scroll.at = scroll.nearest(scroll.at);
    scroll.at
}

fn move_box(index: usize, place: impl Fn(&BoxScroll) -> i32) -> bool {
    boxes().get_mut(index).is_some_and(|scroll| {
        let to = place(scroll);
        std::mem::replace(&mut scroll.at, to) != to
    })
}

fn drag_box(index: usize, at: i32) {
    move_box(index, |scroll| scroll.nearest(at));
}

pub fn scroll_box(index: usize, notches: i32) -> bool {
    move_box(index, |scroll| scroll.step(notches))
}

pub fn box_children() -> Vec<(usize, i32)> {
    let boxes = boxes();
    let children = boxes.iter().enumerate();
    children
        .filter_map(|(index, scroll)| Some((index, scroll.child?)))
        .collect()
}

pub fn scroll_by(notches: i32) -> bool {
    let room = SCROLL_ROOM.load(Ordering::Relaxed);
    let before = SCROLLED.load(Ordering::Relaxed);
    let after = (before + notches * SCROLL_STEP).clamp(0, room);
    SCROLLED.store(after, Ordering::Relaxed);
    after != before
}

pub fn scrolled(height: i32, draw: impl Fn(i32) -> Drawing) -> Drawing {
    for scroll in boxes().iter_mut() {
        scroll.child = None;
    }
    let scroll = SCROLLED.load(Ordering::Relaxed);
    let mut drawing = draw(scroll);
    let room = (drawing.height - height).max(0);
    if scroll > room {
        drawing = draw(room);
        SCROLLED.store(room, Ordering::Relaxed);
    }
    SCROLL_ROOM.store(room, Ordering::Relaxed);
    drawing
}

#[derive(Clone, Copy)]
pub struct Area {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Area {
    pub fn contains(self, [x, y]: [i32; 2]) -> bool {
        (self.left..self.left + self.width).contains(&x)
            && (self.top..self.top + self.height).contains(&y)
    }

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

fn count_label(count: i32) -> Label {
    let (text, color) = COUNT_STEPS.iter().find(|(from, ..)| count >= *from).map_or(
        (count.to_string(), COUNT_COLOR),
        |(_, unit, sign, color)| (format!("{}{sign}", count / unit), *color),
    );
    Label::new(text).font(Font::Small).color(color)
}

fn plain(text: &str) -> String {
    text.chars()
        .map(|letter| match letter {
            '<' => "<lt>".into(),
            '>' => "<gt>".into(),
            letter => letter.to_string(),
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Row(usize),
    Column(usize),
}

fn colored(parts: &[Part]) -> String {
    parts
        .iter()
        .map(|part| match part.color {
            Some(color) => format!("<col={color:06x}>{}</col>", plain(&part.text)),
            None => plain(&part.text),
        })
        .collect()
}

fn split_at_caret(text: &str, caret: usize, area: Area) -> [&str; 2] {
    let room = (area.width / EDIT_LETTER).max(1) as usize;
    let start = caret.saturating_sub(room);
    [
        &text[start..caret],
        &text[caret..text.len().min(start + room)],
    ]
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
    scroll: i32,
    rail: Area,
    lists: i32,
    list: Option<List>,
    boxes: usize,
    view: Option<[i32; 2]>,
    measured: Option<Vec<i32>>,
    areas: Vec<Area>,
    pointed: Option<[i32; 2]>,
    last: Option<Area>,
    tooltip: Option<(Area, String)>,
}

pub struct Drawing {
    pub code: Code,
    pub controls: Vec<Control>,
    pub areas: Vec<Area>,
    pub height: i32,
}

impl Panel {
    pub fn new(component: i32, first_control: i32, size: [i32; 2], scroll: i32) -> Self {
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
            width: size[0] - MARGIN - SCROLL_WIDTH - GAP,
            top: GAP - scroll,
            scroll,
            rail: Area {
                left: size[0] - SCROLL_WIDTH - 1,
                top: 1,
                width: SCROLL_WIDTH,
                height: size[1] - 2,
            },
            lists: 0,
            list: None,
            boxes: 0,
            view: None,
            measured: None,
            areas: Vec::new(),
            pointed: None,
            last: None,
            tooltip: None,
        }
    }

    pub fn point(&mut self, mouse: Option<[i32; 2]>, apart: bool) {
        self.pointed = mouse.filter(|_| apart);
    }

    pub fn tooltip(&mut self, text: &str) {
        if let Some(area) = self.last {
            self.explain(area, text);
        }
    }

    fn explain(&mut self, area: Area, text: &str) {
        if self.outside(area) {
            return;
        }
        self.fill(area, BLACK, CLEAR);
        self.code.game_tooltip(text);
        self.explain_apart(area, text);
    }

    fn explain_apart(&mut self, area: Area, text: &str) {
        if !self.outside(area) && self.pointed.is_some_and(|at| area.contains(at)) {
            self.tooltip = Some((area, text.to_owned()));
        }
    }

    fn draw_tooltip(&mut self, over: Area, text: &str) {
        let lines: Vec<String> = text
            .lines()
            .flat_map(|line| wrapped(line, TOOLTIP_LETTERS))
            .collect();
        let height = lines.len() as i32 * TOOLTIP_LINE + TOOLTIP_PADDING * 2;
        let below = over.top + over.height + GAP;
        let above = over.top - GAP - height;
        let letters = lines.iter().map(String::len).max().unwrap_or(0) as i32;
        let width = (letters * LETTER + TOOLTIP_PADDING * 2).min(self.width);
        let area = Area {
            left: over.left.min(self.left + self.width - width).max(self.left),
            width,
            top: if below + height <= self.size[1] {
                below
            } else {
                above
            },
            height,
        };
        self.rectangle(area, DARK_LINE, false, TOOLTIP_SHADE);
        self.rectangle(area.inset(1), LIGHT_LINE, false, TOOLTIP_SHADE);
        self.tiled(area.inset(2), BACKGROUND);
        self.code.int(TOOLTIP_SHADE).run(op::SET_TRANSPARENCY);
        let label = Label::new(lines.join("<br>")).color(WHITE);
        self.text(area.inset(TOOLTIP_PADDING), &label, false);
    }

    pub fn finish(mut self) -> Drawing {
        let height = self.top + self.scroll + GAP;
        let step = |_, notches| {
            scroll_by(notches);
        };
        let drag = |_, at| SCROLLED.store(at, Ordering::Relaxed);
        let content = height - self.size[1] + self.rail.height;
        self.scroll_bar(self.rail, content, self.scroll, step, drag, 0);
        if let Some(list) = self.list.take() {
            self.options(list);
        } else if let Some((over, text)) = self.tooltip.take() {
            self.draw_tooltip(over, &text);
        }
        Drawing {
            code: self.code,
            controls: self.controls,
            areas: self.areas,
            height,
        }
    }

    fn scroll_bar(
        &mut self,
        bar: Area,
        height: i32,
        at: i32,
        step: fn(usize, i32),
        drag: fn(usize, i32),
        index: usize,
    ) {
        let view = bar.height;
        let square = Area {
            height: SCROLL_WIDTH,
            ..bar
        };
        let ends = [
            (square, LIST_OPEN, "Scroll up", -1),
            (
                Area {
                    top: bar.top + view - SCROLL_WIDTH,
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
            self.hit(area, hit, click(move || step(index, notches)));
        }
        let track = Area {
            top: bar.top + SCROLL_WIDTH,
            height: view - SCROLL_WIDTH * 2,
            ..bar
        };
        self.tiled(track, SCROLL_TRACK);
        let room = (height - view).max(1);
        let length = (track.height * view / height.max(view)).max(SCROLL_WIDTH);
        let knob = Area {
            top: track.top + (track.height - length) * at.min(room) / room,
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
            moved: Arc::new(move |[_, down]| drag(index, (down * room as f32).round() as i32)),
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

    pub fn logo(&mut self) {
        self.gap(GAP);
        if self.size[1] >= FLAME_ROOM {
            self.picture(SpriteKey::Flame, flame::SIZE, flame::pixels);
            self.gap(GAP);
        }
        self.picture(SpriteKey::Wordmark, wordmark::SIZE, wordmark::pixels);
        self.gap(GAP);
    }

    fn picture(&mut self, key: SpriteKey, size: [i32; 2], pixels: fn() -> Vec<u32>) {
        let bordered = size.map(|side| side + 2);
        let [width, height] = bordered;
        let row = self.take(height);
        let area = Area {
            left: row.left + (row.width - width) / 2,
            width,
            ..row
        };
        let sprite = own_sprite(key, bordered, || raised::bordered(size, &pixels()));
        self.image(area, sprite);
    }

    #[cfg(test)]
    pub fn bottom(&self) -> i32 {
        self.top
    }

    pub fn room(&self) -> i32 {
        self.size[1] - self.top - self.scroll - GAP * 2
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
        self.gap(HEADER_GAP);
    }

    pub fn label(&mut self, label: impl Into<Label>) {
        let label = label.into();
        let area = self.take(label.font.line());
        self.text(area, &label, label.centered);
        self.last = (!self.outside(area)).then_some(area);
    }

    pub fn paragraph(&mut self, label: Label) {
        for line in wrapped(&label.text, PARAGRAPH_LETTERS) {
            self.label(Label {
                text: line,
                font: Font::Small,
                ..label
            });
        }
    }

    pub fn note(&mut self, text: &str) {
        for line in wrapped(text, NOTE_LETTERS) {
            self.label(line);
        }
    }

    pub fn value(&mut self, label: &str, value: &str) {
        self.label(format!("{label}: {VALUE_TAG}{value}"));
    }

    pub fn unsupported(&mut self) {
        self.paragraph(Label::new(
            "The game has changed since this version, so this panel is off until the next update.",
        ));
    }

    pub fn item_row(
        &mut self,
        item: Option<i32>,
        left: impl Into<Label>,
        right: impl Into<Label>,
        [action, name]: [&str; 2],
        press: impl Fn() + Send + Sync + 'static,
    ) {
        let area = self.take(ITEM_SIZE[1]);
        if let Some(item) = item {
            let icon = Area {
                width: ITEM_SIZE[0],
                ..area
            };
            self.item_icon(icon, [item, 1], op::SET_ITEM_WITHOUT_COUNT);
        }
        let indent = ITEM_SIZE[0] + GAP;
        let text = Area {
            left: area.left + indent,
            width: area.width - indent,
            ..area
        };
        self.text(text, &left.into(), false);
        self.aligned(area, &right.into(), RIGHT);
        let hit = Hit {
            action,
            name,
            hover: true,
        };
        self.hit(area, hit, click(press));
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
        let column = (width - COLUMN_GAP * (count - 1)) / count;
        let mut bottom = top;
        for index in 0..count {
            self.left = left + (column + COLUMN_GAP) * index;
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

    pub fn check_row(
        &mut self,
        images: [Image; 2],
        [title, detail]: [&str; 2],
        checked: bool,
        barred: Option<&str>,
        change: impl Fn(bool) + Send + Sync + 'static,
    ) {
        let area = self.take(BOX);
        self.gap(GAP / 2);
        let sprite = if checked { CHECKED } else { UNCHECKED };
        self.image(Area { width: BOX, ..area }, sprite);
        let mut left = area.left + BOX + PICTURE_GAP;
        for image in images {
            let picture = Area {
                left,
                width: image.size[0].max(PICTURE_WIDTH),
                ..area
            };
            self.image(picture.middle(image.size), image.sprite);
            left += picture.width + PICTURE_GAP;
        }
        let number = Area {
            left,
            width: NUMBER_ROOM,
            ..area
        };
        self.text(number, &Label::new(title).color(WHITE), false);
        let left = number.left + number.width;
        let beside = Area {
            left,
            width: area.left + area.width - left,
            ..area
        };
        let short = shortened(detail, (beside.width / DETAIL_LETTER).max(1) as usize);
        self.text(beside, &Label::new(plain(&short)).font(Font::Small), false);
        if let Some(why) = barred {
            self.fill(area, BARRED_COLOR, BARRED_CLEARNESS);
            self.explain(area, why);
            return;
        }
        let hit = Hit {
            action: if checked { "Turn off" } else { "Turn on" },
            name: title,
            hover: true,
        };
        self.hit(area, hit, click(move || change(!checked)));
        if short != detail {
            self.tooltip(detail);
        }
    }

    pub fn button(&mut self, face: Face, name: &str, press: impl Fn() + Send + Sync + 'static) {
        self.styled_button(ButtonStyle::Normal, face, name, press);
    }

    pub fn styled_button(
        &mut self,
        style: ButtonStyle,
        face: Face,
        name: &str,
        press: impl Fn() + Send + Sync + 'static,
    ) {
        let area = self.take(BUTTON_HEIGHT);
        let sign = face.label.as_ref();
        let sign = sign.and_then(|label| Sign::from_text(&label.text));
        if style == ButtonStyle::Raised && face.image.is_none() && sign.is_some() {
            self.raised(area, sign);
        } else {
            self.button_back(area, style);
            self.face(area, &face);
        }
        let hit = Hit {
            action: "Select",
            name,
            hover: true,
        };
        self.hit(area, hit, click(press));
        self.gap(GAP);
    }

    fn button_in(
        &mut self,
        area: Area,
        face: &Face,
        name: &str,
        press: impl Fn() + Send + Sync + 'static,
    ) {
        self.button_back(area, ButtonStyle::Normal);
        self.face(area, face);
        let hit = Hit {
            action: "Select",
            name,
            hover: true,
        };
        self.hit(area, hit, click(press));
    }

    fn raised(&mut self, area: Area, sign: Option<Sign>) {
        let size = [area.width, area.height];
        let key = SpriteKey::Raised(size, sign);
        self.image(area, own_sprite(key, size, || raised::pixels(size, sign)));
    }

    fn button_back(&mut self, area: Area, style: ButtonStyle) {
        match style {
            ButtonStyle::Normal => {}
            ButtonStyle::Flat => return self.framed(area),
            ButtonStyle::Raised => return self.raised(area, None),
        }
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
    }

    pub fn dropdown(
        &mut self,
        name: &str,
        options: &[&str],
        selected: usize,
        change: impl Fn(usize) + Send + Sync + 'static,
    ) {
        let area = self.take(ROW);
        let options: Vec<_> = options.iter().map(|&option| (option, None)).collect();
        self.dropdown_in(area, BACKGROUND, name, &options, selected, change);
        self.gap(GAP);
    }

    fn dropdown_in(
        &mut self,
        area: Area,
        backing: i32,
        name: &str,
        options: &[(&str, Option<i32>)],
        selected: usize,
        change: impl Fn(usize) + Send + Sync + 'static,
    ) {
        let id = self.lists;
        self.lists += 1;
        let open = OPEN_LIST.load(Ordering::Relaxed) == id;
        self.thin_box(area, backing);
        let arrow = Area {
            left: area.left + area.width - ARROW - 2,
            top: area.top + (area.height - ARROW) / 2,
            width: ARROW,
            height: ARROW,
        };
        self.image(arrow, if open { LIST_OPEN } else { LIST_CLOSED });
        let text = Area {
            width: area.width - ARROW - 4,
            ..area
        };
        let (shown, icon) = options.get(selected).copied().unwrap_or_default();
        let shown = Face {
            image: icon.map(|sprite| Image::game(sprite, LIST_ICON)),
            label: Some(shown.into()),
        };
        self.face(text, &shown);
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
                options: options.iter().map(|&(option, _)| option.into()).collect(),
                selected,
                change: Arc::new(change),
            });
        }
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

    pub fn edit(&mut self, name: &str, text: &str, change: impl Fn(&str) + Send + Sync + 'static) {
        self.short_edit(name, text, MAX_TEXT, change);
    }

    pub fn short_edit(
        &mut self,
        name: &str,
        text: &str,
        longest: usize,
        change: impl Fn(&str) + Send + Sync + 'static,
    ) {
        let area = self.take(EDIT_HEIGHT);
        let edit = Edit {
            name: name.to_owned(),
            text: text.to_owned(),
            change: Change::Text(longest, Arc::new(change)),
            entered: None,
        };
        self.edit_box(area, edit);
    }

    pub fn digits(
        &mut self,
        name: &str,
        text: &str,
        longest: usize,
        change: impl Fn(&str) + Send + Sync + 'static,
        entered: impl Fn() + Send + Sync + 'static,
    ) {
        let area = self.take(EDIT_HEIGHT);
        let edit = Edit {
            name: name.to_owned(),
            text: text.to_owned(),
            change: Change::Digits(longest, Arc::new(change)),
            entered: Some(Arc::new(entered)),
        };
        self.edit_box(area, edit);
    }

    fn edit_box(&mut self, area: Area, edit: Edit) {
        self.framed(area);
        self.typed(area, edit, None);
        self.gap(GAP);
    }

    pub fn number(
        &mut self,
        name: &str,
        range: RangeInclusive<i32>,
        value: i32,
        change: impl Fn(i32) + Send + Sync + 'static,
    ) {
        self.number_row(name, range, value, false, Arc::new(change));
    }

    pub fn spinner(
        &mut self,
        name: &str,
        range: RangeInclusive<i32>,
        value: i32,
        change: impl Fn(i32) + Send + Sync + 'static,
    ) {
        self.number_row(name, range, value, true, Arc::new(change));
    }

    fn number_row(
        &mut self,
        name: &str,
        range: RangeInclusive<i32>,
        value: i32,
        steps: bool,
        change: Arc<dyn Fn(i32) + Send + Sync>,
    ) {
        let value = typing::latest(name, value);
        let side = if steps { STEP_WIDTH + GAP } else { 0 };
        let wanted = NUMBER_WIDTH + side * 2;
        let label = Label::new(format!("{name}:"));
        let above = self.width < wanted + LABEL_ROOM;
        if above {
            self.label(label.clone());
        }
        let row = self.take(EDIT_HEIGHT);
        let width = if above { row.width } else { wanted };
        let whole = Area {
            left: row.left + row.width - width,
            width,
            ..row
        };
        if !above {
            let beside = Area {
                width: row.width - width,
                ..row
            };
            self.text(beside, &label, false);
        }
        let edit = Edit {
            name: name.to_owned(),
            text: value.to_string(),
            change: Change::Number(range.clone(), change.clone()),
            entered: None,
        };
        let middle = Area {
            left: whole.left + side,
            width: width - side * 2,
            ..whole
        };
        self.framed(middle);
        self.typed(middle, edit, Some(&grouped(value.into())));
        if steps {
            let right = whole.left + width - STEP_WIDTH;
            for (left, sign, by) in [(whole.left, Sign::Minus, -1), (right, Sign::Plus, 1)] {
                let area = Area {
                    left,
                    width: STEP_WIDTH,
                    ..whole
                };
                self.raised(area, Some(sign));
                let (owner, range, change) = (name.to_owned(), range.clone(), change.clone());
                let last = AtomicI32::new(value);
                let press = move || {
                    let from = typing::latest(&owner, last.load(Ordering::Relaxed));
                    let to = from.saturating_add(by).clamp(*range.start(), *range.end());
                    last.store(to, Ordering::Relaxed);
                    if to != from {
                        typing::send(&owner, to, change.as_ref());
                    }
                };
                let hit = Hit {
                    action: if by < 0 { "Decrease" } else { "Increase" },
                    name,
                    hover: true,
                };
                self.hit(area, hit, Control::Hold(Arc::new(press)));
            }
        }
        self.gap(GAP);
    }

    fn typed(&mut self, area: Area, edit: Edit, resting: Option<&str>) {
        let inner = Area {
            left: area.left + EDIT_PADDING,
            width: area.width - EDIT_PADDING * 2,
            ..area
        };
        let child = self.children;
        let hit = Hit {
            action: "Edit",
            name: &edit.name,
            hover: false,
        };
        self.hit(area, hit, Control::Edit(edit.clone()));
        let centered = resting.is_some();
        let Some(typed) = typing::draw(&edit, child) else {
            let label = match resting {
                Some(resting) => Label::new(resting),
                None if edit.text.is_empty() => {
                    Label::new(format!("{}...", edit.name)).color(DIM_COLOR)
                }
                None => {
                    let text = edit.shown(&edit.text);
                    Label::new(plain(split_at_caret(&text, text.len(), inner)[0]))
                }
            };
            self.text(inner, &label, centered);
            return;
        };
        let shown = edit.shown(&typed.text);
        let [before, after] = split_at_caret(&shown, typed.caret, inner).map(plain);
        let text = format!("{before}{after}");
        self.text(inner, &Label::new(text.as_str()).color(WHITE), centered);
        if self.outside(area) {
            return;
        }
        let around = centered.then_some(text.as_str());
        let origin = if centered {
            inner.left + inner.width / 2
        } else {
            inner.left
        };
        let caret = Area {
            left: 0,
            top: area.top + (area.height - CARET_HEIGHT) / 2,
            width: 1,
            height: CARET_HEIGHT,
        };
        if typed.selected {
            self.create(op::RECTANGLE, caret);
            self.width_of(&text);
            self.code
                .ints(&[CARET_HEIGHT, 0, 0])
                .run(op::SET_SIZE)
                .int(SELECTED_COLOR)
                .run(op::SET_COLOR)
                .int(1)
                .run(op::SET_FILLED)
                .int(SELECTED_SHADE)
                .run(op::SET_TRANSPARENCY);
            self.after_text(origin, "", around, caret.top);
        } else if typed.caret_shows {
            self.fill(caret, WHITE, 0);
            self.after_text(origin, &before, around, caret.top);
        }
    }

    fn width_of(&mut self, text: &str) {
        self.code
            .string(text)
            .ints(&[MAX_TEXT_WIDTH, Font::Normal.id()])
            .run(op::TEXT_WIDTH);
    }

    fn after_text(&mut self, origin: i32, before: &str, around: Option<&str>, top: i32) {
        self.code.int(origin);
        self.width_of(before);
        self.code.run(op::ADD);
        if let Some(around) = around {
            self.width_of(around);
            self.code.int(2).run(op::DIVIDE).run(op::SUBTRACT);
        }
        self.code.ints(&[top, 0, 0]).run(op::SET_POSITION);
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

    pub fn modal(
        &mut self,
        title: &str,
        lines: &[String],
        [no, yes]: [&str; 2],
        answer: impl Fn(bool) + Send + Sync + 'static,
    ) {
        let [button_width, button_height] = WINDOW_BUTTON;
        let line = Font::Normal.line();
        let text = lines.len() as i32 * line;
        let height = WINDOW_TITLE + text + button_height + WINDOW_PADDING * 2;
        let [whole, view] = self.size;
        let dimmed = Area {
            left: 0,
            top: 0,
            width: whole,
            height: view,
        };
        self.fill(dimmed, BLACK, DIMMED);
        let window = Area {
            left: self.left,
            top: ((view - height) / 2).max(self.top),
            width: self.width,
            height,
        };
        self.window(window, title);
        for (index, words) in (0..).zip(lines) {
            let area = Area {
                left: window.left + WINDOW_PADDING,
                top: window.top + WINDOW_TITLE + index * line,
                width: window.width - WINDOW_PADDING * 2,
                height: line,
            };
            self.text(area, &Label::new(plain(words)), false);
        }
        let answer = Arc::new(answer);
        let middle = window.left + window.width / 2;
        let gap = WINDOW_PADDING / 2;
        let choices = [
            (middle - gap - button_width, no, TEXT_COLOR, false),
            (middle + gap, yes, YES_COLOR, true),
        ];
        for (left, name, color, agreed) in choices {
            let area = Area {
                left,
                top: window.top + height - WINDOW_PADDING - button_height,
                width: button_width,
                height: button_height,
            };
            self.button_back(area, ButtonStyle::Normal);
            self.text(area, &Label::new(plain(name)).color(color), true);
            let answer = answer.clone();
            let hit = Hit {
                action: "Select",
                name,
                hover: true,
            };
            self.hit(area, hit, click(move || answer(agreed)));
        }
        self.top = self.top.max(window.top + height);
    }

    fn window(&mut self, area: Area, title: &str) {
        let [corner, tall] = WINDOW_CORNER;
        let (right, bottom) = (area.width - corner, area.height - tall);
        let place = |left, top, width, height| Area {
            left: area.left + left,
            top: area.top + top,
            width,
            height,
        };
        self.tiled(area.inset(1), BACKGROUND);
        let heading = Label::new(plain(title)).font(Font::Bold);
        self.text(place(6, 6, area.width - 12, 24), &heading, true);
        let far = WINDOW_SIDE - WINDOW_OUTSIDE;
        let sides = [
            place(-WINDOW_OUTSIDE, tall, WINDOW_SIDE, bottom - tall),
            place(corner, -WINDOW_OUTSIDE, right - corner, WINDOW_SIDE),
            place(area.width - far, tall, WINDOW_SIDE, bottom - tall),
            place(corner, area.height - far, right - corner, WINDOW_SIDE),
        ];
        for (side, sprite) in sides.into_iter().zip(WINDOW_SIDES) {
            self.tiled(side, sprite);
        }
        let corners = [[0, 0], [right, 0], [0, bottom], [right, bottom]];
        for ([left, top], sprite) in corners.into_iter().zip(WINDOW_CORNERS) {
            self.image(place(left, top, corner, tall), sprite);
        }
        self.tiled(place(5, 14, area.width - 10, 26), WINDOW_DIVIDER);
    }

    pub fn table(
        &mut self,
        columns: &[Column],
        rows: &[Row],
        change: impl Fn(Picked) + Send + Sync + 'static,
    ) {
        let change = Arc::new(change);
        let shares: i32 = columns.iter().map(|column| column.width).sum();
        let head = self.take(TABLE_ROW);
        let inner = Area {
            left: head.left + BOX_PADDING,
            width: head.width - BOX_PADDING * 2 - SCROLL_WIDTH,
            ..head
        };
        let cells = |row: Area| {
            columns.iter().scan(0, move |before, column| {
                let left = row.left + row.width * *before / shares;
                *before += column.width;
                let right = row.left + row.width * *before / shares;
                Some(Area {
                    left,
                    width: right - left,
                    ..row
                })
            })
        };
        for (index, (area, column)) in cells(inner).zip(columns).enumerate() {
            let label = Label::new(plain(&column.name));
            let label = if column.sorted {
                label.color(WHITE)
            } else {
                label
            };
            self.text(area, &label, false);
            let change = change.clone();
            let hit = Hit {
                action: "Sort by",
                name: &column.name,
                hover: true,
            };
            self.hit(area, hit, click(move || change(Picked::Column(index))));
        }
        let room = self.room();
        self.boxed("", Some(room), |panel| {
            for (index, row) in rows.iter().enumerate() {
                let area = panel.take(TABLE_ROW);
                if row.selected {
                    panel.fill(area, SELECTED_COLOR, SELECTED_SHADE);
                } else if index % 2 == 0 {
                    panel.fill(area, WHITE, STRIPE_SHADE);
                }
                let line = Area {
                    left: inner.left,
                    width: inner.width,
                    ..area
                };
                for (cell, parts) in cells(line).zip(&row.cells) {
                    let label = Label::new(colored(parts)).color(WHITE);
                    panel.text(cell, &label, false);
                }
                let name = row.cells.first().map_or(String::new(), |parts| {
                    parts.iter().map(|part| part.text.as_str()).collect()
                });
                let change = change.clone();
                let hit = Hit {
                    action: "Select",
                    name: &name,
                    hover: true,
                };
                panel.hit(area, hit, click(move || change(Picked::Row(index))));
            }
        });
    }

    pub fn grid(&mut self, cells: &[Cell], change: impl Fn(usize) + Send + Sync + 'static) {
        let columns = (self.width / CELL).max(1);
        let rows = (cells.len() as i32 + columns - 1) / columns;
        let area = self.take(rows * CELL);
        let left = area.left + (area.width - columns * CELL) / 2;
        if let Some(stops) = &mut self.measured {
            stops.extend((1..rows).map(|row| area.top + row * CELL));
        }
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
        if let Some(sprite) = item.sprite {
            self.image(area.middle(SPRITE_SIZE), sprite);
            if item.count > 1 {
                let corner = Area {
                    height: COUNT_HEIGHT,
                    ..area
                };
                self.text(corner, &count_label(item.count), false);
            }
            return;
        }
        self.item_icon(area, [item.id, item.count], op::SET_ITEM);
    }

    fn item_icon(&mut self, area: Area, item: [i32; 2], set: i32) {
        if self.outside(area) {
            return;
        }
        self.create(op::GRAPHIC, area);
        self.code
            .ints(&item)
            .run(set)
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
        if let Some(stops) = &mut self.measured {
            stops.push(area.top);
        }
        self.top += height;
        area
    }

    fn outside(&self, area: Area) -> bool {
        let bottom = area.top + area.height;
        self.measured.is_some()
            || area.top >= self.size[1]
            || bottom <= 0
            || self
                .view
                .is_some_and(|[from, to]| area.top < from || bottom > to)
    }

    fn measure(&mut self, width: i32, draw: &impl Fn(&mut Self)) -> (i32, Vec<i32>) {
        let before = (self.width, self.top, self.lists);
        self.width = width;
        self.top = 0;
        self.measured = Some(Vec::new());
        draw(self);
        let height = self.top;
        let stops = self.measured.take().unwrap_or_default();
        (self.width, self.top, self.lists) = before;
        (height, stops)
    }

    pub fn boxed(&mut self, title: &str, height: Option<i32>, draw: impl Fn(&mut Self)) {
        let index = self.boxes;
        self.boxes += 1;
        let (left, width, top) = (self.left, self.width, self.top);
        let head = if title.is_empty() { 0 } else { LINE + GAP };
        let narrow = width - BOX_PADDING * 2;
        let (mut content, mut stops) = self.measure(narrow, &draw);
        let shown = height.map_or(content, |height| {
            content.min(height.max(MIN_BOX_HEIGHT) - head - BOX_PADDING * 2)
        });
        let scrolls = content > shown;
        let mut inner = narrow;
        if scrolls {
            inner -= SCROLL_WIDTH;
            (content, stops) = self.measure(inner, &draw);
        }
        let whole = Area {
            left,
            top,
            width,
            height: head + shown + BOX_PADDING * 2,
        };
        let child = (scrolls && !self.outside(whole)).then_some(self.children);
        let at = place_box(index, stops, (content - shown).max(0), child);
        self.fill(whole, BLACK, BOX_SHADE);
        self.rectangle(whole, DARK_LINE, false, 0);
        self.rectangle(whole.inset(1), LIGHT_LINE, false, 0);
        let title_area = Area {
            top: top + BOX_PADDING,
            height: LINE,
            ..whole
        };
        if !title.is_empty() {
            let title = Label::new(title).font(Font::Bold).color(WHITE);
            self.text(title_area, &title, true);
        }
        let from = top + BOX_PADDING + head;
        self.left = left + BOX_PADDING;
        self.width = inner;
        self.top = from - at;
        self.view = Some([from, from + shown]);
        draw(self);
        self.view = None;
        if scrolls {
            let bar = Area {
                left: left + width - SCROLL_WIDTH - 2,
                top: from,
                width: SCROLL_WIDTH,
                height: shown,
            };
            let step = |index, notches| {
                scroll_box(index, notches);
            };
            self.scroll_bar(bar, content, at, step, drag_box, index);
        }
        (self.left, self.width) = (left, width);
        self.top = top + whole.height + GAP;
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
        self.thin_box(area, BACKGROUND);
    }

    fn text(&mut self, area: Area, label: &Label, centered: bool) {
        self.aligned(area, label, centered as i32);
    }

    fn aligned(&mut self, area: Area, label: &Label, align: i32) {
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
            .ints(&[align, 1, 0])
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

    fn highlight(&mut self, area: Area) {
        if self.outside(area) {
            return;
        }
        let child = self.children;
        let pointed = self.pointed.is_some_and(|at| area.contains(at));
        self.fill(area, WHITE, if pointed { HOVER } else { CLEAR });
        for (transparency, event) in [(HOVER, op::ON_MOUSE_ENTER), (CLEAR, op::ON_MOUSE_LEAVE)] {
            self.code
                .ints(&[HOVER_SCRIPT, self.component, child, transparency, -1])
                .string("iiii")
                .run(event);
        }
    }

    fn hit(&mut self, area: Area, hit: Hit, control: Control) {
        self.last = (!self.outside(area)).then_some(area);
        if self.last.is_none() {
            return;
        }
        if hit.hover {
            self.highlight(area);
        } else {
            self.fill(area, BLACK, CLEAR);
        }
        self.code.int(1).run(op::SET_BLOCKS_CLICKS);
        self.code.name(hit.name).action(hit.action);
        self.code
            .on_click(self.first_control + self.controls.len() as i32);
        self.controls.push(control);
        self.areas.push(area);
    }
}

fn shortened(text: &str, letters: usize) -> String {
    if text.chars().count() <= letters {
        return text.to_owned();
    }
    let kept: String = text.chars().take(letters.saturating_sub(3)).collect();
    format!("{}...", kept.trim_end())
}

fn wrapped(text: &str, letters: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= letters => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn tab_weight(face: &Face) -> i32 {
    let image = face.image.map_or(0, |image| image.size[0] + GAP);
    let text = face
        .label
        .as_ref()
        .map_or(0, |label| label.text.len() as i32 * LETTER);
    (image + text + TAB_PADDING).max(TAB_END_WIDTH * 2)
}

fn click(press: impl Fn() + Send + Sync + 'static) -> Control {
    Control::Click(Arc::new(press))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCROLL_CONTROLS: usize = 3;

    static SCROLL: Mutex<()> = Mutex::new(());

    fn panel() -> Panel {
        Panel::new(1, 100, [264, 480], 0)
    }

    fn press(drawing: &Drawing, index: usize) {
        match &drawing.controls[index] {
            Control::Click(press) | Control::Hold(press) => press(),
            Control::Drag(drag) => (drag.moved)([1.0, 1.0]),
            Control::Edit(edit) => match &edit.change {
                Change::Text(_, change) | Change::Digits(_, change) => change("typed"),
                Change::Number(range, change) => change(*range.end()),
            },
        }
    }

    #[test]
    fn every_control_calls_back_with_its_new_value() {
        let _scroll = SCROLL.lock().unwrap_or_else(PoisonError::into_inner);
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
            panel.edit("edit", "a<b", move |text| call(format!("edit {text}")));
            panel.number("number", 0..=9, 4, move |value| {
                call(format!("number {value}"))
            });
            panel.spinner("spinner", 0..=9, 9, move |value| {
                call(format!("spinner {value}"))
            });
            (page, panel.finish())
        };
        close_list();
        let (page, drawing) = draw();
        assert_eq!((page, drawing.controls.len()), (0, 10 + SCROLL_CONTROLS));
        for index in 0..10 {
            press(&drawing, index);
        }
        let (page, opened) = draw();
        assert_eq!(
            (page, opened.controls.len()),
            (1, 10 + SCROLL_CONTROLS + 1 + 2)
        );
        press(&opened, 12 + SCROLL_CONTROLS);
        close_list();
        assert_eq!(draw().1.controls.len(), 10 + SCROLL_CONTROLS);
        assert_eq!(
            *CALLS.lock().unwrap(),
            [
                "tab 1",
                "box false",
                "button",
                "slide 9",
                "edit typed",
                "number 9",
                "spinner 9",
                "spinner 8",
                "spinner 9",
                "list 2"
            ]
        );
    }

    #[test]
    fn a_box_scrolls_its_rows_and_draws_only_whole_ones() {
        let _scroll = SCROLL.lock().unwrap_or_else(PoisonError::into_inner);
        scroll_to_top();
        let cell = Cell {
            id: 995,
            sprite: None,
            count: 1,
            name: "Coins".into(),
            color: None,
        };
        let draw = |rows: usize, height: Option<i32>| {
            let mut panel = panel();
            let cells = vec![cell.clone(); rows * 5];
            panel.boxed("Items", height, |panel| panel.grid(&cells, |_| {}));
            let bottom = panel.bottom();
            (panel.finish().controls.len() - SCROLL_CONTROLS, bottom)
        };
        assert_eq!(draw(2, Some(200)).0, 10);
        assert!(box_children().is_empty() && !scroll_box(0, 1));
        assert_eq!(draw(10, None).0, 50);
        let (controls, bottom) = draw(10, Some(200));
        assert_eq!((controls, bottom), (4 * 5 + 3, GAP + 200 + GAP));
        assert_eq!(box_children().len(), 1);
        let mut steps = 0;
        while scroll_box(0, 1) {
            draw(10, Some(200));
            steps += 1;
        }
        assert_eq!(boxes()[0].at % CELL, 0);
        assert!((3..=7).contains(&steps), "{steps}");
        assert!(scroll_box(0, -1));
        drag_box(0, 3);
        assert_eq!(boxes()[0].at, 0);
    }

    #[test]
    fn a_pointed_control_lights_up_and_every_control_has_its_area() {
        let draw = |at| {
            let mut panel = panel();
            panel.point(at, true);
            panel.button(Face::text("one"), "one", || {});
            panel.button(Face::text("two"), "two", || {});
            panel.finish()
        };
        let plain = draw(None);
        assert_eq!(plain.areas.len(), plain.controls.len());
        let second = plain.areas[1];
        let at = [second.left, second.top];
        assert!(!plain.areas[0].contains(at));
        assert_ne!(draw(Some(at)).code, plain.code);
        assert_eq!(draw(Some([second.left - 1, second.top])).code, plain.code);
    }

    #[test]
    fn we_draw_a_tooltip_only_under_a_mouse_the_game_cannot_see() {
        let draw = |at, apart| {
            let mut panel = panel();
            panel.point(at, apart);
            panel.checkbox("one", false, |_| {});
            panel.tooltip("careful");
            panel.checkbox("two", false, |_| {});
            panel.finish()
        };
        let plain = draw(None, true);
        let [first, second] = [0, 1].map(|index: usize| plain.areas[index]);
        let on = |area: Area| Some([area.left, area.top]);
        let kinds = |drawing: &Drawing| drawing.code.count(op::TEXT);
        assert_eq!(draw(on(first), false).code, plain.code);
        assert_eq!(kinds(&draw(on(second), true)), kinds(&plain));
        let shown = draw(on(first), true);
        assert_eq!(kinds(&shown), kinds(&plain) + 1);
        assert_eq!(shown.controls.len(), plain.controls.len());
    }

    #[test]
    fn a_modal_answers_no_or_yes() {
        static ANSWERS: Mutex<Vec<bool>> = Mutex::new(Vec::new());
        let mut panel = panel();
        let lines = ["May it?".to_owned()];
        panel.modal("Sure", &lines, ["No", "Yes"], |yes| {
            ANSWERS.lock().unwrap().push(yes)
        });
        let drawing = panel.finish();
        assert_eq!(drawing.controls.len(), 2 + SCROLL_CONTROLS);
        press(&drawing, 0);
        press(&drawing, 1);
        assert_eq!(*ANSWERS.lock().unwrap(), [false, true]);
    }

    #[test]
    fn a_table_sorts_by_column_and_picks_rows_it_shows() {
        static PICKS: Mutex<Vec<Picked>> = Mutex::new(Vec::new());
        let _scroll = SCROLL.lock().unwrap_or_else(PoisonError::into_inner);
        scroll_to_top();
        let column = |name: &str| Column {
            name: name.into(),
            width: 1,
            sorted: false,
        };
        let part = |text: &str, color| Part {
            text: text.into(),
            color,
        };
        assert_eq!(
            colored(&[part("a<", Some(0xff)), part("b", None)]),
            "<col=0000ff>a<lt></col>b"
        );
        let row = Row {
            cells: vec![vec![part("302", None)], vec![part("5", None)]],
            selected: false,
        };
        let mut panel = panel();
        let height = panel.size[1];
        panel.table(&[column("World"), column("Hits")], &vec![row; 300], |to| {
            PICKS.lock().unwrap().push(to)
        });
        let drawing = panel.finish();
        assert_eq!(drawing.height, height);
        assert!(drawing.controls.len() < 60);
        press(&drawing, 1);
        press(&drawing, 4);
        assert_eq!(*PICKS.lock().unwrap(), [Picked::Column(1), Picked::Row(2)]);
    }

    #[test]
    fn a_held_step_goes_on_after_the_panel_was_drawn_again() {
        static LEVEL: AtomicI32 = AtomicI32::new(5);
        let draw = || {
            let mut panel = panel();
            let level = LEVEL.load(Ordering::Relaxed);
            panel.spinner("held", 0..=9, level, |value| {
                LEVEL.store(value, Ordering::Relaxed)
            });
            panel.finish()
        };
        let held = draw();
        for expected in [6, 7, 8, 9, 9] {
            press(&held, 2);
            draw();
            assert_eq!(LEVEL.load(Ordering::Relaxed), expected);
        }
    }

    #[test]
    fn long_text_shows_the_part_around_the_caret() {
        let area = Area {
            left: 0,
            top: 0,
            width: EDIT_LETTER * 4,
            height: 1,
        };
        assert_eq!(split_at_caret("abcdefgh", 8, area), ["efgh", ""]);
        assert_eq!(split_at_caret("abcdefgh", 1, area), ["a", "bcd"]);
        assert_eq!(split_at_caret("ab", 1, area), ["a", "b"]);
        assert_eq!(plain("a<b>"), "a<lt>b<gt>");
    }

    #[test]
    fn a_picture_counts_like_the_games_items() {
        for (count, text) in [
            (99_999, "99999"),
            (100_000, "100K"),
            (9_999_999, "9999K"),
            (10_000_000, "10M"),
        ] {
            assert_eq!(count_label(count).text, text);
        }
    }

    #[test]
    fn a_long_panel_scrolls_and_draws_only_what_shows() {
        let _scroll = SCROLL.lock().unwrap_or_else(PoisonError::into_inner);
        static PICKED: AtomicI32 = AtomicI32::new(-1);
        let cell = Cell {
            id: 995,
            sprite: None,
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
        assert_eq!(draw(3).controls.len(), 18 + SCROLL_CONTROLS);
        let first = draw(60);
        assert!(first.height > 480 && first.controls.len() < 6 * 14 + SCROLL_CONTROLS);
        press(&first, first.controls.len() - 1);
        press(&draw(60), 0);
        let last = draw(60);
        assert!(PICKED.load(Ordering::Relaxed) > 200);
        assert_eq!(last.height, first.height);
        assert!(!scroll_by(1) && scroll_by(-1));
        assert_eq!(draw(3).controls.len(), 18 + SCROLL_CONTROLS);
        assert!(!scroll_by(1));
    }

    #[test]
    fn columns_share_the_width_and_end_at_the_longest() {
        let mut panel = panel();
        let (width, top) = (panel.width, panel.top);
        panel.columns(2, |panel, column| {
            assert_eq!(panel.top, top);
            assert_eq!(panel.width, (width - COLUMN_GAP) / 2);
            for _ in 0..=column {
                panel.label("line");
            }
        });
        assert_eq!((panel.width, panel.top), (width, top + LINE * 2));
    }
}
