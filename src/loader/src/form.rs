use std::collections::HashMap;

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::ScrollBounce;
use gpui_kit::component::scroll::{ScrollableElement, Scrollbar, ScrollbarMode};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, Render, Rgba, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    TestSupportExt, Window, div, prelude::FluentBuilder, px,
};
use injector::form::{self as spec_form};
use serde_json::{Map, Value, json};

use crate::icons::{self, Icons};
use crate::layouts::{self, Kind, Known, Layouts, Rules};
use crate::loot;
use crate::ui::fields::{self, NumberField, Range, TextField};
use crate::ui::{theme, widgets};

const STACK_BELOW: f32 = 420.0;

const COLUMN_GAP: f32 = 8.0;

const FIELD_GAP: f32 = 10.0;

const LIST_HEIGHT: f32 = 240.0;

const GRID_HEIGHT: f32 = 320.0;

const GRID_CELL_WIDTH: f32 = 64.0;

const GRID_ICON_ROW: f32 = icons::SLOT_SIZE.height + 4.0;

const GRID_RADIO: f32 = 12.0;

const NUMBER_WIDTH: f32 = 110.0;

const TEXT_WIDTH: f32 = 200.0;

const ROW_GAP: f32 = 24.0;

const HEADING_GAP: f32 = 12.0;

#[derive(Clone, Copy)]
struct Gaps {
    row: f32,
    heading: f32,
}

fn with_colon(label: &str) -> String {
    if label.ends_with(':') {
        label.to_owned()
    } else {
        format!("{label}:")
    }
}

pub enum FieldValue {
    Check(bool),
    Number(f64),
    Text(String),
    List(Vec<(String, String, bool)>),
    Grid(GridValue),
    Loot(Box<LootValue>),
    Tasks(TasksValue),
    Layout(Option<String>),
}

impl FieldValue {
    fn grid_mut(&mut self) -> Option<&mut GridValue> {
        match self {
            Self::Grid(value) => Some(value),
            Self::Loot(value) => value.grid.as_mut(),
            _ => None,
        }
    }
}

pub struct TasksValue {
    tasks: spec_form::Tasks,
    picked: Vec<spec_form::Task>,
}

pub struct GridValue {
    grid: spec_form::Grid,
    picked: Vec<usize>,
    query: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fetching {
    Waiting,
    Loading,
    Updating,
    Done,
}

type Loaded = (Result<loot::Table, String>, Option<Arc<loot::Prices>>);

pub struct LootValue {
    spec: spec_form::LootTable,
    saved: Option<Value>,
    table: Option<loot::Table>,
    prices: Option<Arc<loot::Prices>>,
    grid: Option<GridValue>,
    fetching: Fetching,
    error: Option<String>,
}

impl LootValue {
    fn new(spec: spec_form::LootTable, saved: Option<&Value>) -> Self {
        let mut value = Self {
            fetching: if spec.npcs.is_empty() {
                Fetching::Done
            } else {
                Fetching::Waiting
            },
            spec,
            saved: saved.cloned(),
            table: None,
            prices: None,
            grid: None,
            error: None,
        };
        if value.fetching == Fetching::Done {
            value.expand();
        }
        value
    }

    fn updatable(&self) -> bool {
        !self.spec.npcs.is_empty()
    }

    fn value(&self) -> Value {
        match &self.grid {
            Some(grid) => grid.grid.value(&grid.picked),
            None => self.saved.clone().unwrap_or_else(|| json!({})),
        }
    }

    fn expand(&mut self) {
        let rows = loot::with_items(
            self.table.as_ref().map_or(&[][..], |t| &t.rows),
            &self.spec.items,
        );
        let prices = self.prices.as_deref();
        let grid = self.spec.grid(rows.into_iter().map(|row| {
            let column = loot::column(&row, prices, &self.spec);
            spec_form::LootItem {
                id: row.id,
                name: row.name,
                noted: row.noted,
                column,
            }
        }));
        let saved = self.value();
        let query = self.grid.take().map(|g| g.query).unwrap_or_default();
        self.grid = Some(GridValue {
            picked: grid.picked(Some(&saved)),
            grid,
            query,
        });
    }

    fn arrived(&mut self, (table, prices): Loaded) {
        self.fetching = Fetching::Done;
        match table {
            Ok(table) => {
                self.table = Some(table);
                self.prices = prices;
                self.error = None;
                self.expand();
            }
            Err(error) => self.error = Some(error),
        }
    }
}

fn layout_kind(field: &Value) -> Option<Kind> {
    match spec_form::kind(field) {
        "equipment" => Some(Kind::Equipment),
        "inventory" => Some(Kind::Inventory),
        "prayer" => Some(Kind::Prayer),
        _ => None,
    }
}

struct KindRules([Rules; 3]);

impl KindRules {
    fn of(&self, kind: Kind) -> &Rules {
        &self.0[match kind {
            Kind::Equipment => 0,
            Kind::Inventory => 1,
            Kind::Prayer => 2,
        }]
    }
}

pub struct Form {
    pub title: String,
    spec: Value,
    values: HashMap<String, FieldValue>,
    rules: KindRules,
}

pub enum Outcome {
    Submitted(Value),
    Cancelled,
}

fn collect_one(value: &FieldValue) -> Value {
    match value {
        FieldValue::Check(b) => json!(b),
        FieldValue::Number(n) => spec_form::number_value(*n),
        FieldValue::Text(s) => json!(s),
        FieldValue::List(rows) => Value::Object(
            rows.iter()
                .map(|(id, _, on)| (id.clone(), json!(on)))
                .collect(),
        ),
        FieldValue::Grid(value) => value.grid.value(&value.picked),
        FieldValue::Loot(value) => value.value(),
        FieldValue::Tasks(value) => value.tasks.value(&value.picked),
        FieldValue::Layout(name) => json!(name),
    }
}

fn collect(values: &HashMap<String, FieldValue>) -> Map<String, Value> {
    values
        .iter()
        .map(|(id, value)| (id.clone(), collect_one(value)))
        .collect()
}

fn covers(kept: &Value, given: &Value) -> bool {
    match (kept, given) {
        (Value::Object(kept), Value::Object(given)) => given
            .iter()
            .all(|(id, value)| kept.get(id).is_some_and(|kept| covers(kept, value))),
        (Value::Array(kept), Value::Array(given)) => {
            kept.len() == given.len() && kept.iter().zip(given).all(|(k, g)| covers(k, g))
        }
        (Value::Number(kept), Value::Number(given)) => kept.as_f64() == given.as_f64(),
        _ => kept == given,
    }
}

fn number_bounds(spec: &Value, field: &Value, values: &HashMap<String, FieldValue>) -> (f64, f64) {
    spec_form::number_bounds(spec, field, |id| match values.get(id) {
        Some(FieldValue::Number(n)) => Some(*n),
        _ => None,
    })
}

fn value_of(field: &Value, saved: Option<&Value>) -> Option<FieldValue> {
    if layout_kind(field).is_some() {
        let name = saved.and_then(|v| v.as_str().or_else(|| v.get("name")?.as_str()));
        return Some(FieldValue::Layout(name.map(str::to_owned)));
    }
    if spec_form::kind(field) == "grid" {
        let grid = spec_form::Grid::parse(field).ok()?;
        return Some(FieldValue::Grid(GridValue {
            picked: grid.picked(saved),
            grid,
            query: String::new(),
        }));
    }
    if spec_form::kind(field) == "loot_table" {
        let spec = spec_form::LootTable::parse(field).ok()?;
        return Some(FieldValue::Loot(Box::new(LootValue::new(spec, saved))));
    }
    if spec_form::kind(field) == "tasks" {
        let tasks = spec_form::Tasks::parse(field).ok()?;
        return Some(FieldValue::Tasks(TasksValue {
            picked: tasks.picked(saved),
            tasks,
        }));
    }
    let default = spec_form::default_value(field)?;
    if spec_form::kind(field) == "list" {
        let rows = spec_form::items(field)
            .into_iter()
            .map(|(id, label, on)| {
                let ticked = saved
                    .and_then(|s| s.get(&id))
                    .and_then(Value::as_bool)
                    .unwrap_or(on);
                (id, label, ticked)
            })
            .collect();
        return Some(FieldValue::List(rows));
    }
    let pick = |v: &Value| match spec_form::kind(field) {
        "check" => v.as_bool().map(FieldValue::Check),
        "number" => v.as_f64().map(FieldValue::Number),
        "choice" => v
            .as_str()
            .filter(|s| spec_form::options(field).iter().any(|o| o == s))
            .map(|s| FieldValue::Text(s.to_owned())),
        _ => v.as_str().map(|s| FieldValue::Text(s.to_owned())),
    };
    saved.and_then(pick).or_else(|| pick(&default))
}

impl Form {
    pub fn new(spec: Value, remembered: Option<&Map<String, Value>>) -> Self {
        let title = spec
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Script settings")
            .to_owned();
        let mut values = HashMap::new();
        for field in spec_form::fields(&spec) {
            if let Some(id) = spec_form::id(field)
                && let Some(value) = value_of(field, remembered.and_then(|r| r.get(id)))
            {
                values.insert(id.to_owned(), value);
            }
        }
        let rules = KindRules(
            [Kind::Equipment, Kind::Inventory, Kind::Prayer].map(|kind| {
                let mut rules = Rules::default();
                for field in spec_form::fields(&spec) {
                    if layout_kind(field) == Some(kind) {
                        let mut required = spec_form::required(field);
                        required.retain(|rule| !rules.required.contains(rule));
                        rules.required.extend(required);
                        rules.locked.extend(spec_form::locked(field));
                    }
                }
                rules
            }),
        );
        let mut form = Self {
            title,
            spec,
            values,
            rules,
        };
        form.fit_numbers();
        for field in spec_form::fields(&form.spec.clone()) {
            if let Some(id) = spec_form::id(field).filter(|_| spec_form::presets(field).is_some()) {
                form.apply_preset(id);
            }
        }
        form
    }

