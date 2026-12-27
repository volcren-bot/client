use super::*;

const EDGE: i32 = 2;
const BACKING: i32 = 897;
const GOLD: i32 = 0xff981f;
const PALE: i32 = 0xcccccc;
const IGNORED_TINT: i32 = 0x70_0000;
const IGNORED_SHADE: i32 = 150;

const LOOT_HEAD: i32 = 33;
const PANEL_BACKING_EDGE: i32 = 5;
const FORM_BUTTON: i32 = 30;
const FORM_WIDTH: i32 = 223;
const PICKER_MENU: i32 = 168;
const PICKER_SETTINGS: i32 = 50;
const NAME_BOX: i32 = 25;
const NAME_BOX_SHADE: i32 = 200;
const SETTINGS: Image = Image {
    sprite: 2410,
    size: [22, 22],
};

const TRACKER: i32 = 48;
const TRACKER_SHADE: i32 = 128;
const TRACKER_ICON: i32 = 25;
const TRACKER_LINE: i32 = 12;
const BAR_TOP: i32 = 30;
const BAR_HEIGHT: i32 = 15;
const BAR_EMPTY: i32 = 0x00_2200;
const BAR_FULL: i32 = 0x00_6600;
const BAR_DONE: i32 = 0x88_5500;
const NUMBER: i32 = 46;
const LEFT_NAME: i32 = 48;
const RIGHT_NAME: i32 = 63;
const TOTAL_NAME: i32 = 84;
const TOTAL_LEFT: i32 = 31;
const AMOUNT_LINE: i32 = 13;
const AMOUNT_LEFT: i32 = 46;
const AMOUNT_NAME: i32 = 50;
const AMOUNT_WORTH: i32 = 64;
const AMOUNT_RATE: i32 = 72;

const HEAD: i32 = 33;
const SUMMARY: i32 = 42;
const SUMMARY_ICON: i32 = 30;
const SUMMARY_STEP: i32 = 31;
const SUMMARY_LEFT: i32 = 36;

const SLOT: [i32; 2] = [40, 36];
const SLOT_SPRITES: [i32; 2] = [1120, 1122];
const SLOTS: i32 = 5;
const SLOT_INDENT: i32 = 5;
const SLOT_GAP: i32 = 7;
const SLOT_TOP: i32 = 6;

const OPENED: i32 = 4917;
const CLOSED: i32 = 4918;
const SECTION_GAP: i32 = 10;
const ENTRIES: i32 = 3;
const ENTRY: i32 = 25;
const ENTRY_STEP: i32 = 30;
const ENTRY_TEXT: i32 = 36;
const TOTALS: i32 = 36;
const TOTALS_ICON: i32 = 33;
const TOTALS_WIDTH: i32 = 69;
const TOTALS_INDENT: i32 = 22;

pub struct Tracker {
    pub name: String,
    pub sprite: i32,
    pub left: [[String; 2]; 2],
    pub right: Option<[[String; 2]; 2]>,
    pub below: Option<[String; 2]>,
    pub bar: Option<TrackerBar>,
}

pub struct TrackerBar {
    pub share: f32,
    pub done: bool,
    pub texts: [String; 3],
}

pub struct IconButton {
    pub sprite: i32,
    pub name: &'static str,
    pub press: fn(),
}

pub struct Amount {
    pub name: &'static str,
    pub worth: String,
    pub per_hour: String,
    pub color: i32,
}

type Pick = Arc<dyn Fn(usize) + Send + Sync>;

pub struct Slot {
    pub item: Cell,
    pub ignored: bool,
    pub about: String,
}

pub struct Entry {
    pub sprite: i32,
    pub text: String,
    pub about: String,
}

fn small(text: &str, color: i32) -> Label {
    Label::new(text).font(Font::Small).color(color)
}

impl Panel {
    pub fn use_whole_width(&mut self) {
        self.left = EDGE;
        self.width = self.rail.left - 1 - EDGE;
        self.top = EDGE - self.scroll;
    }

