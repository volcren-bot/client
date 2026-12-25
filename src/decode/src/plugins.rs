use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const ICON_SIZE: usize = 30;
const MAX_ITEMS: usize = 200;
const MAX_TEXT: usize = 200;
const MAX_EDIT: usize = 64;
const MAX_OPTIONS: usize = 24;
const MAX_GAP: i32 = 500;
const MAX_BOX: i32 = 2000;
const MAX_CELLS: usize = 400;
const MAX_TABS: usize = 4;
const MAX_COLUMNS: usize = 6;
const MAX_ROWS: usize = 600;
const MAX_PARTS: usize = 8;
const MAX_LINES: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub icon: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub generation: u32,
    pub reloads: u32,
    pub plugins: Vec<Entry>,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drawing {
    pub generation: u32,
    pub plugin: u32,
    pub number: u32,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Font {
    Small,
    #[default]
    Normal,
    Bold,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonStyle {
    #[default]
    Normal,
    Flat,
    Raised,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub id: i32,
    #[serde(default)]
    pub sprite: Option<i32>,
    pub count: i32,
    pub name: String,
    #[serde(default)]
    pub color: Option<i32>,
}

impl Cell {
    fn checked(self) -> Self {
        Self {
            id: self.id.max(0),
            sprite: self.sprite.map(|sprite| sprite.max(0)),
            count: self.count.max(0),
            name: clean(&self.name),
            color: self.color.map(|color| color & 0xff_ffff),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub width: i32,
    #[serde(default)]
    pub sorted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub text: String,
    #[serde(default)]
    pub color: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub cells: Vec<Vec<Part>>,
    #[serde(default)]
    pub selected: bool,
}

impl Row {
    fn checked(self, columns: usize) -> Result<Self, String> {
        if self.cells.len() != columns || self.cells.iter().any(|cell| cell.len() > MAX_PARTS) {
            return Err(format!(
                "a table's row needs {columns} cells of at most {MAX_PARTS} parts"
            ));
        }
        let part = |part: Part| Part {
            text: clean(&part.text),
            color: part.color.map(|color| color & 0xff_ffff),
        };
        let cells = self.cells.into_iter();
        Ok(Self {
            cells: cells
                .map(|cell| cell.into_iter().map(part).collect())
                .collect(),
            selected: self.selected,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    Label {
        text: String,
        #[serde(default)]
        color: Option<i32>,
        #[serde(default)]
        font: Font,
        #[serde(default)]
        centered: bool,
    },
    Header {
        text: String,
    },
    Value {
        label: String,
        value: String,
    },
    Gap {
        height: i32,
    },
    Checkbox {
        label: String,
        checked: bool,
    },
    Button {
        text: String,
        #[serde(default)]
        style: ButtonStyle,
    },
    Dropdown {
        name: String,
        options: Vec<String>,
        selected: u32,
    },
    Slider {
        name: String,
        min: i32,
        max: i32,
        value: i32,
    },
    Edit {
        name: String,
        text: String,
    },
    Number {
        name: String,
        min: i32,
        max: i32,
        value: i32,
        steps: bool,
    },
    Tabs {
        names: Vec<String>,
        selected: u32,
    },
    Item {
        item: Cell,
        text: String,
    },
    Grid {
        cells: Vec<Cell>,
    },
    Box {
        title: String,
        #[serde(default)]
        height: Option<i32>,
    },
    BoxEnd,
    Table {
        columns: Vec<Column>,
        rows: Vec<Row>,
    },
    Modal {
        title: String,
        lines: Vec<String>,
        no: String,
        yes: String,
    },
}

pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| match c {
            ' '..='~' => c,
            '\t' | '\n' | '\r' => ' ',
            _ => '?',
        })
        .collect()
}

impl Item {
    fn checked(self) -> Result<Self, String> {
        Ok(match self {
            Self::Label {
                text,
                color,
                font,
                centered,
            } => Self::Label {
                text: clean(&text),
                color: color.map(|color| color & 0xff_ffff),
                font,
                centered,
            },
            Self::Header { text } => Self::Header { text: clean(&text) },
            Self::Value { label, value } => Self::Value {
                label: clean(&label),
                value: clean(&value),
            },
            Self::Gap { height } => Self::Gap {
                height: height.clamp(0, MAX_GAP),
            },
            Self::Checkbox { label, checked } => Self::Checkbox {
                label: clean(&label),
                checked,
            },
            Self::Button { text, style } => Self::Button {
                text: clean(&text),
                style,
            },
            Self::Dropdown {
                name,
                options,
                selected,
            } => {
                if options.is_empty() || options.len() > MAX_OPTIONS {
                    return Err(format!(
                        "dropdown \"{name}\" needs 1 to {MAX_OPTIONS} options"
                    ));
                }
                Self::Dropdown {
                    name: clean(&name),
                    options: options.iter().map(|option| clean(option)).collect(),
                    selected,
                }
            }
            Self::Edit { name, text } => Self::Edit {
                name: clean(&name),
                text: clean(&text).chars().take(MAX_EDIT).collect(),
            },
            Self::Number {
                name,
                min,
                max,
                value,
                steps,
            } => {
                if min > max {
                    return Err(format!("number \"{name}\" can't go from {min} to {max}"));
                }
                Self::Number {
                    name: clean(&name),
                    min,
                    max,
                    value: value.clamp(min, max),
                    steps,
                }
            }
            Self::Slider {
                name,
                min,
                max,
                value,
            } => {
                if min >= max || max.checked_sub(min).is_none() {
                    return Err(format!("slider \"{name}\" can't go from {min} to {max}"));
                }
                Self::Slider {
                    name: clean(&name),
                    min,
                    max,
                    value: value.clamp(min, max),
                }
            }
            Self::Tabs { names, selected } => {
                if names.is_empty() || names.len() > MAX_TABS {
                    return Err(format!("tabs need 1 to {MAX_TABS} names"));
                }
                Self::Tabs {
                    names: names.iter().map(|name| clean(name)).collect(),
                    selected,
                }
            }
            Self::Box { title, height } => Self::Box {
                title: clean(&title),
                height: height.map(|height| height.clamp(0, MAX_BOX)),
            },
            Self::BoxEnd => Self::BoxEnd,
            Self::Modal {
                title,
                lines,
                no,
                yes,
            } => Self::Modal {
                title: clean(&title),
                lines: lines
                    .iter()
                    .take(MAX_LINES)
                    .map(|line| clean(line))
                    .collect(),
                no: clean(&no),
                yes: clean(&yes),
            },
            Self::Table { columns, rows } => {
                if columns.is_empty() || columns.len() > MAX_COLUMNS || rows.len() > MAX_ROWS {
                    return Err(format!(
                        "a table needs 1 to {MAX_COLUMNS} columns and at most {MAX_ROWS} rows"
                    ));
                }
                let count = columns.len();
                Self::Table {
                    columns: columns
                        .into_iter()
                        .map(|column| Column {
                            name: clean(&column.name),
                            width: column.width.clamp(1, 1000),
                            sorted: column.sorted,
                        })
                        .collect(),
                    rows: rows
                        .into_iter()
                        .map(|row| row.checked(count))
                        .collect::<Result<_, _>>()?,
                }
            }
            Self::Item { item, text } => Self::Item {
                item: item.checked(),
                text: clean(&text),
            },
            Self::Grid { cells } => {
                if cells.len() > MAX_CELLS {
                    return Err(format!(
                        "a grid of {} items; it holds {MAX_CELLS}",
                        cells.len()
                    ));
                }
                Self::Grid {
                    cells: cells.into_iter().map(Cell::checked).collect(),
                }
            }
        })
    }
}

pub fn checked(items: Vec<Item>) -> Result<Vec<Item>, String> {
    if items.len() > MAX_ITEMS {
        return Err(format!(
            "{} items were drawn; a panel holds {MAX_ITEMS}",
            items.len()
        ));
    }
    let mut open = false;
    for item in &items {
        match item {
            Item::Box { .. } | Item::Table { .. } | Item::Modal { .. } if open => {
                return Err("a box can't hold another box, a table or a modal".into());
            }
            Item::BoxEnd if !open => return Err("a box ends that never started".into()),
            Item::Box { .. } => open = true,
            Item::BoxEnd => open = false,
            _ => {}
        }
    }
    items.into_iter().map(Item::checked).collect()
}

pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    postcard::to_allocvec(value).unwrap_or_default()
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    postcard::from_bytes(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_survives_its_wire_form() {
        let drawing = Drawing {
            generation: 3,
            plugin: 1,
            number: 8,
            items: vec![
                Item::Label {
                    text: "Ready".into(),
                    color: Some(0x00_ff00),
                    font: Font::Bold,
                    centered: true,
                },
                Item::Dropdown {
                    name: "Skill".into(),
                    options: vec!["Prayer".into(), "Cooking".into()],
                    selected: 1,
                },
                Item::Slider {
                    name: "Level".into(),
                    min: -5,
                    max: 5,
                    value: 0,
                },
            ],
        };
        assert_eq!(decode(&encode(&drawing)), Some(drawing));
        assert_eq!(decode::<Drawing>(&[0xff; 3]), None);
    }

    #[test]
    fn text_the_game_cannot_draw_is_replaced() {
        assert_eq!(clean("a\nb\0c é"), "a b?c ?");
        assert_eq!(clean(&"x".repeat(500)).len(), MAX_TEXT);
    }

    #[test]
    fn controls_that_cannot_work_are_refused() {
        let slider = |min, max| Item::Slider {
            name: "s".into(),
            min,
            max,
            value: 99,
        };
        assert_eq!(
            checked(vec![slider(0, 9)]),
            Ok(vec![Item::Slider {
                name: "s".into(),
                min: 0,
                max: 9,
                value: 9
            }])
        );
        assert!(checked(vec![slider(3, 3)]).is_err());
        assert!(checked(vec![slider(i32::MIN, i32::MAX)]).is_err());
        let number = |min, max| Item::Number {
            name: "n".into(),
            min,
            max,
            value: 99,
            steps: true,
        };
        assert!(checked(vec![number(5, 4)]).is_err());
        let Ok([Item::Number { value: 9, .. }]) = checked(vec![number(1, 9)]).as_deref() else {
            panic!("a number stays in its range");
        };
        let start = || Item::Box {
            title: "b".into(),
            height: Some(-1),
        };
        assert!(checked(vec![start(), Item::BoxEnd, start(), Item::BoxEnd]).is_ok());
        assert!(checked(vec![start(), start()]).is_err());
        assert!(checked(vec![Item::BoxEnd]).is_err());
        let table = |cells: usize| Item::Table {
            columns: vec![Column {
                name: "World".into(),
                width: 1,
                sorted: true,
            }],
            rows: vec![Row {
                cells: vec![Vec::new(); cells],
                selected: false,
            }],
        };
        assert!(checked(vec![table(1)]).is_ok());
        assert!(checked(vec![table(2)]).is_err());
        assert!(checked(vec![start(), table(1), Item::BoxEnd]).is_err());
        let empty = Item::Dropdown {
            name: "d".into(),
            options: Vec::new(),
            selected: 0,
        };
        assert!(checked(vec![empty]).is_err());
        let cell = Cell {
            id: 995,
            sprite: Some(-1),
            count: -1,
            name: "Coins\u{e9}".into(),
            color: Some(-1),
        };
        let grid = |cells| vec![Item::Grid { cells }];
        assert_eq!(
            checked(grid(vec![cell.clone()])),
            Ok(grid(vec![Cell {
                id: 995,
                sprite: Some(0),
                count: 0,
                name: "Coins?".into(),
                color: Some(0xff_ffff),
            }]))
        );
        assert!(checked(grid(vec![cell; MAX_CELLS + 1])).is_err());
        assert!(checked(vec![Item::Gap { height: 1 }; MAX_ITEMS + 1]).is_err());
    }
}