    fn field(&self, id: &str) -> Option<&Value> {
        spec_form::fields(&self.spec)
            .iter()
            .find(|field| spec_form::id(field) == Some(id))
    }

    fn apply_preset(&mut self, choice: &str) {
        let Some(field) = self.field(choice).cloned() else {
            return;
        };
        let Some(FieldValue::Text(chosen)) = self.values.get(choice) else {
            return;
        };
        let Some(preset) = spec_form::preset(&field, chosen).cloned() else {
            return;
        };
        for (target, value) in preset {
            let set = self
                .field(&target)
                .and_then(|target_field| value_of(target_field, Some(&value)));
            if let Some(set) = set {
                self.values.insert(target, set);
            }
        }
    }

    fn follow_presets(&mut self, changed: &str) {
        for field in spec_form::fields(&self.spec.clone()) {
            let (Some(choice), Some(presets)) = (spec_form::id(field), spec_form::presets(field))
            else {
                continue;
            };
            if choice == changed {
                self.apply_preset(choice);
                continue;
            }
            let Some(FieldValue::Text(chosen)) = self.values.get(choice) else {
                continue;
            };
            let Some(preset) = presets.get(chosen).and_then(Value::as_object) else {
                continue;
            };
            if !preset.contains_key(changed) {
                continue;
            }
            let matches = preset.iter().all(|(target, value)| {
                self.values.get(target).is_some_and(|kept| {
                    let kept = collect_one(kept);
                    match (kept.as_f64(), value.as_f64()) {
                        (Some(a), Some(b)) => a == b,
                        _ => &kept == value,
                    }
                })
            });
            if !matches && let Some(custom) = spec_form::custom_option(field) {
                self.values
                    .insert(choice.to_owned(), FieldValue::Text(custom));
            }
        }
    }

    fn fit_numbers(&mut self) {
        for field in spec_form::fields(&self.spec) {
            let Some(id) = spec_form::id(field).filter(|_| spec_form::kind(field) == "number")
            else {
                continue;
            };
            let (low, high) = number_bounds(&self.spec, field, &self.values);
            if let Some(FieldValue::Number(n)) = self.values.get_mut(id) {
                *n = n.max(low).min(high);
            }
        }
    }

    pub fn rules(&self, kind: Kind) -> &Rules {
        self.rules.of(kind)
    }

    pub fn has_layout(&self, kind: Kind) -> bool {
        spec_form::fields(&self.spec)
            .iter()
            .any(|field| layout_kind(field) == Some(kind))
    }

    pub fn remembered(&self) -> Map<String, Value> {
        collect(&self.values)
    }

    pub fn refused(&self, given: &Map<String, Value>, layouts: &Layouts) -> Vec<String> {
        given
            .iter()
            .filter_map(|(id, value)| {
                let Some(kept) = self.values.get(id) else {
                    return Some(format!("there's no setting \"{id}\""));
                };
                let kind = spec_form::fields(&self.spec)
                    .iter()
                    .find(|field| spec_form::id(field) == Some(id))
                    .and_then(layout_kind);
                let fits = match (kind, value.as_str()) {
                    (Some(kind), Some(name)) => kind.names(layouts).contains(&name),
                    _ => covers(&collect_one(kept), value),
                };
                (!fits).then(|| match kind {
                    Some(kind) => format!(
                        "\"{id}\" takes the name of a saved {} layout, not {value}",
                        kind.label().to_lowercase()
                    ),
                    None => format!("\"{id}\" doesn't accept {value}"),
                })
            })
            .collect()
    }

    pub fn submit_label(&self) -> &str {
        self.spec
            .get("submit")
            .and_then(Value::as_str)
            .unwrap_or("Start")
    }

    pub fn submitted(&self, layouts: &Layouts, known: &Known) -> Outcome {
        let mut values = collect(&self.values);
        let rules = &self.rules;
        for field in spec_form::fields(&self.spec) {
            if let (Some(kind), Some(id)) = (layout_kind(field), spec_form::id(field)) {
                let chosen = values.get(id).and_then(Value::as_str).unwrap_or("");
                values.insert(
                    id.to_owned(),
                    kind.value_of(layouts, chosen, rules.of(kind), known),
                );
            }
        }
        Outcome::Submitted(Value::Object(values))
    }