    pub fn use_loot_layout(&mut self) {
        let [width, height] = self.size;
        self.rail = Area {
            left: width - SCROLL_WIDTH - 2,
            top: LOOT_HEAD,
            width: SCROLL_WIDTH,
            height: height - LOOT_HEAD,
        };
        self.left = EDGE;
        self.width = self.rail.left - EDGE * 2;
        self.top = LOOT_HEAD + EDGE - self.scroll;
    }

    pub fn use_scores_layout(&mut self) {
        let [width, height] = self.size;
        self.rail = Area {
            left: width - SCROLL_WIDTH - 6,
            top: EDGE,
            width: SCROLL_WIDTH,
            height: height - EDGE * 2,
        };
        self.left = 5;
        self.width = self.rail.left - 3 - self.left;
        self.top = 12 - self.scroll;
    }

    pub fn loot_head(&mut self, draw: impl FnOnce(&mut Self)) {
        let before = (self.left, self.width, self.top);
        let width = self.size[0];
        let head = Area {
            left: 0,
            top: 0,
            width,
            height: LOOT_HEAD,
        };
        let backing = Area {
            left: -PANEL_BACKING_EDGE,
            top: -PANEL_BACKING_EDGE,
            width: width + PANEL_BACKING_EDGE * 2,
            height: LOOT_HEAD + PANEL_BACKING_EDGE,
        };
        self.tiled(backing, BACKGROUND);
        let nothing = Hit {
            action: "",
            name: "",
            hover: false,
        };
        self.hit(head, nothing, click(|| {}));
        if head.contains(self.mouse) {
            self.tooltip = None;
        }
        (self.left, self.width, self.top) = (EDGE, width - EDGE * 2, EDGE);
        draw(self);
        (self.left, self.width, self.top) = before;
    }

    pub fn name_box(
        &mut self,
        name: &str,
        text: &str,
        longest: usize,
        change: impl Fn(&str) + Send + Sync + 'static,
        entered: impl Fn() + Send + Sync + 'static,
    ) {
        let area = Self::slice(self.take(NAME_BOX), 0, FORM_WIDTH);
        self.fill(area, BLACK, NAME_BOX_SHADE);
        self.rectangle(area, DARK_LINE, false, 0);
        let edit = Edit {
            name: name.to_owned(),
            text: text.to_owned(),
            change: Change::Text(longest, Arc::new(change)),
            entered: Some(Arc::new(entered)),
        };
        self.typed(area, edit, None);
    }

    pub fn form_button(
        &mut self,
        face: &Face,
        name: &str,
        press: impl Fn() + Send + Sync + 'static,
    ) {
        let area = Self::slice(self.take(FORM_BUTTON), 0, FORM_WIDTH);
        self.button_in(area, face, name, press);
    }

    pub fn inset(&mut self, by: i32) {
        self.left += by;
        self.width -= by * 2;
    }

    pub(super) fn thin_box(&mut self, area: Area, sprite: i32) {
        self.tiled(area.inset(1), sprite);
        self.rectangle(area, DARK_LINE, false, 0);
        self.rectangle(area.inset(1), LIGHT_LINE, false, 0);
    }

    fn thin_body(&mut self, area: Area) {
        self.rectangle(area, DARK_LINE, false, 0);
        let inner = Area {
            left: area.left + 1,
            top: area.top + 1,
            width: area.width - 2,
            ..area
        };
        self.rectangle(inner, LIGHT_LINE, false, 0);
    }

    fn slice(area: Area, left: i32, width: i32) -> Area {
        Area {
            left: area.left + left,
            width,
            ..area
        }
    }

    pub fn picker(
        &mut self,
        name: &str,
        options: &[(&str, Option<i32>)],
        selected: usize,
        change: impl Fn(usize) + Send + Sync + 'static,
        settings: impl Fn() + Send + Sync + 'static,
    ) {
        let area = self.take(FORM_BUTTON);
        let menu = Self::slice(area, 0, PICKER_MENU);
        let gear = Self::slice(area, FORM_WIDTH - PICKER_SETTINGS, PICKER_SETTINGS);
        self.dropdown_in(menu, BACKING, name, options, selected, change);
        self.button_in(gear, &Face::icon(SETTINGS), "Settings", settings);
    }

    pub fn heading(&mut self, title: &str, value: &str) {
        let area = self.take(HEAD);
        self.thin_box(area, BACKING);
        self.heading_text(area, title, value);
    }