    pub fn render(
        &mut self,
        ui: &mut FormUi,
        layouts: &Layouts,
        icons: &mut Icons,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Self {
            spec,
            values,
            rules,
            ..
        } = self;
        let fields = spec_form::fields(spec);
        let columns = spec
            .get("columns")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let gaps = Gaps {
            row: spec_form::row_gap(spec).map_or(ROW_GAP, |g| g as f32),
            heading: spec_form::heading_gap(spec).map_or(HEADING_GAP, |g| g as f32),
        };
        let mut place = Place {
            spec,
            ui,
            layouts,
            icons,
            rules,
            gaps,
            in_task: false,
        };
        if !columns {
            return show_form(fields, values, &mut place, window, cx).into_any_element();
        }
        let (checks, others): (Vec<&Value>, Vec<&Value>) = fields
            .iter()
            .partition(|field| spec_form::kind(field) == "check");
        let column = |fields: Div| {
            fields
                .flex_1()
                .min_w(px(STACK_BELOW / 2.0 - COLUMN_GAP / 2.0))
        };
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap_x(px(COLUMN_GAP))
            .gap_y(px(FIELD_GAP))
            .child(column(show_fields(others, values, &mut place, window, cx)))
            .child(column(show_fields(checks, values, &mut place, window, cx)))
            .into_any_element()
    }
}

#[cfg(test)]
impl Form {
    pub fn loot_shown(
        &mut self,
        id: &str,
        table: Option<Result<loot::Table, String>>,
        prices: Option<loot::Prices>,
    ) {
        if let Some(FieldValue::Loot(value)) = self.values.get_mut(id) {
            match table {
                Some(table) => value.arrived((table, prices.map(Arc::new))),
                None => value.fetching = Fetching::Loading,
            }
        }
    }
}

pub type WithForm = Rc<dyn Fn(&mut App, &mut dyn FnMut(&mut Form))>;

type Change = Rc<dyn Fn(&mut App, &mut dyn FnMut(&mut FieldValue))>;

pub struct FormUi {
    with: WithForm,
    numbers: HashMap<String, NumberField>,
    texts: HashMap<String, TextField>,
}

impl FormUi {
    pub fn new(with: impl Fn(&mut App, &mut dyn FnMut(&mut Form)) + 'static) -> Self {
        Self {
            with: Rc::new(with),
            numbers: HashMap::new(),
            texts: HashMap::new(),
        }
    }

    fn change(&self, id: &str) -> Change {
        let (with, id) = (self.with.clone(), id.to_owned());
        Rc::new(move |cx, change| {
            with(cx, &mut |form| {
                if let Some(value) = form.values.get_mut(&id) {
                    change(value);
                }
                form.follow_presets(&id);
                form.fit_numbers();
            })
        })
    }
}

struct Place<'a> {
    spec: &'a Value,
    ui: &'a mut FormUi,
    layouts: &'a Layouts,
    icons: &'a mut Icons,
    rules: &'a KindRules,
    gaps: Gaps,
    in_task: bool,
}

fn visible(field: &Value, values: &HashMap<String, FieldValue>) -> bool {
    spec_form::is_visible(field, |id| values.get(id).map(collect_one))
}

fn show_form(
    fields: &[Value],
    values: &mut HashMap<String, FieldValue>,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let tabbed = |field: &Value| spec_form::tab(field).is_some();
    let start = fields.iter().position(tabbed).unwrap_or(fields.len());
    let (before, rest) = fields.split_at(start);
    let (tabs, after) = rest.split_at(rest.iter().take_while(|field| tabbed(field)).count());
    let above = show_fields(before, values, place, window, cx);
    let Some(tabs) = show_tabs(tabs, values, place, window, cx) else {
        return above
            .children((!after.is_empty()).then(|| show_fields(after, values, place, window, cx)));
    };
    let gap = px((place.gaps.heading - FIELD_GAP).max(0.0));
    above
        .child(tabs.when(!before.is_empty(), |this| this.mt(gap)))
        .children((!after.is_empty()).then(|| show_fields(after, values, place, window, cx)))
}

fn show_tabs(
    fields: &[Value],
    values: &mut HashMap<String, FieldValue>,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> Option<Div> {
    let mut names: Vec<&str> = Vec::new();
    for field in fields.iter().filter(|field| visible(field, values)) {
        if let Some(name) = spec_form::tab(field)
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let first = *names.first()?;
    let picked = window.use_keyed_state("form-tab-picked", cx, |_, _| String::new());
    let open = names
        .iter()
        .copied()
        .find(|name| name == picked.read(cx))
        .unwrap_or(first);
    let strip = names
        .iter()
        .enumerate()
        .fold(widgets::tab_strip(), |strip, (i, &name)| {
            let (picked, target) = (picked.clone(), name.to_owned());
            strip.child(
                widgets::tab_value(
                    ("form-tab", i),
                    name.to_owned(),
                    name == open,
                    move |_, _, cx| {
                        picked.update(cx, |picked, cx| {
                            picked.clone_from(&target);
                            cx.notify();
                        })
                    },
                )
                .test_support(),
            )
        });
    let shown = fields
        .iter()
        .filter(|field| spec_form::tab(field) == Some(open));
    let content = show_fields(shown, values, place, window, cx);
    Some(
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(strip)
            .child(widgets::tab_panel().child(content)),
    )
}

fn show_fields<'a>(
    fields: impl IntoIterator<Item = &'a Value>,
    values: &mut HashMap<String, FieldValue>,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let shown: Vec<&Value> = fields
        .into_iter()
        .filter(|field| visible(field, values))
        .collect();
    let mut column = div().flex().flex_col().items_start().gap(px(FIELD_GAP));
    let mut rest = shown.as_slice();
    while let Some(first) = rest.first() {
        let len = spec_form::row(first).map_or(1, |row| {
            rest.iter()
                .take_while(|field| spec_form::row(field) == Some(row))
                .count()
        });
        let at_top = rest.len() == shown.len();
        let (line, after) = rest.split_at(len);
        rest = after;
        if !at_top && spec_form::kind(first) == "label" && spec_form::heading(first).is_some() {
            column = column.child(div().h(px(place.gaps.heading - FIELD_GAP).max(px(0.0))));
        }
        if len == 1 {
            column = column.children(show_field(first, values, place, window, cx));
        } else {
            let row = line.iter().fold(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(px(place.gaps.row))
                    .gap_y(px(FIELD_GAP)),
                |row, field| row.children(show_field(field, values, place, window, cx)),
            );
            column = column.child(row);
        }
    }
    column
}

fn show_field(
    field: &Value,
    values: &mut HashMap<String, FieldValue>,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if !visible(field, values) {
        return None;
    }
    let checked = |id: &str| matches!(values.get(id), Some(FieldValue::Check(true)));
    let usable = spec_form::enabled_by(field).is_none_or(checked)
        && !spec_form::disabled_by(field).is_some_and(checked);
    let bounds = number_bounds(place.spec, field, values);
    let id = spec_form::id(field).unwrap_or_default();
    let change = place.ui.change(id);
    let value = values.get_mut(id);
    field_ui(field, value, bounds, usable, id, change, place, window, cx)
}

fn text(label: &str, usable: bool) -> Div {
    div()
        .when(!usable, |this| this.text_color(theme::COMMENT))
        .child(label.to_owned())
}

#[allow(clippy::too_many_arguments)]
fn field_ui(
    field: &Value,
    value: Option<&mut FieldValue>,
    bounds: (f64, f64),
    usable: bool,
    key: &str,
    change: Change,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let label = field
        .get("label")
        .or_else(|| field.get("text"))
        .and_then(Value::as_str)
        .or_else(|| spec_form::id(field))
        .unwrap_or("");
    let id = spec_form::id(field).unwrap_or(label).to_owned();
    let number = |key: &str| field.get(key).and_then(Value::as_f64);
    let element = match (spec_form::kind(field), value) {
        ("label", _) => match spec_form::heading(field) {
            Some(1) => widgets::heading(label.to_owned()),
            Some(_) => widgets::strong(label.to_owned())
                .text_size((theme::body() + theme::heading()) / 2.0),
            None => text(label, usable),
        }
        .when(spec_form::warning(field), |this| {
            this.text_color(theme::RED)
        })
        .into_any_element(),
        ("list", Some(FieldValue::List(rows))) => {
            let scroll = window
                .use_keyed_state(format!("form-list-{id}"), cx, |_, _| {
                    ScrollHandle::default()
                })
                .read(cx)
                .clone();
            let list = rows.iter().enumerate().fold(
                div().flex().flex_col(),
                |list, (i, (_, row_label, on))| {
                    let change = change.clone();
                    list.child(
                        div()
                            .id(format!("form-list-row-{id}-{i}"))
                            .px(px(4.0))
                            .py(px(3.0))
                            .when(i % 2 == 1, |this| this.bg(theme::BG_FLOAT))
                            .when(usable, |this| this.hover(|style| style.bg(theme::BG_HL)))
                            .child(fields::checkbox(
                                ("form-list", i),
                                row_label.clone(),
                                *on,
                                usable,
                                move |on, cx| {
                                    change(cx, &mut |value| {
                                        if let FieldValue::List(rows) = value
                                            && let Some(row) = rows.get_mut(i)
                                        {
                                            row.2 = on;
                                        }
                                    })
                                },
                            )),
                    )
                },
            );
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(theme::LINE_GAP)
                .when(!label.is_empty(), |this| this.child(text(label, usable)))
                .child(
                    div()
                        .w_full()
                        .p(px(6.0))
                        .border_1()
                        .border_color(theme::BORDER)
                        .rounded(px(2.0))
                        .child(
                            div()
                                .relative()
                                .child(ScrollBounce::new(
                                    format!("form-list-bounce-{id}"),
                                    &scroll,
                                    div()
                                        .id(format!("form-list-scroll-{id}"))
                                        .max_h(px(LIST_HEIGHT))
                                        .overflow_y_scroll()
                                        .track_scroll(&scroll)
                                        .child(list),
                                ))
                                .child(
                                    div().absolute().inset_0().child(
                                        Scrollbar::vertical(&scroll)
                                            .id(format!("form-list-scrollbar-{id}"))
                                            .mode(ScrollbarMode::Always),
                                    ),
                                ),
                        ),
                )
                .into_any_element()
        }
        ("grid", Some(FieldValue::Grid(value))) => grid_ui(
            &id, label, value, false, None, usable, change, place, window, cx,
        ),
        ("loot_table", Some(FieldValue::Loot(value))) => {
            loot_ui(&id, label, value, usable, change, place, window, cx)
        }
        ("tasks", Some(FieldValue::Tasks(value))) => {
            tasks_ui(&id, label, value, usable, change, place, window, cx)
        }
        ("check", Some(FieldValue::Check(on))) => fields::checkbox(
            format!("form-check-{key}"),
            label.to_owned(),
            *on,
            usable,
            move |on, cx| {
                change(cx, &mut |value| {
                    if let FieldValue::Check(b) = value {
                        *b = on;
                    }
                })
            },
        )
        .when_some(spec_form::tooltip(field), |this, tooltip| {
            this.tooltip(tooltip.to_owned())
        })
        .into_any_element(),
        ("number", Some(FieldValue::Number(n))) => {
            let range = Range::new(bounds.0..=bounds.1);
            let range = if field
                .get("integer")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                range.integer()
            } else {
                number("step").map_or(range, |step| range.step(step))
            };
            let input = place.ui.numbers.entry(key.to_owned()).or_insert_with(|| {
                NumberField::new(
                    range,
                    move |shown, _, cx| {
                        change(cx, &mut |value| {
                            if let FieldValue::Number(n) = value {
                                *n = shown;
                            }
                        })
                    },
                    window,
                    cx,
                )
            });
            input.set_range(range);
            input.sync(*n, window, cx);
            let input = input.input(usable).w(px(NUMBER_WIDTH));
            if spec_form::stacked(field) {
                return Some(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(theme::LINE_GAP)
                        .child(text(&with_colon(label), usable))
                        .child(input)
                        .into_any_element(),
                );
            }
            let label = text(label, usable).min_w_0();
            let row = div().flex().items_center().gap(theme::ITEM_GAP);
            if spec_form::box_first(field) {
                row.child(input).child(label)
            } else {
                row.child(label).child(input)
            }
            .into_any_element()
        }
        ("choice", Some(FieldValue::Text(selected))) => {
            let picks = spec_form::options(field)
                .into_iter()
                .map(|option| {
                    let change = change.clone();
                    let chosen = option.clone();
                    fields::Pick::new(option.clone(), *selected == option, move |cx| {
                        change(cx, &mut |value| {
                            if let FieldValue::Text(text) = value {
                                text.clone_from(&chosen);
                            }
                        })
                    })
                })
                .collect();
            div()
                .flex()
                .map(|this| {
                    if place.in_task {
                        this.items_center().gap(theme::ITEM_GAP)
                    } else {
                        this.flex_col().items_start().gap(theme::LINE_GAP)
                    }
                })
                .when(!label.is_empty(), |this| {
                    this.child(text(&with_colon(label), usable))
                })
                .child(fields::select(
                    format!("form-choice-{key}"),
                    selected.clone(),
                    picks,
                    usable,
                    None,
                ))
                .into_any_element()
        }
        (_, Some(FieldValue::Text(value))) => {
            let input = place.ui.texts.entry(key.to_owned()).or_insert_with(|| {
                TextField::new(
                    "",
                    move |typed, cx| {
                        change(cx, &mut |value| {
                            if let FieldValue::Text(text) = value {
                                text.clone_from(&typed);
                            }
                        })
                    },
                    window,
                    cx,
                )
            });
            input.sync(value, window, cx);
            div()
                .flex()
                .items_center()
                .gap(theme::ITEM_GAP)
                .child(text(label, usable))
                .child(input.input(usable).w(px(TEXT_WIDTH)))
                .into_any_element()
        }
        (_, Some(FieldValue::Layout(chosen))) => {
            let kind = layout_kind(field)?;
            let picker = layouts::picker(
                kind,
                place.layouts,
                chosen,
                &id,
                place.rules.of(kind),
                usable,
                move |name, cx| {
                    change(cx, &mut |value| {
                        if let FieldValue::Layout(chosen) = value {
                            chosen.clone_from(&name);
                        }
                    })
                },
            );
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(theme::LINE_GAP)
                .child(text(
                    &with_colon(if label.is_empty() {
                        kind.label()
                    } else {
                        label
                    }),
                    usable,
                ))
                .child(picker)
                .into_any_element()
        }
        _ => return None,
    };
    Some(element)
}

fn grid_radio(color: Option<Rgba>, selected: bool, open: bool) -> Div {
    let ring = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(GRID_RADIO))
        .rounded_full();
    match (selected, color) {
        (true, Some(color)) => ring.bg(color),
        (true, None) => ring.border_1().border_color(theme::FG).child(
            div()
                .size(px(GRID_RADIO / 2.0))
                .rounded_full()
                .bg(theme::FG),
        ),
        (false, _) => ring
            .border_1()
            .border_color(theme::alpha(theme::COMMENT, if open { 1.0 } else { 0.35 })),
    }
}