    fn heading_text(&mut self, area: Area, title: &str, value: &str) {
        let line = Self::slice(area, 6, area.width - 12);
        let bold = |text: &str| Label::new(text).font(Font::Bold).color(GOLD);
        self.text(line, &bold(title), false);
        self.aligned(line, &bold(value), RIGHT);
    }

    pub fn tracker(&mut self, tracker: &Tracker, press: impl Fn() + Send + Sync + 'static) {
        let area = self.tracker_body(tracker);
        let hit = Hit {
            action: "Select",
            name: &tracker.name,
            hover: true,
        };
        self.hit(area, hit, click(press));
        self.gap(EDGE);
    }

    pub fn tracker_row(&mut self, tracker: &Tracker) {
        let area = self.tracker_body(tracker);
        self.highlight(area);
        self.gap(EDGE);
    }

    fn tracker_body(&mut self, tracker: &Tracker) -> Area {
        let below = if tracker.below.is_some() {
            TRACKER_LINE
        } else {
            0
        };
        let area = self.take(TRACKER + below);
        self.fill(area, BLACK, TRACKER_SHADE);
        self.rectangle(area, BLACK, false, 0);
        let icon = Area {
            left: area.left + 3,
            top: area.top + if tracker.bar.is_some() { 3 } else { 12 },
            width: TRACKER_ICON,
            height: TRACKER_ICON,
        };
        self.image(icon, tracker.sprite);
        let top = if tracker.bar.is_some() { 4 } else { 12 };
        for (index, [name, value]) in (0..).zip(&tracker.left) {
            let line = Area {
                top: area.top + top + index * TRACKER_LINE,
                height: TRACKER_LINE,
                ..area
            };
            let end = area.width - 4;
            let (name_at, name_width, value_at) = match &tracker.right {
                Some(right) => {
                    let [name, value] = &right[index as usize];
                    let at = end - NUMBER - RIGHT_NAME;
                    self.text(
                        Self::slice(line, at + 6, RIGHT_NAME),
                        &small(name, PALE),
                        false,
                    );
                    let place = Self::slice(line, end - NUMBER, NUMBER);
                    self.aligned(place, &small(value, WHITE), RIGHT);
                    (at - NUMBER - LEFT_NAME, LEFT_NAME, at - NUMBER)
                }
                None => (TOTAL_LEFT, TOTAL_NAME, TOTAL_LEFT + TOTAL_NAME),
            };
            self.text(
                Self::slice(line, name_at, name_width),
                &small(name, PALE),
                false,
            );
            let place = Self::slice(line, value_at, NUMBER);
            self.aligned(place, &small(value, WHITE), RIGHT);
        }
        if let Some([name, value]) = &tracker.below {
            let line = Area {
                top: area.top + top + 2 * TRACKER_LINE,
                height: TRACKER_LINE,
                ..area
            };
            let value_at = area.width - 4 - NUMBER - RIGHT_NAME - NUMBER;
            let name_at = Self::slice(line, value_at - LEFT_NAME, RIGHT_NAME);
            self.text(name_at, &small(name, PALE), false);
            let place = Self::slice(line, value_at, NUMBER);
            self.aligned(place, &small(value, WHITE), RIGHT);
        }
        if let Some(bar) = &tracker.bar {
            let bar_area = Area {
                top: area.top + below,
                ..area
            };
            self.tracker_bar(bar_area, bar);
        }
        area
    }

    fn tracker_bar(&mut self, tracker: Area, bar: &TrackerBar) {
        let area = Area {
            left: tracker.left + 3,
            top: tracker.top + BAR_TOP,
            width: tracker.width - 6,
            height: BAR_HEIGHT,
        };
        self.fill(area, BAR_EMPTY, 0);
        let done = (area.width as f32 * bar.share.clamp(0.0, 1.0)) as i32;
        let color = if bar.done { BAR_DONE } else { BAR_FULL };
        self.fill(Self::slice(area, 0, done), color, 0);
        let line = Area {
            top: area.top + 1,
            ..area
        };
        let [left, middle, right] = &bar.texts;
        self.text(line, &small(middle, WHITE), true);
        self.text(Self::slice(line, 1, area.width), &small(left, PALE), false);
        self.aligned(
            Self::slice(line, 0, area.width - 3),
            &small(right, PALE),
            RIGHT,
        );
    }