#[allow(clippy::too_many_arguments)]
fn grid_ui(
    id: &str,
    label: &str,
    value: &GridValue,
    pictures: bool,
    footer: Option<AnyElement>,
    usable: bool,
    change: Change,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let GridValue {
        grid,
        picked,
        query,
    } = value;
    let set = {
        let change = change.clone();
        move |rows: Vec<usize>, column: usize, cx: &mut App| {
            change(cx, &mut |value| {
                if let Some(value) = value.grid_mut() {
                    for &row in &rows {
                        if let Some(pick) = value.picked.get_mut(row) {
                            *pick = column;
                        }
                    }
                }
            })
        }
    };
    let set = Rc::new(set);
    let search = place.ui.texts.entry(id.to_owned()).or_insert_with(|| {
        let change = change.clone();
        TextField::new(
            &grid.search,
            move |typed, cx| {
                change(cx, &mut |value| {
                    if let Some(value) = value.grid_mut() {
                        value.query.clone_from(&typed);
                    }
                })
            },
            window,
            cx,
        )
    });
    search.sync(query, window, cx);
    let needle = query.trim().to_lowercase();
    let shown: Vec<usize> = grid
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| needle.is_empty() || item.label.to_lowercase().contains(&needle))
        .map(|(i, _)| i)
        .collect();
    let counts: Vec<usize> = (0..grid.columns.len())
        .map(|c| grid.count(picked, c))
        .collect();
    let color = |c: usize| grid.columns[c].color.map(gpui_kit::rgb);
    let small = |text: String| {
        div()
            .text_size(theme::small())
            .text_color(theme::COMMENT)
            .child(text)
    };
    let header = grid.columns.iter().enumerate().fold(
        div()
            .flex()
            .items_center()
            .px(px(6.0))
            .pb(px(4.0))
            .border_b_1()
            .border_color(theme::BORDER)
            .child(widgets::strong(label.to_owned()).flex_1().min_w_0()),
        |header, (c, column)| {
            let title = div()
                .flex()
                .items_baseline()
                .gap(px(3.0))
                .child(widgets::strong(column.label.clone()))
                .when_some(column.max, |this, max| {
                    this.child(small(format!("{}/{max}", counts[c])))
                });
            let below = match column.max {
                Some(_) => small("\u{2014}".to_owned()).into_any_element(),
                None => {
                    let rows: Vec<usize> = shown
                        .iter()
                        .copied()
                        .filter(|&i| grid.items[i].allows(c))
                        .collect();
                    let set = set.clone();
                    small("all".to_owned())
                        .id(format!("form-grid-all-{id}-{c}"))
                        .when(usable && !rows.is_empty(), |this| {
                            this.cursor_pointer()
                                .hover(|style| style.text_color(theme::FG))
                                .on_click(move |_, _, cx| set(rows.clone(), c, cx))
                        })
                        .test_support()
                        .into_any_element()
                }
            };
            header.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_none()
                    .w(px(GRID_CELL_WIDTH))
                    .child(title)
                    .child(below),
            )
        },
    );
    let row_height = if pictures {
        px(GRID_ICON_ROW)
    } else {
        theme::row_height()
    };
    let rows = shown
        .iter()
        .enumerate()
        .fold(div().flex().flex_col(), |rows, (n, &i)| {
            let item = &grid.items[i];
            let name = div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_baseline()
                .gap(px(6.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(item.label.clone())
                .when_some(item.detail.clone(), |this, detail| {
                    this.child(small(detail))
                });
            let row = grid.columns.iter().enumerate().fold(
                div()
                    .id(format!("form-grid-row-{id}-{i}"))
                    .flex()
                    .items_center()
                    .h(row_height)
                    .px(px(6.0))
                    .when(n % 2 == 1, |this| this.bg(theme::BG_FLOAT))
                    .when(usable, |this| this.hover(|style| style.bg(theme::BG_HL)))
                    .when(!usable, |this| this.text_color(theme::COMMENT))
                    .when(pictures, |this| {
                        this.child(
                            icons::slot(
                                place.icons.named(loot::item_of(&item.label), item.noted),
                                &item.label,
                            )
                            .mr(theme::ITEM_GAP),
                        )
                    })
                    .child(name),
                |row, (c, column)| {
                    let selected = picked[i] == c;
                    let open =
                        usable && item.allows(c) && column.max.is_none_or(|max| counts[c] < max);
                    let set = set.clone();
                    row.child(
                        div()
                            .id(format!("form-grid-{id}-{i}-{c}"))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .w(px(GRID_CELL_WIDTH))
                            .h(row_height - px(4.0))
                            .border_1()
                            .border_color(theme::alpha(theme::BLUE, 0.0))
                            .when(selected, |this| this.bg(theme::BG_HL))
                            .child(grid_radio(color(c), selected, open))
                            .when(open && !selected, |this| {
                                this.cursor_pointer()
                                    .hover(|style| style.border_color(theme::BLUE))
                                    .on_click(move |_, _, cx| set(vec![i], c, cx))
                            })
                            .test_support(),
                    )
                },
            );
            rows.child(row)
        });
    let rows = if shown.is_empty() {
        rows.child(widgets::weak("No matches").px(px(6.0)).py(px(4.0)))
    } else {
        rows
    };
    let summary = grid.columns.iter().enumerate().fold(
        div().flex().flex_wrap().items_baseline().gap_x(px(4.0)),
        |summary, (c, column)| {
            summary
                .when(c > 0, |this| this.child(small("\u{b7}".to_owned())))
                .child(
                    widgets::strong(counts[c].to_string())
                        .text_color(color(c).unwrap_or(theme::FG)),
                )
                .child(small(column.summary.clone()))
        },
    );
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .p(px(6.0))
        .border_1()
        .border_color(theme::BORDER)
        .rounded(px(2.0))
        .child(search.input(usable).w_full())
        .child(header)
        .child(
            div()
                .max_h(px(GRID_HEIGHT))
                .overflow_y_scrollbar()
                .id(format!("form-grid-scroll-{id}"))
                .child(rows),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .justify_between()
                .gap_x(px(12.0))
                .text_size(theme::small())
                .child(summary)
                .when_some(grid.note.clone(), |this, note| this.child(small(note)))
                .children(footer),
        )
        .into_any_element()
}

fn fetch_loot(npcs: Vec<u32>, update: bool, change: Change, cx: &mut App) {
    let (send, receive) = async_channel::bounded::<Loaded>(1);
    std::thread::spawn(move || {
        let table = if update {
            loot::update(&npcs)
        } else {
            loot::table(&npcs)
        };
        let prices = table.as_ref().ok().and_then(|_| loot::prices().ok());
        send.send_blocking((table, prices)).ok();
    });
    cx.spawn(async move |cx| {
        let Ok(loaded) = receive.recv().await else {
            return;
        };
        let mut loaded = Some(loaded);
        cx.update(|cx| {
            change(cx, &mut |value| {
                if let FieldValue::Loot(value) = value
                    && let Some(loaded) = loaded.take()
                {
                    value.arrived(loaded);
                }
            })
        });
    })
    .detach();
}

#[allow(clippy::too_many_arguments)]
fn loot_ui(
    id: &str,
    label: &str,
    value: &mut LootValue,
    usable: bool,
    change: Change,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if value.fetching == Fetching::Waiting {
        value.fetching = Fetching::Loading;
        fetch_loot(value.spec.npcs.clone(), false, change.clone(), cx);
    }
    let retry = {
        let (change, npcs, update) = (
            change.clone(),
            value.spec.npcs.clone(),
            value.grid.is_some(),
        );
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
            let started = std::cell::Cell::new(false);
            change(cx, &mut |value| {
                if let FieldValue::Loot(value) = value
                    && value.fetching == Fetching::Done
                {
                    value.fetching = if update {
                        Fetching::Updating
                    } else {
                        Fetching::Loading
                    };
                    started.set(true);
                }
            });
            if started.get() {
                fetch_loot(npcs.clone(), update, change.clone(), cx);
            }
        }
    };
    let failure = value.error.clone().map(|error| {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme::ITEM_GAP)
            .child(widgets::error(error))
            .child(widgets::button(
                format!("form-loot-retry-{id}"),
                "Retry",
                value.fetching == Fetching::Done,
                retry.clone(),
            ))
    });
    let Some(grid) = &value.grid else {
        let waiting = div()
            .flex()
            .items_center()
            .gap(theme::ITEM_GAP)
            .child(gpui_kit::component::spinner::Spinner::new())
            .child(widgets::weak("Loading drops from the wiki\u{2026}"));
        return div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(6.0))
            .p(px(6.0))
            .border_1()
            .border_color(theme::BORDER)
            .rounded(px(2.0))
            .child(widgets::strong(label.to_owned()))
            .map(|this| match failure {
                Some(failure) if value.fetching == Fetching::Done => this.child(failure),
                _ => this.child(waiting),
            })
            .into_any_element();
    };
    let footer = value.updatable().then(|| {
        let fetched = value
            .table
            .as_ref()
            .map(|t| format!("fetched {}", t.fetched))
            .unwrap_or_default();
        let small = |text: String| {
            div()
                .text_size(theme::small())
                .text_color(theme::COMMENT)
                .child(text)
        };
        let update = small("Update from wiki".to_owned())
            .id(format!("form-loot-update-{id}"))
            .when(usable && value.fetching == Fetching::Done, |this| {
                let retry = retry.clone();
                this.cursor_pointer()
                    .hover(|style| style.text_color(theme::FG))
                    .on_click(retry)
            });
        div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x(px(4.0))
            .map(|this| {
                if value.fetching == Fetching::Updating {
                    this.child(small("Updating from the wiki\u{2026}".to_owned()))
                } else {
                    this.child(update)
                }
            })
            .child(small("\u{b7}".to_owned()))
            .child(small(fetched))
            .children(failure)
            .into_any_element()
    });
    grid_ui(
        id, label, grid, true, footer, usable, change, place, window, cx,
    )
}

type EditTasks = Rc<dyn Fn(&mut App, &dyn Fn(&spec_form::Tasks, &mut Vec<spec_form::Task>))>;

#[derive(Clone)]
struct DraggedTask {
    field: String,
    row: usize,
    label: String,
}

struct TaskGhost {
    dragged: DraggedTask,
    offset: Point<Pixels>,
}

impl Render for TaskGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .left(self.offset.x)
            .top(self.offset.y - px(12.0))
            .px(px(8.0))
            .py(px(4.0))
            .bg(theme::BG_HL)
            .border_1()
            .border_color(theme::BORDER)
            .rounded(px(2.0))
            .text_color(theme::FG)
            .child(self.dragged.label.clone())
    }
}

fn move_task(picked: &mut Vec<spec_form::Task>, from: usize, to: usize) {
    if from == to || from >= picked.len() || to >= picked.len() {
        return;
    }
    let task = picked.remove(from);
    picked.insert(to, task);
}

#[allow(clippy::too_many_arguments)]
fn task_field(
    id: &str,
    row: usize,
    task: &spec_form::Task,
    type_id: &str,
    field: &Value,
    usable: bool,
    change: &Change,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let field_id = spec_form::id(field)?.to_owned();
    let mut current = value_of(field, task.values.get(&field_id))?;
    let key = format!("{id}/{row}/{type_id}/{field_id}");
    let kind = task.kind;
    let (change, owned) = (change.clone(), field.clone());
    let change: Change = Rc::new(move |cx, apply| {
        change(cx, &mut |value| {
            if let FieldValue::Tasks(value) = value
                && let Some(task) = value.picked.get_mut(row)
                && task.kind == kind
                && let Some(mut current) = value_of(&owned, task.values.get(&field_id))
            {
                apply(&mut current);
                task.values.insert(field_id.clone(), collect_one(&current));
            }
        })
    });
    let bounds = spec_form::number_bounds(&Value::Null, field, |_| None);
    place.in_task = true;
    let element = field_ui(
        field,
        Some(&mut current),
        bounds,
        usable,
        &key,
        change,
        place,
        window,
        cx,
    );
    place.in_task = false;
    element
}