    pub fn summary(&mut self, first: &IconButton, lines: [&str; 2], others: &[IconButton]) {
        let area = self.take(SUMMARY);
        self.thin_box(area, BACKING);
        self.icon_button(Self::slice(area, 4, SUMMARY_ICON), first);
        for (index, line) in (0..).zip(lines) {
            let place = Area {
                top: area.top + 8 + index * TRACKER_LINE,
                height: TRACKER_LINE,
                ..Self::slice(area, SUMMARY_LEFT, area.width - SUMMARY_LEFT)
            };
            self.text(place, &small(line, WHITE), false);
        }
        let from = area.width - 3 - SUMMARY_STEP * others.len() as i32;
        for (index, button) in (0..).zip(others) {
            let place = Self::slice(area, from + index * SUMMARY_STEP, SUMMARY_ICON);
            self.icon_button(place, button);
        }
    }

    fn icon_button(&mut self, area: Area, button: &IconButton) {
        let area = area.middle([SUMMARY_ICON; 2]);
        self.image(area, button.sprite);
        let hit = Hit {
            action: "Select",
            name: button.name,
            hover: true,
        };
        self.hit(area, hit, click(button.press));
        self.tooltip(button.name);
    }

    pub fn source_head(
        &mut self,
        [title, value]: [&str; 2],
        [action, name]: [&str; 2],
        ignored: bool,
        press: impl Fn() + Send + Sync + 'static,
    ) {
        self.gap(EDGE * 2);
        let area = self.take(HEAD);
        self.thin_box(area, BACKING);
        if ignored {
            self.fill(area.inset(2), IGNORED_TINT, IGNORED_SHADE);
        }
        self.heading_text(area, title, value);
        let hit = Hit {
            action,
            name,
            hover: true,
        };
        self.hit(area, hit, click(press));
    }

    pub fn source_note(&mut self, text: &str) {
        self.top -= 1;
        let area = self.take(20);
        self.thin_body(area);
        self.text(
            Self::slice(area, 4, area.width - 8),
            &small(text, GOLD),
            false,
        );
    }

    pub fn amounts(&mut self, item: [i32; 2], amounts: &[Amount]) {
        let area = self.take(amounts.len() as i32 * AMOUNT_LINE + 9);
        self.fill(area, BLACK, TRACKER_SHADE);
        self.rectangle(area, BLACK, false, 0);
        let icon = Self::slice(area, 4, ITEM_SIZE[0]);
        self.item_icon(icon.middle(ITEM_SIZE), item, op::SET_ITEM_WITHOUT_COUNT);
        for (index, amount) in (0..).zip(amounts) {
            let line = Area {
                top: area.top + 4 + index * AMOUNT_LINE,
                height: AMOUNT_LINE,
                ..area
            };
            let end = area.width - 6;
            self.text(
                Self::slice(line, AMOUNT_LEFT, AMOUNT_NAME),
                &small(amount.name, PALE),
                false,
            );
            let worth = Self::slice(line, end - AMOUNT_RATE - AMOUNT_WORTH, AMOUNT_WORTH);
            self.aligned(worth, &small(&amount.worth, amount.color), RIGHT);
            let rate = Self::slice(line, end - AMOUNT_RATE, AMOUNT_RATE);
            self.aligned(rate, &small(&amount.per_hour, PALE), RIGHT);
        }
        self.highlight(area);
        self.gap(EDGE);
    }

    pub fn slots_to_see(&mut self, slots: &[Slot]) {
        self.slot_grid(slots, None, None);
    }

    pub fn slots(
        &mut self,
        slots: &[Slot],
        chosen: Option<usize>,
        change: impl Fn(usize) + Send + Sync + 'static,
    ) {
        self.slot_grid(slots, chosen, Some(Arc::new(change)));
    }