#[allow(clippy::too_many_arguments)]
fn tasks_ui(
    id: &str,
    label: &str,
    value: &TasksValue,
    usable: bool,
    change: Change,
    place: &mut Place,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let TasksValue { tasks, picked } = value;
    let edit: EditTasks = {
        let change = change.clone();
        Rc::new(move |cx, edit| {
            change(cx, &mut |value| {
                if let FieldValue::Tasks(value) = value {
                    edit(&value.tasks, &mut value.picked);
                }
            })
        })
    };
    let count = picked.len();
    let mut rows = div().flex().flex_col();
    for (i, task) in picked.iter().enumerate() {
        let kind = &tasks.types[task.kind];
        let type_picks = tasks
            .types
            .iter()
            .enumerate()
            .filter(|&(k, _)| tasks.can_pick(picked, k, Some(i)))
            .map(|(k, other)| {
                let edit = edit.clone();
                fields::Pick::new(other.label.clone(), k == task.kind, move |cx| {
                    edit(cx, &|tasks, picked| {
                        if tasks.can_pick(picked, k, Some(i))
                            && let Some(task) = picked.get_mut(i)
                            && task.kind != k
                        {
                            *task = tasks.fresh(k);
                        }
                    })
                })
            })
            .collect();
        let kind_select = fields::select(
            format!("form-task-type-{id}-{i}"),
            kind.label.clone(),
            type_picks,
            usable,
            None,
        );
        let settings = kind.fields.iter().fold(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .flex_wrap()
                .items_center()
                .gap_x(px(place.gaps.row))
                .gap_y(px(FIELD_GAP))
                .child(kind_select),
            |settings, field| {
                settings.children(
                    task_field(
                        id, i, task, &kind.id, field, usable, &change, place, window, cx,
                    )
                    .map(|setting| div().max_w_full().child(setting)),
                )
            },
        );
        let dragged = DraggedTask {
            field: id.to_owned(),
            row: i,
            label: format!("{}. {}", i + 1, kind.label),
        };
        let handle = div()
            .id(SharedString::from(format!("form-task-drag-{id}-{i}")))
            .flex_none()
            .flex()
            .items_center()
            .gap(theme::LINE_GAP)
            .child(
                div()
                    .font_family(theme::MONO)
                    .text_color(theme::COMMENT)
                    .child("≡"),
            )
            .child(text(&format!("{}.", i + 1), usable))
            .when(usable, |this| {
                this.cursor_grab()
                    .tooltip(widgets::tooltip("Drag to move"))
                    .on_drag(dragged, |dragged, offset, _, cx| {
                        let dragged = dragged.clone();
                        cx.new(|_| TaskGhost { dragged, offset })
                    })
            });
        let dropped = edit.clone();
        let field = id.to_owned();
        rows = rows.child(
            div()
                .flex()
                .items_center()
                .gap(theme::ITEM_GAP)
                .px(px(4.0))
                .py(px(4.0))
                .when(i % 2 == 1, |this| this.bg(theme::BG_FLOAT))
                .when(usable, |this| {
                    let over = field.clone();
                    this.drag_over::<DraggedTask>(move |style, dragged, _, _| {
                        if dragged.field == over {
                            style.bg(theme::SEL)
                        } else {
                            style
                        }
                    })
                    .on_drop(move |dragged: &DraggedTask, _, cx| {
                        if dragged.field != field {
                            return;
                        }
                        let from = dragged.row;
                        dropped(cx, &|_, picked| move_task(picked, from, i));
                    })
                })
                .child(handle)
                .child(settings)
                .child({
                    let edit = edit.clone();
                    widgets::button(
                        format!("form-task-remove-{id}-{i}"),
                        "Remove",
                        usable,
                        move |_, _, cx| {
                            edit(cx, &|_, picked| {
                                if i < picked.len() {
                                    picked.remove(i);
                                }
                            })
                        },
                    )
                }),
        );
    }
    if picked.is_empty() {
        rows = rows.child(widgets::weak("No tasks").px(px(4.0)).py(px(4.0)));
    }
    let add_picks: Vec<_> = tasks
        .types
        .iter()
        .enumerate()
        .filter(|&(k, _)| tasks.can_pick(picked, k, None))
        .map(|(k, kind)| {
            let edit = edit.clone();
            fields::Pick::new(kind.label.clone(), false, move |cx| {
                edit(cx, &|tasks, picked| {
                    if picked.len() < tasks.max && tasks.can_pick(picked, k, None) {
                        picked.push(tasks.fresh(k));
                    }
                })
            })
        })
        .collect();
    let can_add = !add_picks.is_empty();
    let reset = edit.clone();
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(theme::LINE_GAP)
        .when(!label.is_empty(), |this| this.child(text(label, usable)))
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .gap(px(6.0))
                .p(px(6.0))
                .border_1()
                .border_color(theme::BORDER)
                .rounded(px(2.0))
                .child(rows)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(fields::select(
                            format!("form-task-add-{id}"),
                            "Add task",
                            add_picks,
                            usable && can_add && count < tasks.max,
                            None,
                        ))
                        .child(
                            widgets::button(
                                format!("form-task-reset-{id}"),
                                "Reset",
                                usable,
                                move |_, _, cx| {
                                    reset(cx, &|tasks, picked| picked.clone_from(&tasks.defaults))
                                },
                            )
                            .tooltip(widgets::tooltip("Put the tasks back to the defaults")),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AnyWindowHandle, Bounds, Entity, InputEvent, ScrollDelta, ScrollEvent, TestAppContext,
        WindowBounds, WindowOptions, point, size,
    };

    use super::*;

    fn row(name: &str, qty: u64, wiki_value: u64) -> loot::Row {
        loot::Row {
            id: spec_form::loot_row_id(name),
            name: name.into(),
            noted: false,
            rarity: "1/128".into(),
            qty_low: qty,
            qty_high: qty,
            wiki_value,
            monsters: vec!["Monster A".into()],
        }
    }

    fn table(rows: Vec<loot::Row>) -> loot::Table {
        loot::Table {
            npcs: vec![101],
            fetched: "2026-12-05".into(),
            rows,
        }
    }

    fn loot_spec(field: Value) -> Value {
        let mut full = json!({
            "id": "loot", "kind": "loot_table",
            "columns": [{ "id": "take" }, { "id": "leave" }, { "id": "other" }],
            "default": { "worth": 100_000, "above": "take", "below": "leave" }
        });
        full.as_object_mut()
            .unwrap()
            .extend(field.as_object().unwrap().clone());
        json!({ "fields": [full] })
    }

    fn set(form: &mut Form, id: &str, value: FieldValue) {
        form.values.insert(id.to_owned(), value);
        form.follow_presets(id);
    }

    #[test]
    fn presets_set_their_fields_and_an_edit_picks_custom() {
        let spec = json!({ "fields": [
            { "id": "preset", "kind": "choice", "options": ["Low", "High", "Custom"],
              "default": "Low",
              "presets": { "Low": { "loot": true }, "High": { "loot": false } } },
            { "id": "loot", "kind": "check", "default": true },
        ] });
        let remembered = Map::from_iter([
            ("preset".to_owned(), json!("High")),
            ("loot".to_owned(), json!(true)),
        ]);
        let mut form = Form::new(spec, Some(&remembered));
        assert_eq!(form.remembered()["loot"], json!(false));
        set(&mut form, "preset", FieldValue::Text("Low".into()));
        assert_eq!(form.remembered()["loot"], json!(true));
        set(&mut form, "loot", FieldValue::Check(false));
        assert_eq!(form.remembered()["preset"], json!("Custom"));
        assert_eq!(form.remembered()["loot"], json!(false));
    }

    fn loot(form: &mut Form) -> &mut LootValue {
        match form.values.get_mut("loot") {
            Some(FieldValue::Loot(value)) => value,
            _ => unreachable!(),
        }
    }

    fn picks(form: &Form) -> Value {
        Value::Object(form.remembered())["loot"].clone()
    }

    #[test]
    fn a_custom_only_table_is_ready_without_the_wiki() {
        let mut form = Form::new(loot_spec(json!({ "items": ["Item A", "Item K"] })), None);
        let value = loot(&mut form);
        assert_eq!(value.fetching, Fetching::Done);
        assert!(!value.updatable() && value.table.is_none());
        assert_eq!(picks(&form), json!({ "item_a": "take", "item_k": "take" }));
    }

    #[test]
    fn a_loading_table_keeps_what_was_saved() {
        let mut form = Form::new(loot_spec(json!({ "npc": 101 })), None);
        assert_eq!(loot(&mut form).fetching, Fetching::Waiting);
        assert_eq!(picks(&form), json!({}));
        let saved = json!({ "loot": { "item_a": "leave" } });
        let form = Form::new(loot_spec(json!({ "npc": 101 })), saved.as_object());
        assert_eq!(picks(&form), json!({ "item_a": "leave" }));
    }

    #[test]
    fn saved_picks_hold_through_price_changes_and_updates() {
        let spec = loot_spec(json!({ "npc": 101, "items": ["item a", "Item S"] }));
        let mut form = Form::new(spec.clone(), None);
        let cheap = loot::Prices::of(&[("Item R", Some(100)), ("Item O", Some(100))]);
        loot(&mut form).arrived((
            Ok(table(vec![
                row("Item A", 500, 1),
                row("Item R", 50, 180),
                row("Item O", 1, 1),
            ])),
            Some(Arc::new(cheap)),
        ));
        assert_eq!(
            picks(&form),
            json!({ "item_a": "take", "item_r": "leave", "item_o": "leave", "item_s": "take" })
        );
        let grid = &loot(&mut form).grid.as_ref().unwrap().grid;
        assert_eq!(grid.items.iter().filter(|i| i.id == "item_a").count(), 1);
        assert_eq!(grid.items[0].label, "item a");

        let saved = form.remembered();
        let mut form = Form::new(spec, Some(&saved));
        let dear = loot::Prices::of(&[
            ("Item R", Some(3_000)),
            ("Item O", Some(100)),
            ("Item W", Some(10)),
        ]);
        loot(&mut form).arrived((
            Ok(table(vec![
                row("Item A", 500, 1),
                row("Item R", 50, 180),
                row("Item O", 1, 1),
            ])),
            Some(Arc::new(dear.clone())),
        ));
        assert_eq!(picks(&form)["item_r"], "leave");

        let value = loot(&mut form);
        let at = value
            .grid
            .as_ref()
            .unwrap()
            .grid
            .items
            .iter()
            .position(|i| i.id == "item_o")
            .unwrap();
        value.grid.as_mut().unwrap().picked[at] = 0;
        value.fetching = Fetching::Updating;
        value.arrived((
            Ok(table(vec![row("Item O", 1, 1), row("Item W", 50, 3_000)])),
            Some(Arc::new(dear)),
        ));
        assert_eq!(
            picks(&form),
            json!({ "item_o": "take", "item_w": "leave", "item_a": "take", "item_s": "take" })
        );
    }

    #[test]
    fn a_table_starts_in_the_columns_the_manifest_names() {
        let spec = loot_spec(json!({
            "npc": 101,
            "columns": [{ "id": "skip" }, { "id": "sell", "label": "Sell" }, { "id": "keep" }],
            "default": { "worth": 1_000, "above": "keep", "below": "skip" }
        }));
        let saved = json!({ "loot": { "item_c": "sell", "item_b": "gone" } });
        let mut form = Form::new(spec, saved.as_object());
        let value = loot(&mut form);
        value.arrived((
            Ok(table(vec![
                row("Item A", 1, 5_000),
                row("Item B", 1, 5),
                row("Item C", 1, 5),
            ])),
            None,
        ));
        let columns = &value.grid.as_ref().unwrap().grid.columns;
        assert_eq!(columns[1].label, "Sell");
        assert_eq!(
            picks(&form),
            json!({ "item_a": "keep", "item_b": "skip", "item_c": "sell" })
        );
    }

    struct Harness {
        form: Form,
        ui: FormUi,
        icons: Icons,
    }

    impl Render for Harness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let layouts = Layouts::default();
            let form = self
                .form
                .render(&mut self.ui, &layouts, &mut self.icons, window, cx);
            div()
                .id("page")
                .size_full()
                .overflow_y_scrollbar()
                .child(form)
        }
    }

    fn open(cx: &mut TestAppContext, form: Form) -> (AnyWindowHandle, Entity<Harness>) {
        cx.update(gpui_kit::init);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Default::default(),
                size: size(px(600.0), px(400.0)),
            })),
            ..Default::default()
        };
        crate::ui::open_test_window(cx, options, |_, cx| {
            cx.new(|cx: &mut Context<Harness>| {
                let harness = cx.weak_entity();
                Harness {
                    form,
                    ui: FormUi::new(move |cx, change| {
                        harness
                            .update(cx, |harness: &mut Harness, cx| {
                                change(&mut harness.form);
                                cx.notify();
                            })
                            .ok();
                    }),
                    icons: Icons::default(),
                }
            })
        })
    }

    #[gpui_kit::test]
    fn each_long_list_scrolls_by_itself_and_a_short_one_leaves_the_wheel_to_the_page(
        cx: &mut TestAppContext,
    ) {
        let list = |id: &str, count: usize| {
            let items: Vec<Value> = (0..count)
                .map(|i| json!({ "id": i.to_string(), "label": format!("Item {i}") }))
                .collect();
            json!({ "id": id, "kind": "list", "label": id, "items": items })
        };
        let fields = [list("short", 3), list("first", 18), list("second", 15)];
        let (window, _) = open(cx, Form::new(json!({ "fields": fields }), None));
        let first_row = |window: &mut Window, id: &str| {
            window
                .within(format!("form-list-row-{id}-0"))
                .find(("form-list", 0usize))
                .bounds()
        };
        let mut tops = |wheel: Option<(&str, f32)>| {
            if let Some((id, lines)) = wheel {
                cx.update_window(window, |_, window, cx| {
                    let event = ScrollEvent {
                        position: first_row(window, id).center(),
                        delta: ScrollDelta::Lines(point(0.0, lines)),
                        ..Default::default()
                    };
                    window.dispatch_event(event.to_platform_input(), cx);
                })
                .unwrap();
            }
            for _ in 0..3 {
                cx.run_until_parked();
                cx.update_window(window, |_, window, cx| window.render_frame(cx))
                    .unwrap();
            }
            cx.update_window(window, |_, window, _| {
                ["short", "first", "second"].map(|id| first_row(window, id).top())
            })
            .unwrap()
        };
        let start = tops(None);
        let scrolled = tops(Some(("first", -1.0)));
        assert!(scrolled[1] < start[1]);
        assert_eq!((scrolled[0], scrolled[2]), (start[0], start[2]));
        let page = tops(Some(("short", -1.0)));
        assert!(page[0] < scrolled[0]);
        assert_eq!(
            page.map(|top| top - page[0]),
            scrolled.map(|top| top - scrolled[0])
        );
    }

    #[gpui_kit::test]
    fn a_click_moves_a_drop_to_another_column(cx: &mut TestAppContext) {
        let mut form = Form::new(loot_spec(json!({ "npc": 101 })), None);
        loot(&mut form).arrived((Ok(table(vec![row("Item O", 1, 1)])), None));
        assert_eq!(picks(&form), json!({ "item_o": "leave" }));
        let (window, harness) = open(cx, form);
        let mut click = |id: &'static str| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click(id, cx);
            })
            .unwrap();
            harness.read_with(cx, |harness, _| picks(&harness.form))
        };
        assert_eq!(click("form-grid-loot-0-2"), json!({ "item_o": "other" }));
        assert_eq!(click("form-grid-all-loot-0"), json!({ "item_o": "take" }));
    }

    #[gpui_kit::test]
    fn a_tab_shows_its_own_fields_and_every_tab_is_submitted(cx: &mut TestAppContext) {
        let check = |id: &str, tab: Option<&str>| {
            let mut field = json!({ "id": id, "kind": "check", "label": id, "default": false });
            if let Some(tab) = tab {
                field["tab"] = json!(tab);
            }
            field
        };
        let fields = [
            check("general", None),
            check("first", Some("One")),
            check("second", Some("Two")),
        ];
        let (window, harness) = open(cx, Form::new(json!({ "fields": fields }), None));
        let mut click = |id: gpui_kit::ElementId| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click(id, cx);
            })
            .unwrap();
            cx.run_until_parked();
            harness.read_with(cx, |harness, _| Value::Object(harness.form.remembered()))
        };
        click("form-check-first".into());
        click(("form-tab", 1usize).into());
        assert_eq!(
            click("form-check-second".into()),
            json!({ "general": false, "first": true, "second": true })
        );
        click(("form-tab", 0usize).into());
        assert_eq!(
            click("form-check-first".into()),
            json!({ "general": false, "first": false, "second": true })
        );
    }

    #[test]
    fn fields_requiring_the_same_item_ask_for_it_once() {
        let bag =
            |id: &str| json!({ "id": id, "kind": "inventory", "required": [{ "ids": [28577] }] });
        let form = Form::new(json!({ "fields": [bag("first"), bag("second")] }), None);
        assert_eq!(form.rules(Kind::Inventory).required.len(), 1);
    }

    #[test]
    fn a_failed_update_keeps_the_table() {
        let mut form = Form::new(loot_spec(json!({ "npc": 101 })), None);
        let value = loot(&mut form);
        value.arrived((Ok(table(vec![row("Item O", 1, 1)])), None));
        value.arrived((Err("couldn't reach the wiki".into()), None));
        assert_eq!(value.error.as_deref(), Some("couldn't reach the wiki"));
        assert_eq!(value.table.as_ref().unwrap().rows.len(), 1);
        assert_eq!(picks(&form), json!({ "item_o": "leave" }));
    }

    #[test]
    fn remembered_tasks_are_submitted_in_order() {
        let spec = json!({ "fields": [{
            "id": "tasks",
            "kind": "tasks",
            "types": [
                { "id": "chop", "fields": [{ "id": "logs", "kind": "number", "default": 5, "min": 0, "max": 10, "integer": true }] },
                { "id": "bank" }
            ],
            "default": [{ "type": "chop" }]
        }] });
        let submit = |form: &Form| match form.submitted(&Layouts::default(), &Known::default()) {
            Outcome::Submitted(values) => values,
            Outcome::Cancelled => unreachable!(),
        };
        assert_eq!(
            submit(&Form::new(spec.clone(), None)),
            json!({ "tasks": [{ "type": "chop", "logs": 5 }] })
        );
        let remembered = json!({ "tasks": [{ "type": "bank" }, { "type": "chop", "logs": 11 }] });
        let form = Form::new(spec, remembered.as_object());
        assert_eq!(
            submit(&form),
            json!({ "tasks": [{ "type": "bank" }, { "type": "chop", "logs": 5 }] })
        );
        assert_eq!(Value::Object(form.remembered()), submit(&form));
    }
}