    fn slot_grid(&mut self, slots: &[Slot], chosen: Option<usize>, change: Option<Pick>) {
        self.top -= 1;
        let rows = (slots.len() as i32 + SLOTS - 1) / SLOTS;
        let area = self.take(rows * (SLOT[1] + SLOT_GAP) + 3);
        self.thin_body(area);
        for (index, slot) in slots.iter().enumerate() {
            let (column, row) = (index as i32 % SLOTS, index as i32 / SLOTS);
            let place = Area {
                left: area.left + SLOT_INDENT + column * (SLOT[0] + SLOT_GAP),
                top: area.top + SLOT_TOP + row * (SLOT[1] + SLOT_GAP),
                width: SLOT[0],
                height: SLOT[1],
            };
            self.image(place, SLOT_SPRITES[usize::from(slot.ignored)]);
            if chosen == Some(index) {
                self.rectangle(place, SELECTED_COLOR, false, 0);
            }
            self.item_image(place.middle(ITEM_SIZE), &slot.item);
            if let Some(change) = change.clone() {
                let hit = Hit {
                    action: "Check",
                    name: &slot.item.name,
                    hover: true,
                };
                self.hit(place, hit, click(move || change(index)));
            } else {
                self.highlight(place);
            }
            if place.contains(self.mouse) && !self.outside(place) {
                let row = Area {
                    left: area.left,
                    width: area.width,
                    ..place
                };
                self.tooltip = Some((row, slot.about.clone()));
            }
        }
    }

    pub fn section(
        &mut self,
        title: &str,
        open: bool,
        entries: &[Entry],
        totals: &[Entry],
        press: impl Fn() + Send + Sync + 'static,
    ) {
        let head = self.take(HEAD);
        if open {
            let rows = (entries.len() as i32 + ENTRIES - 1) / ENTRIES;
            let totals_height = if totals.is_empty() { 0 } else { TOTALS + 5 };
            let body = self.take(rows * ENTRY_STEP + totals_height + SECTION_GAP);
            let body = Area {
                top: body.top - 1,
                height: body.height + 1,
                ..body
            };
            self.thin_box(body, BACKING);
            let top = body.top + SECTION_GAP + 1;
            for (index, entry) in (0..).zip(entries) {
                let column = body.width / ENTRIES;
                let icon = Area {
                    left: body.left + column * (index % ENTRIES) + column / 2 - ENTRY,
                    top: top + index / ENTRIES * ENTRY_STEP,
                    width: ENTRY,
                    height: ENTRY,
                };
                self.entry(body, icon, [ENTRY, ENTRY_TEXT], entry);
            }
            let room = body.width - TOTALS_INDENT * 2 - TOTALS_WIDTH;
            for (index, entry) in (0..).zip(totals) {
                let icon = Area {
                    left: body.left
                        + TOTALS_INDENT
                        + room * index / (totals.len() as i32 - 1).max(1),
                    top: top + rows * ENTRY_STEP,
                    width: TOTALS_ICON,
                    height: TOTALS,
                };
                self.entry(body, icon, [TOTALS, TOTALS_ICON], entry);
            }
        }
        self.thin_box(head, BACKING);
        let line = Self::slice(head, 12, head.width - 12);
        let bold = Label::new(title).font(Font::Bold).color(GOLD);
        self.text(line, &bold, false);
        let arrow = Self::slice(head, head.width - SUMMARY_ICON - 2, SUMMARY_ICON);
        self.image(
            arrow.middle([SUMMARY_ICON; 2]),
            if open { OPENED } else { CLOSED },
        );
        let hit = Hit {
            action: if open { "Collapse" } else { "Expand" },
            name: title,
            hover: true,
        };
        self.hit(head, hit, click(press));
        self.gap(SECTION_GAP);
    }

    fn entry(&mut self, body: Area, icon: Area, [text_left, text_width]: [i32; 2], entry: &Entry) {
        self.image(icon, entry.sprite);
        let text = Self::slice(icon, text_left, text_width);
        self.text(text, &Label::new(entry.text.as_str()).color(GOLD), true);
        let whole = Self::slice(icon, 0, text_left + text_width);
        if whole.contains(self.mouse) && !self.outside(whole) {
            let row = Self::slice(icon, body.left - icon.left, body.width);
            self.tooltip = Some((row, entry.about.clone()));
        }
    }
}
