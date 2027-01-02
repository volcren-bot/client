use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::Sizable;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    App, AppContext, ClickEvent, Context, Div, ElementId, Hsla, ImageSource, InteractiveElement,
    IntoElement, ObjectFit, ParentElement, Point, Render, RenderImage, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::FluentBuilder, px,
    rgb, rgba,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use loader::backend::{self, Settings, Target};

use crate::icons::{Icons, Key, SLOT_CELL};
use crate::ui::fields::{self, NumberField, Pick, Range, TextField};
use crate::ui::{theme, widgets};

pub const EQUIPMENT_SLOTS: [(usize, &str); 12] = [
    (0, "Head"),
    (1, "Cape"),
    (2, "Amulet"),
    (3, "Weapon"),
    (4, "Body"),
    (5, "Shield"),
    (7, "Legs"),
    (9, "Hands"),
    (10, "Feet"),
    (12, "Ring"),
    (13, "Ammo"),
    (SECONDARY_AMMO_SLOT, "Secondary ammo"),
];
const EQUIPMENT_CELLS: [(usize, usize, usize); 12] = [
    (0, 1, 0),
    (SECONDARY_AMMO_SLOT, 2, 0),
    (1, 0, 1),
    (2, 1, 1),
    (13, 2, 1),
    (3, 0, 2),
    (4, 1, 2),
    (5, 2, 2),
    (7, 1, 3),
    (9, 0, 4),
    (10, 1, 4),
    (12, 2, 4),
];
pub const EQUIPMENT_SIZE: usize = 15;
pub const SECONDARY_AMMO_SLOT: usize = 14;
const SECONDARY_AMMO_HINT: &str =
    "Ignored unless the account has a bolt pouch in its inventory or Dizana's quiver.";
pub const INVENTORY_CONTAINER: i32 = 93;
pub const EQUIPMENT_CONTAINER: i32 = 94;
const CAPE_SLOT: i32 = 1;
const BOLT_POUCH: i32 = 9433;
const POUCH_EXTRA_BOLT_VARBIT: i32 = 2476;
const POUCH_EXTRA_AMOUNT_VARBIT: i32 = 2472;
const POUCH_BOLTS_ENUM: i32 = 336;
const QUIVER_PARAM: u32 = 1910;
const QUIVER_AMMO_VARP: usize = 4142;
const QUIVER_AMOUNT_VARP: usize = 4141;
pub const INVENTORY_SIZE: usize = 28;
pub const INVENTORY_COLUMNS: usize = 4;
pub const POUCH_SIZE: usize = 4;
pub const POUCH_MAX_AMOUNT: i32 = 16000;
pub const POUCH_RUNE_VARBITS: [i32; POUCH_SIZE] = [29, 1622, 1623, 14285];
pub const POUCH_AMOUNT_VARBITS: [i32; POUCH_SIZE] = [1624, 1625, 1626, 14286];
pub const POUCH_RUNES_ENUM: i32 = 982;

pub mod boost {
    pub const ATTACK: u8 = 1;
    pub const STRENGTH: u8 = 2;
    pub const DEFENCE: u8 = 4;
    pub const RANGED: u8 = 8;
    pub const MAGIC: u8 = 16;
    pub const OVERHEAD: u8 = 32;
    pub const ALL_STATS: u8 = ATTACK | STRENGTH | DEFENCE | RANGED | MAGIC;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrayerInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub level: u32,
    pub varbit: i32,
    pub quick_bit: u32,
    pub sprite: i32,
    pub boosts: u8,
    pub replaces: Option<&'static str>,
    pub unlock: Option<i32>,
}

const fn prayer(
    key: &'static str,
    name: &'static str,
    level: u32,
    varbit: i32,
    quick_bit: u32,
    sprite: i32,
    boosts: u8,
) -> PrayerInfo {
    PrayerInfo {
        key,
        name,
        level,
        varbit,
        quick_bit,
        sprite,
        boosts,
        replaces: None,
        unlock: None,
    }
}

const fn upgrade(
    base: PrayerInfo,
    key: &'static str,
    name: &'static str,
    level: u32,
    varbit: i32,
    unlock: i32,
    sprite: i32,
) -> PrayerInfo {
    PrayerInfo {
        key,
        name,
        level,
        varbit,
        quick_bit: base.quick_bit,
        sprite,
        boosts: base.boosts,
        replaces: Some(base.key),
        unlock: Some(unlock),
    }
}

const EAGLE_EYE: PrayerInfo = prayer("eagle_eye", "Eagle Eye", 44, 4126, 22, 504, boost::RANGED);
const MYSTIC_MIGHT: PrayerInfo = prayer(
    "mystic_might",
    "Mystic Might",
    45,
    4127,
    23,
    505,
    boost::MAGIC,
);
const PIETY: PrayerInfo = prayer("piety", "Piety", 70, 4129, 26, 946, boost::ALL_STATS);

pub const PRAYERS: [PrayerInfo; 32] = [
    prayer("thick_skin", "Thick Skin", 1, 4104, 0, 115, boost::DEFENCE),
    prayer(
        "burst_of_strength",
        "Burst of Strength",
        4,
        4105,
        1,
        116,
        boost::STRENGTH,
    ),
    prayer(
        "clarity_of_thought",
        "Clarity of Thought",
        7,
        4106,
        2,
        117,
        boost::ATTACK,
    ),
    prayer("sharp_eye", "Sharp Eye", 8, 4122, 18, 133, boost::RANGED),
    prayer("mystic_will", "Mystic Will", 9, 4123, 19, 134, boost::MAGIC),
    prayer("rock_skin", "Rock Skin", 10, 4107, 3, 118, boost::DEFENCE),
    prayer(
        "superhuman_strength",
        "Superhuman Strength",
        13,
        4108,
        4,
        119,
        boost::STRENGTH,
    ),
    prayer(
        "improved_reflexes",
        "Improved Reflexes",
        16,
        4109,
        5,
        120,
        boost::ATTACK,
    ),
    prayer("rapid_restore", "Rapid Restore", 19, 4110, 6, 121, 0),
    prayer("rapid_heal", "Rapid Heal", 22, 4111, 7, 122, 0),
    prayer("protect_item", "Protect Item", 25, 4112, 8, 123, 0),
    prayer("hawk_eye", "Hawk Eye", 26, 4124, 20, 502, boost::RANGED),
    prayer(
        "mystic_lore",
        "Mystic Lore",
        27,
        4125,
        21,
        503,
        boost::MAGIC,
    ),
    prayer("steel_skin", "Steel Skin", 28, 4113, 9, 124, boost::DEFENCE),
    prayer(
        "ultimate_strength",
        "Ultimate Strength",
        31,
        4114,
        10,
        125,
        boost::STRENGTH,
    ),
    prayer(
        "incredible_reflexes",
        "Incredible Reflexes",
        34,
        4115,
        11,
        126,
        boost::ATTACK,
    ),
    prayer(
        "protect_from_magic",
        "Protect from Magic",
        37,
        4116,
        12,
        127,
        boost::OVERHEAD,
    ),
    prayer(
        "protect_from_missiles",
        "Protect from Missiles",
        40,
        4117,
        13,
        128,
        boost::OVERHEAD,
    ),
    prayer(
        "protect_from_melee",
        "Protect from Melee",
        43,
        4118,
        14,
        129,
        boost::OVERHEAD,
    ),
    EAGLE_EYE,
    MYSTIC_MIGHT,
    prayer(
        "retribution",
        "Retribution",
        46,
        4119,
        15,
        131,
        boost::OVERHEAD,
    ),
    prayer(
        "redemption",
        "Redemption",
        49,
        4120,
        16,
        130,
        boost::OVERHEAD,
    ),
    prayer("smite", "Smite", 52, 4121, 17, 132, boost::OVERHEAD),
    prayer("preserve", "Preserve", 55, 5466, 28, 947, 0),
    prayer("chivalry", "Chivalry", 60, 4128, 25, 945, boost::ALL_STATS),
    upgrade(EAGLE_EYE, "deadeye", "Deadeye", 62, 16090, 16097, 1422),
    upgrade(
        MYSTIC_MIGHT,
        "mystic_vigour",
        "Mystic Vigour",
        63,
        16091,
        16098,
        1423,
    ),
    PIETY,
    prayer("rigour", "Rigour", 74, 5464, 24, 1420, boost::ALL_STATS),
    prayer("augury", "Augury", 77, 5465, 27, 1421, boost::ALL_STATS),
    upgrade(PIETY, "zeal", "Zeal", 84, 16577, 16578, 8595),
];
pub const PRAYER_COLUMNS: usize = 5;
pub const QUICK_SELECTED_VARBIT: i32 = 4102;

pub fn prayer_info(key: &str) -> Option<&'static PrayerInfo> {
    PRAYERS.iter().find(|p| p.key == key)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Book {
    Standard,
    Ancient,
    Arceuus,
}

impl Book {
    pub fn label(self) -> &'static str {
        match self {
            Book::Standard => "Standard",
            Book::Ancient => "Ancient",
            Book::Arceuus => "Arceuus",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Book::Standard => "standard",
            Book::Ancient => "ancient",
            Book::Arceuus => "arceuus",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub level: u32,
    pub sprite: i32,
    pub book: Book,
}

const fn spell(
    key: &'static str,
    name: &'static str,
    level: u32,
    sprite: i32,
    book: Book,
) -> SpellInfo {
    SpellInfo {
        key,
        name,
        level,
        sprite,
        book,
    }
}

pub const AUTOCAST_SPELLS: [SpellInfo; 48] = [
    spell("wind_strike", "Wind Strike", 1, 15, Book::Standard),
    spell("water_strike", "Water Strike", 5, 17, Book::Standard),
    spell("earth_strike", "Earth Strike", 9, 19, Book::Standard),
    spell("fire_strike", "Fire Strike", 13, 21, Book::Standard),
    spell("wind_bolt", "Wind Bolt", 17, 23, Book::Standard),
    spell("water_bolt", "Water Bolt", 23, 26, Book::Standard),
    spell("earth_bolt", "Earth Bolt", 29, 29, Book::Standard),
    spell("fire_bolt", "Fire Bolt", 35, 32, Book::Standard),
    spell("wind_blast", "Wind Blast", 41, 35, Book::Standard),
    spell("water_blast", "Water Blast", 47, 38, Book::Standard),
    spell("earth_blast", "Earth Blast", 53, 40, Book::Standard),
    spell("fire_blast", "Fire Blast", 59, 44, Book::Standard),
    spell("wind_wave", "Wind Wave", 62, 46, Book::Standard),
    spell("water_wave", "Water Wave", 65, 48, Book::Standard),
    spell("earth_wave", "Earth Wave", 70, 51, Book::Standard),
    spell("fire_wave", "Fire Wave", 75, 52, Book::Standard),
    spell("crumble_undead", "Crumble Undead", 39, 34, Book::Standard),
    spell("magic_dart", "Magic Dart", 50, 324, Book::Standard),
    spell("claws_of_guthix", "Claws of Guthix", 60, 60, Book::Standard),
    spell(
        "flames_of_zamorak",
        "Flames of Zamorak",
        60,
        59,
        Book::Standard,
    ),
    spell("smoke_rush", "Smoke Rush", 50, 329, Book::Ancient),
    spell("shadow_rush", "Shadow Rush", 52, 337, Book::Ancient),
    spell("blood_rush", "Blood Rush", 56, 333, Book::Ancient),
    spell("ice_rush", "Ice Rush", 58, 325, Book::Ancient),
    spell("smoke_burst", "Smoke Burst", 62, 330, Book::Ancient),
    spell("shadow_burst", "Shadow Burst", 64, 338, Book::Ancient),
    spell("blood_burst", "Blood Burst", 68, 334, Book::Ancient),
    spell("ice_burst", "Ice Burst", 70, 326, Book::Ancient),
    spell("smoke_blitz", "Smoke Blitz", 74, 331, Book::Ancient),
    spell("shadow_blitz", "Shadow Blitz", 76, 339, Book::Ancient),
    spell("blood_blitz", "Blood Blitz", 80, 335, Book::Ancient),
    spell("ice_blitz", "Ice Blitz", 82, 327, Book::Ancient),
    spell("smoke_barrage", "Smoke Barrage", 86, 332, Book::Ancient),
    spell("shadow_barrage", "Shadow Barrage", 88, 340, Book::Ancient),
    spell("blood_barrage", "Blood Barrage", 92, 336, Book::Ancient),
    spell("ice_barrage", "Ice Barrage", 94, 328, Book::Ancient),
    spell("iban_blast", "Iban Blast", 50, 53, Book::Standard),
    spell("wind_surge", "Wind Surge", 81, 362, Book::Standard),
    spell("water_surge", "Water Surge", 85, 363, Book::Standard),
    spell("earth_surge", "Earth Surge", 90, 364, Book::Standard),
    spell("fire_surge", "Fire Surge", 95, 365, Book::Standard),
    spell(
        "saradomin_strike",
        "Saradomin Strike",
        60,
        61,
        Book::Standard,
    ),
    spell(
        "inferior_demonbane",
        "Inferior Demonbane",
        44,
        1302,
        Book::Arceuus,
    ),
    spell(
        "superior_demonbane",
        "Superior Demonbane",
        62,
        1303,
        Book::Arceuus,
    ),
    spell("dark_demonbane", "Dark Demonbane", 82, 1304, Book::Arceuus),
    spell("ghostly_grasp", "Ghostly Grasp", 35, 1267, Book::Arceuus),
    spell("skeletal_grasp", "Skeletal Grasp", 56, 1268, Book::Arceuus),
    spell("undead_grasp", "Undead Grasp", 79, 1269, Book::Arceuus),
];
pub const AUTOCAST_WEAPON_CATEGORIES: [i32; 3] = [18, 21, 22];
pub const WEAPON_CATEGORY_VARBIT: i32 = 357;

fn spell_column(info: &SpellInfo) -> &'static str {
    let first = info.name.split(' ').next().unwrap_or(info.name);
    match info.book {
        Book::Arceuus => info.name.rsplit(' ').next().unwrap_or(info.name),
        Book::Standard if !["Wind", "Water", "Earth", "Fire"].contains(&first) => "Other",
        _ => first,
    }
}

pub fn spell_info(key: &str) -> Option<&'static SpellInfo> {
    AUTOCAST_SPELLS.iter().find(|s| s.key == key)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doses {
    pub all: Vec<u32>,
    pub accepted: Vec<u32>,
    pub highest_first: bool,
}

impl Doses {
    fn sort(&mut self) {
        self.accepted.sort_unstable();
        if self.highest_first {
            self.accepted.reverse();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: i32,
    pub name: String,
    pub stackable: bool,
    pub min: i32,
    pub max: i32,
    pub doses: Option<Doses>,
    pub locked: bool,
    pub ids: Vec<i32>,
    #[serde(default)]
    pub variants: Vec<i32>,
}

const STACK_MAX: i32 = 200;
const STACK_MIN: i32 = 10;

fn stack_range(quantity: i32) -> (i32, i32) {
    let max = ((quantity + 99) / 100 * 100).max(STACK_MAX);
    let tenth = quantity / 10;
    let min = if tenth >= 100 {
        tenth / 100 * 100
    } else {
        (tenth / 10 * 10).max(STACK_MIN)
    };
    (min, max)
}

impl Item {
    pub fn read(id: i32, quantity: i32, name: String, stackable: bool) -> Self {
        let (min, max) = if stackable {
            stack_range(quantity)
        } else {
            (1, 1)
        };
        Item {
            id,
            name,
            stackable,
            min,
            max,
            doses: None,
            locked: false,
            ids: Vec::new(),
            variants: Vec::new(),
        }
    }

    fn icon_key(&self) -> Key {
        Key::item(self.id, self.max.max(1), self.stackable && self.max > 0)
    }

    fn to_value(&self) -> Value {
        let mut ids = vec![self.id];
        ids.extend(self.ids.iter().copied().filter(|&id| id != self.id));
        json!({
            "id": self.id,
            "ids": ids,
            "name": self.name,
            "stackable": self.stackable,
            "min": self.min,
            "max": self.max,
            "doses": self.doses.as_ref().map(|d| &d.accepted),
            "locked": self.locked,
        })
    }

    pub fn is_rune_pouch(&self) -> bool {
        self.name.to_ascii_lowercase().contains("rune pouch")
    }

    fn dose_base(&self) -> Option<&str> {
        self.doses.as_ref()?;
        injector::config::dose_of(&self.name).map(|(base, _)| base)
    }

    fn counts_as(&self, id: i32) -> bool {
        self.id == id || self.ids.contains(&id)
    }
}

pub fn add_families<'a>(
    items: impl IntoIterator<Item = &'a mut Item>,
    families: &HashMap<i32, injector::config::ItemFamily>,
) {
    for item in items {
        let Some(family) = families.get(&item.id).filter(|_| !item.stackable) else {
            continue;
        };
        if let Some(all) = family.doses.as_ref().filter(|all| all.len() > 1)
            && let Some((_, dose)) = injector::config::dose_of(&item.name)
        {
            item.doses = Some(Doses {
                all: all.iter().map(|&(dose, _)| dose).collect(),
                accepted: vec![dose],
                highest_first: true,
            });
        } else {
            item.variants.clone_from(&family.variants);
            item.ids.clone_from(&family.variants);
        }
    }
}

pub type Known = HashMap<i32, (String, bool)>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    pub required: Vec<injector::form::Required>,
    pub locked: Vec<String>,
}

fn required_item(rule: &injector::form::Required, known: &Known) -> Item {
    let id = rule.ids[0];
    let (name, stackable) = known
        .get(&id)
        .cloned()
        .unwrap_or_else(|| (String::new(), rule.max > 0));
    let (min, max) = if stackable {
        (rule.min, rule.max)
    } else {
        (1, 1)
    };
    let doses = (!rule.doses.is_empty()).then(|| {
        let mut all = rule.doses.clone();
        all.sort_unstable();
        Doses {
            highest_first: rule.doses.first() >= rule.doses.last(),
            all,
            accepted: rule.doses.clone(),
        }
    });
    Item {
        id,
        name,
        stackable,
        min,
        max,
        doses,
        locked: true,
        ids: rule.ids[1..].to_vec(),
        variants: Vec::new(),
    }
}

impl Rules {
    pub fn unknown(&self, known: &Known) -> Vec<i32> {
        self.required
            .iter()
            .map(|r| r.ids[0])
            .filter(|id| !known.contains_key(id))
            .collect()
    }

    pub fn fit_inventory(&self, layout: &mut Inventory, known: &Known) -> usize {
        layout
            .slots
            .resize(INVENTORY_SIZE.max(layout.slots.len()), None);
        for item in layout.slots.iter_mut().flatten() {
            if item.locked && !self.required.iter().any(|r| r.ids.contains(&item.id)) {
                item.locked = false;
                item.ids.clear();
            }
        }
        let mut placed: Vec<usize> = Vec::new();
        let mut homeless = Vec::new();
        for rule in &self.required {
            let at = |locked: bool| {
                layout.slots.iter().enumerate().position(|(i, slot)| {
                    !placed.contains(&i)
                        && slot.as_ref().is_some_and(|item| {
                            item.locked == locked && rule.ids.contains(&item.id)
                        })
                })
            };
            match at(true).or_else(|| at(false)) {
                Some(i) => {
                    layout.slots[i] = Some(required_item(rule, known));
                    placed.push(i);
                }
                None => homeless.push(rule),
            }
        }
        let mut missing = 0;
        for rule in homeless {
            let free = rule
                .slot
                .filter(|&s| layout.slots.get(s).is_some_and(Option::is_none))
                .or_else(|| layout.slots.iter().position(Option::is_none));
            match free {
                Some(i) => layout.slots[i] = Some(required_item(rule, known)),
                None => missing += 1,
            }
        }
        for i in 0..layout.slots.len() {
            let Some(item) = layout.slots[i].as_ref().filter(|item| !item.locked) else {
                continue;
            };
            if let Some(doses) = layout.script_doses(item)
                && let Some(item) = layout.slots[i].as_mut()
            {
                item.doses = Some(doses);
            }
        }
        missing
    }

    pub fn fit_equipment(&self, layout: &mut Equipment, known: &Known) {
        for &(slot, _) in &EQUIPMENT_SLOTS {
            if let EquipmentSlot::Item(item) = layout.slot_mut(slot)
                && item.locked
                && !self
                    .required
                    .iter()
                    .any(|r| r.slot == Some(slot) && r.ids.contains(&item.id))
            {
                item.locked = false;
                item.ids.clear();
            }
        }
        for rule in &self.required {
            if let Some(slot) = rule.slot.filter(|&s| s < EQUIPMENT_SIZE) {
                *layout.slot_mut(slot) = EquipmentSlot::Item(required_item(rule, known));
            }
        }
    }

    pub fn blocks(&self, key: &str) -> bool {
        let Some(info) = prayer_info(key) else {
            return false;
        };
        self.locked.iter().any(|locked| {
            locked == key || prayer_info(locked).is_some_and(|l| l.boosts & info.boosts != 0)
        })
    }

    pub fn fit_prayer(&self, layout: &mut Prayer) {
        layout.prayers.retain(|key| !self.blocks(key));
    }

    fn blocked_prayers(&self) -> Vec<&'static str> {
        PRAYERS
            .iter()
            .filter(|p| self.blocks(p.key))
            .map(|p| p.key)
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EquipmentSlot {
    #[default]
    Empty,
    Any,
    Item(Item),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Equipment {
    pub name: String,
    pub slots: Vec<EquipmentSlot>,
    #[serde(default)]
    pub spell: Option<String>,
    #[serde(default)]
    pub autocast: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub name: String,
    pub slots: Vec<Option<Item>>,
    pub pouch: Option<Vec<Item>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prayer {
    pub name: String,
    pub prayers: Vec<String>,
}

impl Prayer {
    fn has(&self, key: &str) -> bool {
        self.prayers.iter().any(|k| k == key)
    }

    pub fn toggle(&mut self, key: &str) {
        if self.has(key) {
            self.prayers.retain(|k| k != key);
            return;
        }
        let Some(info) = prayer_info(key) else {
            return;
        };
        self.prayers
            .retain(|k| prayer_info(k).is_none_or(|other| other.boosts & info.boosts == 0));
        self.prayers.push(key.to_owned());
        self.sort();
    }

    fn sort(&mut self) {
        self.prayers.sort_by_key(|k| {
            PRAYERS
                .iter()
                .position(|p| p.key == k)
                .unwrap_or(usize::MAX)
        });
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layouts {
    pub equipment: Vec<Equipment>,
    pub inventory: Vec<Inventory>,
    #[serde(default)]
    pub prayer: Vec<Prayer>,
}

pub const STORAGE_KEY: &str = "global_layouts";
const PER_SCRIPT_KEY: &str = "layouts";

type ByScript = HashMap<String, Layouts>;

pub type Renamed = HashMap<String, HashMap<String, String>>;

pub fn load_saved(
    storage: &crate::storage::Storage,
    backup_dir: Option<&std::path::Path>,
) -> (Layouts, Renamed, Option<String>) {
    if storage.get_string(STORAGE_KEY).is_some() {
        let (layouts, unreadable) = load(storage, STORAGE_KEY, backup_dir);
        return (layouts, Renamed::new(), unreadable);
    }
    let (by_script, unreadable) = load::<ByScript>(storage, PER_SCRIPT_KEY, backup_dir);
    let (layouts, renamed) = merge(&by_script);
    (layouts, renamed, unreadable)
}

fn merge(by_script: &ByScript) -> (Layouts, Renamed) {
    let mut scripts: Vec<(&str, &Layouts)> = by_script
        .iter()
        .map(|(title, layouts)| (title.as_str(), layouts))
        .collect();
    scripts.sort_by_key(|(title, _)| *title);
    let mut collided = std::collections::BTreeSet::new();
    collisions(&scripts, |l| &l.equipment, &mut collided);
    collisions(&scripts, |l| &l.inventory, &mut collided);
    collisions(&scripts, |l| &l.prayer, &mut collided);
    let mut taken: std::collections::HashSet<String> = scripts
        .iter()
        .flat_map(|(_, layouts)| all_names(layouts))
        .map(str::to_owned)
        .collect();
    let mut renamed = Renamed::new();
    for (title, name) in collided {
        let fresh = fresh_name(&format!("{name} ({title})"), &mut taken);
        renamed
            .entry(title.to_owned())
            .or_default()
            .insert(name.to_owned(), fresh);
    }
    let mut merged = Layouts::default();
    for (title, layouts) in &scripts {
        let names = renamed.get(*title);
        gather(&mut merged.equipment, &layouts.equipment, names);
        gather(&mut merged.inventory, &layouts.inventory, names);
        gather(&mut merged.prayer, &layouts.prayer, names);
    }
    (merged, renamed)
}

fn fresh_name(base: &str, taken: &mut std::collections::HashSet<String>) -> String {
    let fresh = (1..)
        .map(|n| {
            if n == 1 {
                base.to_owned()
            } else {
                format!("{base} {n}")
            }
        })
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| base.to_owned());
    taken.insert(fresh.clone());
    fresh
}

fn all_names(layouts: &Layouts) -> impl Iterator<Item = &str> {
    let names = layouts.equipment.iter().map(|l| l.name());
    let names = names.chain(layouts.inventory.iter().map(|l| l.name()));
    names.chain(layouts.prayer.iter().map(|l| l.name()))
}

pub fn import(saved: &mut Layouts, incoming: &Layouts) -> HashMap<String, String> {
    fn differs<L: Layout>(saved: &[L], incoming: &[L]) -> Vec<String> {
        incoming
            .iter()
            .filter(|l| saved.iter().any(|s| s.name() == l.name() && s != *l))
            .map(|l| l.name().to_owned())
            .collect()
    }
    let mut clashing = differs(&saved.equipment, &incoming.equipment);
    clashing.extend(differs(&saved.inventory, &incoming.inventory));
    clashing.extend(differs(&saved.prayer, &incoming.prayer));
    clashing.sort();
    clashing.dedup();
    let mut taken: std::collections::HashSet<String> = all_names(saved)
        .chain(all_names(incoming))
        .map(str::to_owned)
        .collect();
    let renamed: HashMap<String, String> = clashing
        .into_iter()
        .map(|name| {
            let fresh = fresh_name(&format!("{name} (shared)"), &mut taken);
            (name, fresh)
        })
        .collect();
    gather(&mut saved.equipment, &incoming.equipment, Some(&renamed));
    gather(&mut saved.inventory, &incoming.inventory, Some(&renamed));
    gather(&mut saved.prayer, &incoming.prayer, Some(&renamed));
    renamed
}

fn collisions<'a, L: Layout>(
    scripts: &[(&'a str, &'a Layouts)],
    saved: impl Fn(&'a Layouts) -> &'a Vec<L>,
    collided: &mut std::collections::BTreeSet<(&'a str, &'a str)>,
) {
    let mut by_name: HashMap<&str, Vec<(&str, &L)>> = HashMap::new();
    for (title, layouts) in scripts {
        for layout in saved(layouts) {
            by_name
                .entry(layout.name())
                .or_default()
                .push((title, layout));
        }
    }
    for (name, versions) in by_name {
        if versions.iter().any(|(_, layout)| *layout != versions[0].1) {
            collided.extend(versions.iter().map(|(title, _)| (*title, name)));
        }
    }
}

fn gather<L: Layout>(
    merged: &mut Vec<L>,
    layouts: &[L],
    renamed: Option<&HashMap<String, String>>,
) {
    for layout in layouts {
        let mut layout = layout.clone();
        if let Some(name) = renamed.and_then(|names| names.get(layout.name())) {
            layout.set_name(name.clone());
        }
        if merged.iter().all(|l| l.name() != layout.name()) {
            merged.push(layout);
        }
    }
}

pub fn follow_renames(
    values: &mut serde_json::Map<String, Value>,
    renamed: &HashMap<String, String>,
) {
    for value in values.values_mut() {
        if let Value::String(name) = value
            && let Some(new) = renamed.get(name.as_str())
        {
            name.clone_from(new);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "layout", rename_all = "snake_case")]
pub enum Sent {
    Equipment(Equipment),
    Inventory(Inventory),
    Prayer(Prayer),
}

impl Sent {
    pub fn from_read(kind: Kind, name: String, read: Read) -> Self {
        match kind {
            Kind::Equipment => {
                let mut layout = Equipment {
                    name,
                    ..Default::default()
                };
                apply_equipment(&mut layout, read);
                Sent::Equipment(layout)
            }
            Kind::Inventory => {
                let mut layout = Inventory {
                    name,
                    ..Default::default()
                };
                apply_inventory(&mut layout, read);
                Sent::Inventory(layout)
            }
            Kind::Prayer => {
                let mut layout = Prayer {
                    name,
                    ..Default::default()
                };
                apply_prayers(&mut layout, read);
                Sent::Prayer(layout)
            }
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Sent::Equipment(_) => Kind::Equipment,
            Sent::Inventory(_) => Kind::Inventory,
            Sent::Prayer(_) => Kind::Prayer,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Sent::Equipment(l) => &l.name,
            Sent::Inventory(l) => &l.name,
            Sent::Prayer(l) => &l.name,
        }
    }

    pub fn contents(&self) -> Vec<String> {
        match self {
            Sent::Equipment(l) => l
                .slots
                .iter()
                .filter_map(|slot| match slot {
                    EquipmentSlot::Item(item) => Some(item.name.clone()),
                    EquipmentSlot::Empty | EquipmentSlot::Any => None,
                })
                .collect(),
            Sent::Inventory(l) => l
                .slots
                .iter()
                .flatten()
                .chain(l.pouch.iter().flatten())
                .map(|item| item.name.clone())
                .collect(),
            Sent::Prayer(l) => l.prayers.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    pub layout: Sent,
}

fn sent_dir() -> Result<std::path::PathBuf, String> {
    crate::paths::project_dirs()
        .map(|dirs| dirs.data_dir().join("layout-saves"))
        .ok_or_else(|| "no data folder".to_owned())
}

pub fn send(delivery: &Delivery) -> Result<(), String> {
    let dir = sent_dir()?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |at| at.as_nanos());
    let path = dir.join(format!("{nanos}-{}.json", std::process::id()));
    let text = serde_json::to_string(delivery).map_err(|e| e.to_string())?;
    injector::files::write_atomic(&path, text.as_bytes())
}

pub fn receive() -> Vec<Result<Delivery, String>> {
    let Ok(dir) = sent_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut paths: Vec<std::path::PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let read = std::fs::read_to_string(&path).map_err(|e| e.to_string());
            std::fs::remove_file(&path).ok();
            read.and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
                .map_err(|e| {
                    format!(
                        "an agent's layout in {} couldn't be read: {e}",
                        path.display()
                    )
                })
        })
        .collect()
}

fn put<L: Layout>(layouts: &mut Layouts, layout: L) -> bool {
    let saved = L::saved_in(layouts);
    match saved.iter_mut().find(|l| l.name() == layout.name()) {
        Some(existing) => {
            *existing = layout;
            true
        }
        None => {
            saved.push(layout);
            false
        }
    }
}

pub fn store(layouts: &mut Layouts, delivery: Delivery) -> bool {
    match delivery.layout {
        Sent::Equipment(layout) => put(layouts, layout),
        Sent::Inventory(layout) => put(layouts, layout),
        Sent::Prayer(layout) => put(layouts, layout),
    }
}

fn load<T: serde::de::DeserializeOwned + Default>(
    storage: &crate::storage::Storage,
    key: &str,
    backup_dir: Option<&std::path::Path>,
) -> (T, Option<String>) {
    let Some(text) = storage.get_string(key) else {
        return (T::default(), None);
    };
    if let Some(layouts) = storage.get(key) {
        return (layouts, None);
    }
    let kept = backup_dir
        .map(|dir| {
            let secs = injector::files::unix_secs();
            dir.join(format!("layouts-unreadable-{secs}.ron"))
        })
        .ok_or_else(|| "no data folder".to_owned())
        .and_then(|path| {
            std::fs::create_dir_all(path.parent().unwrap_or(&path))
                .and_then(|()| std::fs::write(&path, text))
                .map(|()| path)
                .map_err(|e| e.to_string())
        });
    let copy = match kept {
        Ok(path) => format!("a copy is in {}", path.display()),
        Err(e) => format!("they couldn't be copied: {e}"),
    };
    (
        T::default(),
        Some(format!(
            "The saved layouts can't be read by this loader (saved by a newer one?), so they are left as they were and layout \
             changes won't be saved until it is updated; {copy}"
        )),
    )
}

pub trait Layout: Clone + Default + PartialEq + 'static {
    const KIND: Kind;
    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
    fn to_value(&self) -> Value;
    fn fit(&mut self, rules: &Rules, known: &Known) -> Option<String>;
    fn editor_in(editors: &mut Editors) -> &mut Editor<Self>;
    fn saved_in(layouts: &mut Layouts) -> &mut Vec<Self>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Equipment,
    Inventory,
    Prayer,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Equipment => "Equipment",
            Kind::Inventory => "Inventory",
            Kind::Prayer => "Prayer",
        }
    }

    pub fn names(self, layouts: &Layouts) -> Vec<&str> {
        match self {
            Kind::Equipment => layouts.equipment.iter().map(|l| l.name.as_str()).collect(),
            Kind::Inventory => layouts.inventory.iter().map(|l| l.name.as_str()).collect(),
            Kind::Prayer => layouts.prayer.iter().map(|l| l.name.as_str()).collect(),
        }
    }

    pub fn value_of(self, layouts: &Layouts, name: &str, rules: &Rules, known: &Known) -> Value {
        match self {
            Kind::Equipment => fitted_value(&layouts.equipment, name, rules, known),
            Kind::Inventory => fitted_value(&layouts.inventory, name, rules, known),
            Kind::Prayer => fitted_value(&layouts.prayer, name, rules, known).map(|mut value| {
                value["locked"] = json!(rules.blocked_prayers());
                value
            }),
        }
        .unwrap_or(Value::Null)
    }

    pub fn unusable(self, layouts: &Layouts, name: &str, rules: &Rules) -> Option<String> {
        if self != Kind::Inventory || rules.required.is_empty() {
            return None;
        }
        let mut layout = layouts.inventory.iter().find(|l| l.name == name)?.clone();
        layout.fit(rules, &Known::new())
    }
}

fn fitted_value<L: Layout>(saved: &[L], name: &str, rules: &Rules, known: &Known) -> Option<Value> {
    let mut layout = saved.iter().find(|l| l.name() == name)?.clone();
    layout
        .fit(rules, known)
        .is_none()
        .then(|| layout.to_value())
}

impl Layout for Equipment {
    const KIND: Kind = Kind::Equipment;
    fn fit(&mut self, rules: &Rules, known: &Known) -> Option<String> {
        rules.fit_equipment(self, known);
        None
    }
    fn editor_in(editors: &mut Editors) -> &mut Editor<Self> {
        &mut editors.equipment
    }
    fn saved_in(layouts: &mut Layouts) -> &mut Vec<Self> {
        &mut layouts.equipment
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
    fn to_value(&self) -> Value {
        let slots: Vec<Value> = EQUIPMENT_SLOTS
            .iter()
            .map(|&(slot, _)| match self.slot(slot) {
                EquipmentSlot::Item(item) => {
                    let mut value = item.to_value();
                    value["slot"] = json!(slot);
                    value["mode"] = json!("item");
                    value
                }
                EquipmentSlot::Any => json!({ "slot": slot, "mode": "any" }),
                EquipmentSlot::Empty => json!({ "slot": slot, "mode": "empty" }),
            })
            .collect();
        let spell = self.spell.as_deref().and_then(spell_info).map(|s| {
            json!({ "key": s.key, "name": s.name, "book": s.book.key(), "level": s.level, "autocast": self.autocast })
        });
        json!({ "name": self.name, "slots": slots, "spell": spell })
    }
}

impl Layout for Inventory {
    const KIND: Kind = Kind::Inventory;
    fn fit(&mut self, rules: &Rules, known: &Known) -> Option<String> {
        let missing = rules.fit_inventory(self, known);
        (missing > 0).then(|| no_room(missing))
    }
    fn editor_in(editors: &mut Editors) -> &mut Editor<Self> {
        &mut editors.inventory
    }
    fn saved_in(layouts: &mut Layouts) -> &mut Vec<Self> {
        &mut layouts.inventory
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
    fn to_value(&self) -> Value {
        let slots: Vec<Value> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, item)| {
                let mut value = item.as_ref()?.to_value();
                value["slot"] = json!(slot);
                Some(value)
            })
            .collect();
        let pouch = self
            .pouch
            .as_ref()
            .map(|runes| Value::Array(runes.iter().map(Item::to_value).collect()));
        json!({ "name": self.name, "slots": slots, "pouch": pouch })
    }
}

impl Layout for Prayer {
    const KIND: Kind = Kind::Prayer;
    fn fit(&mut self, rules: &Rules, _: &Known) -> Option<String> {
        rules.fit_prayer(self);
        None
    }
    fn editor_in(editors: &mut Editors) -> &mut Editor<Self> {
        &mut editors.prayer
    }
    fn saved_in(layouts: &mut Layouts) -> &mut Vec<Self> {
        &mut layouts.prayer
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
    fn to_value(&self) -> Value {
        json!({ "name": self.name, "prayers": self.prayers })
    }
}

impl Equipment {
    fn slot(&self, slot: usize) -> &EquipmentSlot {
        self.slots
            .get(slot)
            .unwrap_or(if slot == SECONDARY_AMMO_SLOT {
                &EquipmentSlot::Any
            } else {
                &EquipmentSlot::Empty
            })
    }

    fn slot_mut(&mut self, slot: usize) -> &mut EquipmentSlot {
        while self.slots.len() < EQUIPMENT_SIZE {
            self.slots.push(self.slot(self.slots.len()).clone());
        }
        &mut self.slots[slot]
    }
}

impl Inventory {
    fn slot_mut(&mut self, slot: usize) -> &mut Option<Item> {
        if self.slots.len() < INVENTORY_SIZE {
            self.slots.resize(INVENTORY_SIZE, None);
        }
        &mut self.slots[slot]
    }

    fn script_doses(&self, item: &Item) -> Option<Doses> {
        let (base, _) = injector::config::dose_of(&item.name)?;
        self.slots
            .iter()
            .flatten()
            .find(|other| {
                other.locked
                    && injector::config::dose_of(&other.name).is_some_and(|(b, _)| b == base)
            })
            .and_then(|other| other.doses.clone())
    }

    fn holds_pouch(&self) -> bool {
        self.slots.iter().flatten().any(Item::is_rune_pouch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Equipment {
        slots: Vec<EquipmentSlot>,
        autocast: bool,
    },
    Inventory {
        slots: Vec<Option<Item>>,
        pouch: Option<Vec<Item>>,
    },
    Prayers(Vec<String>),
}

#[derive(Debug, Clone, Default)]
pub struct Editor<L> {
    pub index: Option<usize>,
    opened: Option<String>,
    pub draft: L,
    pub selected: Option<usize>,
    pub selected_in_pouch: bool,
    pub reading: bool,
    pub error: Option<String>,
    pub invalid: Option<String>,
    pub same_as: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Editors {
    pub equipment: Editor<Equipment>,
    pub inventory: Editor<Inventory>,
    pub prayer: Editor<Prayer>,
}

impl Editors {
    pub fn same_as(&self) -> Option<&str> {
        self.equipment
            .same_as
            .as_deref()
            .or(self.inventory.same_as.as_deref())
            .or(self.prayer.same_as.as_deref())
    }

    pub fn answer_same(&mut self, layouts: &mut Layouts, save: bool) {
        self.equipment.answer_same(&mut layouts.equipment, save);
        self.inventory.answer_same(&mut layouts.inventory, save);
        self.prayer.answer_same(&mut layouts.prayer, save);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Read,
    ReadQuick,
}

const NEW_LAYOUT: &str = "New layout";

fn copy_name<L: Layout>(saved: &[L], name: &str) -> String {
    let free = |candidate: &str| saved.iter().all(|l| l.name() != candidate);
    let first = format!("{name} copy");
    if free(&first) {
        return first;
    }
    (2..)
        .map(|n| format!("{first} {n}"))
        .find(|candidate| free(candidate))
        .unwrap_or(first)
}

impl<L: Layout> Editor<L> {
    pub fn open(&mut self, saved: &[L], index: Option<usize>) {
        self.index = index.filter(|&i| i < saved.len());
        self.opened = self.index.map(|i| saved[i].name().to_owned());
        self.draft = self.index.map(|i| saved[i].clone()).unwrap_or_default();
        self.selected = None;
        self.selected_in_pouch = false;
        self.error = None;
        self.same_as = None;
    }

    pub fn finish_read(&mut self, result: Result<Read, String>, apply: impl FnOnce(&mut L, Read)) {
        self.reading = false;
        match result {
            Ok(read) => {
                self.error = None;
                apply(&mut self.draft, read);
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn dirty(&self, saved: &[L]) -> bool {
        self.index.and_then(|i| saved.get(i)) != Some(&self.draft)
    }

    fn follow(&mut self, saved: &[L]) {
        self.index = self
            .opened
            .as_deref()
            .and_then(|name| saved.iter().position(|l| l.name() == name));
        if self.index.is_none() {
            self.opened = None;
        }
    }

    fn begin_read(&mut self) {
        self.reading = true;
        self.error = None;
    }

    fn identical(&self, saved: &[L]) -> Option<String> {
        saved
            .iter()
            .enumerate()
            .filter(|&(i, _)| Some(i) != self.index)
            .find(|(_, layout)| {
                let mut renamed = (*layout).clone();
                renamed.set_name(self.draft.name().to_owned());
                renamed == self.draft
            })
            .map(|(_, layout)| layout.name().to_owned())
    }

    fn ask_save(&mut self, saved: &mut Vec<L>) {
        self.same_as = self.identical(saved);
        if self.same_as.is_none() {
            self.save(saved);
        }
    }

    fn answer_same(&mut self, saved: &mut Vec<L>, save: bool) {
        if self.same_as.take().is_some() && save {
            self.save(saved);
        }
    }

    fn save(&mut self, saved: &mut Vec<L>) {
        let name = self.draft.name().trim().to_owned();
        self.draft.set_name(name.clone());
        match self.index.filter(|&i| i < saved.len()) {
            Some(i) => saved[i] = self.draft.clone(),
            None => {
                saved.push(self.draft.clone());
                self.index = Some(saved.len() - 1);
            }
        }
        self.opened = Some(name);
    }

    fn duplicate(&mut self, saved: &mut Vec<L>) {
        let Some(i) = self.index.filter(|&i| i < saved.len()) else {
            return;
        };
        let mut copy = saved[i].clone();
        copy.set_name(copy_name(saved, copy.name()));
        saved.push(copy);
        self.open(saved, Some(saved.len() - 1));
    }

    fn remove(&mut self, saved: &mut Vec<L>) {
        let Some(i) = self.index.filter(|&i| i < saved.len()) else {
            return;
        };
        saved.remove(i);
        let next = i
            .checked_sub(1)
            .or_else(|| (!saved.is_empty()).then_some(0));
        self.open(saved, next);
    }

    fn header(
        &mut self,
        saved: &[L],
        ui: &mut Ui,
        with: &With<L>,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        self.follow(saved);
        let current = self
            .index
            .and_then(|i| saved.get(i))
            .map_or(NEW_LAYOUT, |l| l.name())
            .to_owned();
        let mut picks: Vec<Pick> = saved
            .iter()
            .enumerate()
            .map(|(i, layout)| {
                Pick::new(
                    layout.name().to_owned(),
                    self.index == Some(i),
                    edit(with, move |editor, saved| editor.open(saved, Some(i))),
                )
            })
            .collect();
        picks.push(Pick::new(
            NEW_LAYOUT,
            self.index.is_none(),
            edit(with, |editor, saved| editor.open(saved, None)),
        ));
        let name = ui.names[kind_index(L::KIND)].get_or_insert_with(|| {
            let with = with.clone();
            TextField::new(
                "",
                move |name, cx| with(cx, &mut |editor, _| editor.draft.set_name(name.clone())),
                window,
                cx,
            )
        });
        name.sync(self.draft.name(), window, cx);
        let trimmed = self.draft.name().trim();
        let taken = saved
            .iter()
            .enumerate()
            .any(|(i, l)| Some(i) != self.index && l.name() == trimmed);
        let can_save = !trimmed.is_empty() && !taken && self.invalid.is_none() && self.dirty(saved);
        let refusal = if let Some(invalid) = &self.invalid {
            invalid.clone()
        } else if taken {
            "Another layout has this name.".to_owned()
        } else if trimmed.is_empty() {
            "Give the layout a name.".to_owned()
        } else {
            "Nothing changed.".to_owned()
        };
        let opened = self.index.is_some();
        let width = px((COLUMN_WIDTH - 2.0 * f32::from(theme::ITEM_GAP)) / 3.0);
        let button = |id: &'static str,
                      label: &'static str,
                      enabled: bool,
                      change: fn(&mut Editor<L>, &mut Vec<L>)| {
            widgets::button(id, label, enabled, click(edit(with, change)))
                .w(width)
                .justify_center()
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(theme::ITEM_GAP)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(theme::LINE_GAP)
                            .child("Layout:")
                            .child(fields::select(
                                ("layout-picker", kind_index(L::KIND)),
                                current,
                                picks,
                                true,
                                Some(px(PICKER_WIDTH)),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(theme::LINE_GAP)
                            .child("Name:")
                            .child(name.input(true).w(px(NAME_WIDTH))),
                    ),
            )
            .child(
                div()
                    .mt(theme::LINE_GAP)
                    .flex()
                    .gap(theme::ITEM_GAP)
                    .child(
                        button("layout-save", "Save", can_save, Editor::ask_save)
                            .when(!can_save, |this| this.tooltip(widgets::tooltip(refusal))),
                    )
                    .child(button(
                        "layout-duplicate",
                        "Duplicate",
                        opened,
                        Editor::duplicate,
                    ))
                    .child(button("layout-remove", "Remove", opened, Editor::remove)),
            )
    }

    fn read_ui(
        &self,
        hint: Option<&str>,
        can_read: bool,
        quick: bool,
        with: &With<L>,
        on_read: &OnRead,
    ) -> Div {
        let enabled = can_read && !self.reading;
        let read = |action: Action| {
            let (with, on_read) = (with.clone(), on_read.clone());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                with(cx, &mut |editor, _| editor.begin_read());
                on_read(action, cx);
            }
        };
        let read_button = widgets::button(
            "layout-read",
            "Read from client",
            enabled,
            read(Action::Read),
        )
        .w_full()
        .justify_center()
        .relative()
        .tooltip(widgets::tooltip(if enabled {
            "Fills the layout with what the run's client holds now."
        } else {
            "The run's client needs the agent loaded."
        }))
        .when(self.reading, |this| {
            this.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(4.0))
                    .flex()
                    .items_center()
                    .child(Spinner::new().xsmall()),
            )
        });
        div()
            .w(px(COLUMN_WIDTH))
            .flex()
            .flex_col()
            .gap(theme::LINE_GAP)
            .when_some(hint, |this, hint| {
                this.child(widgets::weak(hint.to_owned()).w_full().text_center())
            })
            .child(read_button)
            .when(quick, |this| {
                this.child(
                    widgets::button(
                        "layout-read-quick",
                        "Read quick prayers",
                        enabled,
                        read(Action::ReadQuick),
                    )
                    .w_full()
                    .justify_center()
                    .when(enabled, |this| {
                        this.tooltip(widgets::tooltip(
                            "Fills the layout with the client's quick prayer selection.",
                        ))
                    }),
                )
            })
            .when_some(self.error.clone(), |this, error| {
                this.child(widgets::error(error))
            })
    }
}

fn range_text(item: &Item) -> String {
    match (item.min, item.max) {
        (0, 0) => "any amount".to_owned(),
        (min, max) if min == max => format!("x{min}"),
        (0, max) => format!("up to {max}"),
        (min, max) => format!("{min} to {max}"),
    }
}

fn doses_text(doses: &Doses) -> String {
    let list: Vec<String> = doses.accepted.iter().map(|d| format!("({d})")).collect();
    format!("doses {}", list.join(" "))
}

fn item_hover(item: &Item) -> String {
    let mut text = item_title(item);
    if item.stackable {
        text = format!("{text}, {}", range_text(item));
    }
    if let Some(doses) = &item.doses {
        text = format!("{text}, {}", doses_text(doses));
    }
    if item.locked {
        text.push_str("\nRequired by the script.");
    }
    text
}

fn item_label(item: &Item) -> String {
    if item.name.is_empty() {
        format!("Item {}", item.id)
    } else {
        item.name.clone()
    }
}

fn item_title(item: &Item) -> String {
    format!("{}  (id {})", item_label(item), item.id)
}

fn slot_name(slot: usize) -> &'static str {
    EQUIPMENT_SLOTS
        .iter()
        .find(|(s, _)| *s == slot)
        .map_or("", |(_, name)| name)
}

fn share_doses<'a>(items: impl IntoIterator<Item = &'a mut Item>, base: &str, doses: &Doses) {
    for item in items {
        if !item.locked && item.dose_base() == Some(base) {
            item.doses = Some(doses.clone());
        }
    }
}

fn no_room(missing: usize) -> String {
    if missing == 1 {
        "No room for an item the script requires: free a slot.".to_owned()
    } else {
        format!("No room for {missing} items the script requires: free {missing} slots.")
    }
}

const CONTROLLED: &str = "The script controls this prayer: it can't be customised.";

pub fn apply_prayers(draft: &mut Prayer, read: Read) {
    if let Read::Prayers(keys) = read {
        draft.prayers = keys;
        draft.sort();
    }
}

pub fn apply_equipment(draft: &mut Equipment, read: Read) {
    if let Read::Equipment { slots, autocast } = read {
        draft.slots = slots;
        draft.slots.resize(EQUIPMENT_SIZE, EquipmentSlot::Any);
        draft.autocast = autocast;
    }
}

fn enum_item(def: &injector::config::EnumDef, key: i32) -> Option<i32> {
    def.entries
        .iter()
        .find(|e| e.key == key)
        .and_then(|e| match &e.value {
            injector::config::Value::Int(id) => i32::try_from(*id).ok(),
            injector::config::Value::Str(_) => None,
        })
}

pub fn read_secondary_ammo(
    target: &Target,
    settings: &Settings,
    worn: &[injector::Item],
) -> Result<Option<Option<(i32, i32)>>, String> {
    let carried =
        backend::item_container(target, settings, INVENTORY_CONTAINER)?.unwrap_or_default();
    let mut ids: Vec<i32> = carried.iter().map(|item| item.id).collect();
    ids.extend(worn.iter().filter(|i| i.slot == CAPE_SLOT).map(|i| i.id));
    ids.retain(|&id| id >= 0);
    ids.sort_unstable();
    ids.dedup();
    let params = if ids.is_empty() {
        Vec::new()
    } else {
        backend::item_params(target, settings, &ids)?
    };
    let quiver = params.iter().flatten().any(|params| {
        matches!(params.get(&QUIVER_PARAM), Some(injector::config::Value::Int(value)) if *value > 0)
    });
    if quiver {
        let id = backend::varp(target, settings, QUIVER_AMMO_VARP)?.unwrap_or(-1);
        let amount = backend::varp(target, settings, QUIVER_AMOUNT_VARP)?.unwrap_or(0);
        return Ok(Some((id >= 0 && amount > 0).then_some((id, amount))));
    }
    if !carried.iter().any(|item| item.id == BOLT_POUCH) {
        return Ok(None);
    }
    let bolts = backend::enum_def(target, settings, POUCH_BOLTS_ENUM)?
        .ok_or("the cache has no bolt pouch enum")?;
    let index = backend::varbit(target, settings, POUCH_EXTRA_BOLT_VARBIT)?.unwrap_or(0);
    let amount = backend::varbit(target, settings, POUCH_EXTRA_AMOUNT_VARBIT)?.unwrap_or(0);
    Ok(Some(
        enum_item(&bolts, index)
            .filter(|&id| id > 0 && amount > 0)
            .map(|id| (id, amount)),
    ))
}

pub fn apply_inventory(draft: &mut Inventory, read: Read) {
    if let Read::Inventory { slots, pouch } = read {
        let locked: Vec<(usize, Item)> = draft
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| Some((i, slot.as_ref().filter(|item| item.locked)?.clone())))
            .collect();
        draft.slots = slots;
        draft.slots.resize(INVENTORY_SIZE, None);
        draft.pouch = pouch;
        for (at, item) in locked {
            let held = draft.slots.iter().flatten().any(|i| item.counts_as(i.id));
            if !held && let Some(slot @ None) = draft.slots.get_mut(at) {
                *slot = Some(item);
            }
        }
    }
}

pub type Described = (HashMap<i32, String>, HashMap<i32, bool>);

pub fn items_of(
    container: &[injector::Item],
    names: &HashMap<i32, String>,
    stackable: &HashMap<i32, bool>,
) -> Vec<Option<Item>> {
    container
        .iter()
        .map(|slot| {
            (slot.id >= 0).then(|| {
                Item::read(
                    slot.id,
                    slot.quantity,
                    names.get(&slot.id).cloned().unwrap_or_default(),
                    stackable.get(&slot.id).copied().unwrap_or(false),
                )
            })
        })
        .collect()
}

pub type With<L> = Rc<dyn Fn(&mut App, &mut dyn FnMut(&mut Editor<L>, &mut Vec<L>))>;

pub type OnRead = Rc<dyn Fn(Action, &mut App)>;

pub struct Editing<'a, L> {
    pub editor: &'a mut Editor<L>,
    pub saved: &'a mut Vec<L>,
    pub rules: &'a Rules,
    pub can_read: bool,
    pub with: With<L>,
    pub on_read: OnRead,
}

impl<L: Layout> Editing<'_, L> {
    pub fn fit(&mut self, known: &Known) {
        for layout in self.saved.iter_mut() {
            layout.fit(self.rules, known);
        }
        self.editor.invalid = self.editor.draft.fit(self.rules, known);
    }
}

type AmountOf = (Kind, usize, bool);

#[derive(Default)]
pub struct Ui {
    names: [Option<TextField>; 3],
    amounts: Option<(AmountOf, NumberField, NumberField)>,
    book: Rc<Cell<Option<Book>>>,
}

fn kind_index(kind: Kind) -> usize {
    match kind {
        Kind::Equipment => 0,
        Kind::Inventory => 1,
        Kind::Prayer => 2,
    }
}

fn edit<L: 'static>(
    with: &With<L>,
    change: impl Fn(&mut Editor<L>, &mut Vec<L>) + 'static,
) -> impl Fn(&mut App) + 'static {
    let with = with.clone();
    move |cx| with(cx, &mut |editor, saved| change(editor, saved))
}

fn click(
    action: impl Fn(&mut App) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| action(cx)
}

fn right_click(
    action: impl Fn(&mut App) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |event, _, cx| {
        if event.is_right_click() {
            action(cx);
        }
    }
}

trait Holds: Layout {
    fn item_at(&mut self, slot: usize, pouch: bool) -> Option<&mut Item>;
    fn share_doses_of(&mut self, _slot: usize, _pouch: bool) {}
}

impl Holds for Equipment {
    fn item_at(&mut self, slot: usize, _: bool) -> Option<&mut Item> {
        match self.slot_mut(slot) {
            EquipmentSlot::Item(item) => Some(item),
            _ => None,
        }
    }
}

impl Holds for Inventory {
    fn item_at(&mut self, slot: usize, pouch: bool) -> Option<&mut Item> {
        if pouch {
            self.pouch.as_mut()?.get_mut(slot)
        } else {
            self.slot_mut(slot).as_mut()
        }
    }

    fn share_doses_of(&mut self, slot: usize, pouch: bool) {
        if pouch {
            return;
        }
        let Some((base, doses)) = self
            .slots
            .get(slot)
            .and_then(Option::as_ref)
            .and_then(|item| Some((item.dose_base()?.to_owned(), item.doses.clone()?)))
        else {
            return;
        };
        share_doses(self.slots.iter_mut().flatten(), &base, &doses);
    }
}

fn edit_item<L: Holds>(
    with: &With<L>,
    slot: usize,
    pouch: bool,
    change: impl Fn(&mut Item) + 'static,
) -> impl Fn(&mut App) + 'static {
    edit(with, move |editor, _| {
        if let Some(item) = editor.draft.item_at(slot, pouch) {
            change(item);
        }
    })
}

fn edit_doses<L: Holds>(
    with: &With<L>,
    slot: usize,
    pouch: bool,
    change: impl Fn(&mut Doses) + 'static,
) -> impl Fn(&mut App) + 'static {
    edit(with, move |editor, _| {
        if let Some(doses) = editor
            .draft
            .item_at(slot, pouch)
            .and_then(|item| item.doses.as_mut())
        {
            change(doses);
            doses.sort();
        }
        editor.draft.share_doses_of(slot, pouch);
    })
}

const fn grid_width(columns: usize, cell: f32, gap: f32) -> f32 {
    columns as f32 * cell + (columns - 1) as f32 * gap
}

const PRAYER_CELL: f32 = 42.0;
const PRAYER_GAP: f32 = 4.0;
const SLOT_GAP: f32 = 6.0;
const POUCH_GAP: f32 = 8.0;
const SPELL_CELL: f32 = 30.0;
const SPELL_GAP: f32 = 3.0;
const PICKER_WIDTH: f32 = 100.0;
const NAME_WIDTH: f32 = 160.0;
const AMOUNT_WIDTH: f32 = 70.0;
const PART_GAP: f32 = 24.0;

const COLUMN_WIDTH: f32 = PICKER_WIDTH + 8.0 + NAME_WIDTH;

fn frame(
    id: impl Into<ElementId>,
    width: f32,
    height: f32,
    radius: f32,
    on: bool,
    outlined: bool,
) -> Stateful<Div> {
    let fill: Hsla = if on {
        theme::alpha(theme::BLUE, 0.35)
    } else {
        theme::BG_HL.into()
    };
    let hovered: Hsla = if on { fill } else { theme::SEL.into() };
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius))
        .border(px(1.5))
        .bg(fill)
        .border_color(if outlined {
            theme::BLUE.into()
        } else {
            theme::alpha(theme::BLUE, 0.0)
        })
        .hover(move |style| style.bg(hovered).border_color(theme::BLUE))
}

fn faint(text: impl Into<gpui_kit::SharedString>) -> Div {
    div()
        .text_size(theme::small())
        .text_color(theme::COMMENT)
        .child(text.into())
}

fn item_fallback(item: &Item) -> String {
    if item.name.is_empty() {
        item.id.to_string()
    } else {
        item.name.clone()
    }
}

fn padlock(width: f32) -> Div {
    let size = (width * 0.32).clamp(9.0, 14.0);
    let left = width - size - 2.0;
    let top = size * 0.55 + 2.0;
    let height = size * 0.75;
    let lift = size * 0.55 + 1.5;
    let radius = size * 0.3;
    let stroke = size * 0.16;
    let gold = rgb(0xe8be50);
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(
            div()
                .absolute()
                .left(px(left - 2.0))
                .top(px(top - lift - size * 0.27))
                .w(px(size + 4.0))
                .h(px(height + 2.0 * lift))
                .rounded(px(3.0))
                .bg(rgba(0x000000aa)),
        )
        .child(
            div()
                .absolute()
                .left(px(left + size / 2.0 - radius - stroke / 2.0))
                .top(px(top - radius - stroke / 2.0))
                .w(px(2.0 * radius + stroke))
                .h(px(radius + stroke / 2.0 + 1.0))
                .border_t(px(stroke))
                .border_l(px(stroke))
                .border_r(px(stroke))
                .border_color(gold)
                .rounded_t(px(radius + stroke / 2.0)),
        )
        .child(
            div()
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(size))
                .h(px(height))
                .rounded(px(1.5))
                .bg(gold)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(size * 0.2))
                        .rounded_full()
                        .bg(rgba(0x000000c8)),
                ),
        )
}

fn item_slot(
    id: impl Into<ElementId>,
    icons: &mut Icons,
    item: Option<&Item>,
    empty_text: &str,
    selected: bool,
) -> Stateful<Div> {
    let frame = frame(id, SLOT_CELL.width, SLOT_CELL.height, 3.0, false, selected);
    match item {
        Some(item) => frame
            .child(crate::icons::slot(
                icons.image(item.icon_key()),
                &item_fallback(item),
            ))
            .when(item.locked, |this| this.child(padlock(SLOT_CELL.width))),
        None => frame.child(faint(empty_text.to_owned())),
    }
}

fn sprite_face(
    icons: &mut Icons,
    sprite: i32,
    cell: f32,
    padding: f32,
    faded: bool,
    name: &str,
) -> Div {
    match icons.image(Key::Sprite(sprite)) {
        Some(image) => {
            let size = image.size(0);
            let room = cell - padding;
            div()
                .flex_none()
                .w(px((size.width.0 as f32).min(room)))
                .h(px((size.height.0 as f32).min(room)))
                .when(faded, |this| this.opacity(90.0 / 255.0))
                .child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
        }
        None => faint(
            name.split(' ')
                .map(|w| w.chars().next().unwrap_or(' '))
                .collect::<String>(),
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn item_ui<L: Holds>(
    item: &mut Item,
    (slot, pouch): (usize, bool),
    doses_fixed: bool,
    cap: i32,
    ui: &mut Ui,
    with: &With<L>,
    window: &mut Window,
    cx: &mut App,
) -> (Div, bool) {
    let column = div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .gap(theme::LINE_GAP)
        .child(div().text_center().child(item_title(item)));
    if item.locked {
        let mut parts = Vec::new();
        if item.stackable {
            parts.push(range_text(item));
        }
        if let Some(doses) = &item.doses {
            parts.push(doses_text(doses));
        }
        let column =
            column
                .child(div().text_center().text_color(theme::BLUE).child(
                    "The script requires this item: it can be moved, not removed or changed.",
                ))
                .when(!parts.is_empty(), |this| {
                    this.child(widgets::weak(parts.join(", ")))
                });
        return (column, false);
    }
    let mut column = column;
    if item.stackable {
        let key = (L::KIND, slot, pouch);
        if ui.amounts.as_ref().is_none_or(|(at, ..)| *at != key) {
            let range = Range::new(0.0..=f64::from(cap)).integer();
            let (with_min, with_max) = (with.clone(), with.clone());
            let min = NumberField::new(
                range,
                move |value, _, cx| {
                    with_min(cx, &mut |editor, _| {
                        if let Some(item) = editor.draft.item_at(slot, pouch) {
                            item.min = value as i32;
                            if item.min > item.max {
                                item.max = item.min;
                            }
                        }
                    })
                },
                window,
                cx,
            );
            let max = NumberField::new(
                range,
                move |value, settled, cx| {
                    with_max(cx, &mut |editor, _| {
                        if let Some(item) = editor.draft.item_at(slot, pouch) {
                            if !settled && value > 0.0 && (value as i32) < item.min {
                                return;
                            }
                            item.max = value as i32;
                            if item.max == 0 || item.max < item.min {
                                item.min = item.min.min(item.max);
                            }
                        }
                    })
                },
                window,
                cx,
            );
            ui.amounts = Some((key, min, max));
        }
        if let Some((_, min, max)) = &ui.amounts {
            min.sync(f64::from(item.min), window, cx);
            max.sync(f64::from(item.max), window, cx);
            column = column
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::ITEM_GAP)
                        .child("Min")
                        .child(min.input(true).stepper(false).w(px(AMOUNT_WIDTH)))
                        .child("Max")
                        .child(max.input(true).stepper(false).w(px(AMOUNT_WIDTH))),
                )
                .child(widgets::weak(
                    "Equal: exactly that many. Both 0: any amount.",
                ));
        }
    }
    if !item.variants.is_empty() {
        let row = item.variants.iter().fold(
            div()
                .flex()
                .flex_wrap()
                .justify_center()
                .items_center()
                .gap(theme::ITEM_GAP)
                .child("Also counts:"),
            |row, &id| {
                row.child(fields::checkbox(
                    ("item-variant", id as usize),
                    format!("id {id}"),
                    item.ids.contains(&id),
                    true,
                    {
                        let with = with.clone();
                        move |on, cx| {
                            edit_item(&with, slot, pouch, move |item| {
                                if on {
                                    item.ids.push(id);
                                    item.ids.sort_unstable();
                                } else {
                                    item.ids.retain(|&other| other != id);
                                }
                            })(cx)
                        }
                    },
                ))
            },
        );
        column = column.child(row).child(
            widgets::weak(
                "Items of the same name, such as a used and an unused one. The read id is taken first.",
            )
            .text_center(),
        );
    }
    if doses_fixed {
        if let Some(doses) = &item.doses {
            column = column.child(widgets::weak(format!(
                "{}: the same as the item the script requires.",
                doses_text(doses)
            )));
        }
        return (column, false);
    }
    let Some(doses) = item.doses.as_mut() else {
        return (column, false);
    };
    let before = doses.clone();
    doses.sort();
    let resorted = *doses != before;
    let row = doses.all.iter().fold(
        div()
            .flex()
            .flex_wrap()
            .justify_center()
            .items_center()
            .gap(theme::ITEM_GAP)
            .child("Doses:"),
        |row, &dose| {
            row.child(fields::checkbox(
                ("item-dose", dose as usize),
                format!("({dose})"),
                doses.accepted.contains(&dose),
                true,
                {
                    let with = with.clone();
                    move |on, cx| {
                        edit_doses(&with, slot, pouch, move |doses| {
                            if on {
                                doses.accepted.push(dose);
                            } else if doses.accepted.len() > 1 {
                                doses.accepted.retain(|&d| d != dose);
                            }
                        })(cx)
                    }
                },
            ))
        },
    );
    let order = |highest: bool| {
        edit_doses(with, slot, pouch, move |doses| {
            doses.highest_first = highest
        })
    };
    let column = column
        .child(row)
        .child(fields::select(
            "dose-order",
            if doses.highest_first {
                "Highest first"
            } else {
                "Lowest first"
            },
            vec![
                Pick::new("Highest first", doses.highest_first, order(true)),
                Pick::new("Lowest first", !doses.highest_first, order(false)),
            ],
            true,
            None,
        ))
        .child(widgets::weak(
            "A carried dose that isn't ticked is swapped at the bank.",
        ));
    (column, resorted)
}

fn column() -> Div {
    div()
        .w(px(COLUMN_WIDTH))
        .flex_none()
        .flex()
        .flex_col()
        .gap(theme::LINE_GAP)
}

fn centered(child: impl IntoElement) -> Div {
    div().w_full().flex().justify_center().child(child)
}

pub fn equipment_ui(
    editing: Editing<Equipment>,
    ui: &mut Ui,
    icons: &mut Icons,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let Editing {
        editor,
        saved,
        rules,
        can_read,
        with,
        on_read,
    } = editing;
    let (cell, gap) = (SLOT_CELL, SLOT_GAP);
    let header = editor.header(saved, ui, &with, window, cx);
    let hint = if rules.required.is_empty() {
        "Right-click to empty."
    } else {
        "Right-click to empty.\nPadlocked items are the script's."
    };
    let read = editor.read_ui(Some(hint), can_read, false, &with, &on_read);
    let grid = EQUIPMENT_CELLS.iter().fold(
        div()
            .relative()
            .flex_none()
            .w(px(grid_width(3, cell.width, gap)))
            .h(px(5.0 * cell.height + 4.0 * gap)),
        |grid, &(slot, column, row)| {
            let name = slot_name(slot);
            let (item, text, hover) = match editor.draft.slot(slot) {
                EquipmentSlot::Item(item) => {
                    (Some(item), "", format!("{name}: {}", item_hover(item)))
                }
                EquipmentSlot::Empty => (None, "", format!("{name}: must be empty.")),
                EquipmentSlot::Any => (
                    None,
                    "any",
                    format!("{name}: anything or nothing may be worn."),
                ),
            };
            let hover = if slot == SECONDARY_AMMO_SLOT {
                format!("{hover}\n{SECONDARY_AMMO_HINT}")
            } else {
                hover
            };
            grid.child(
                item_slot(
                    ("equipment-slot", slot),
                    icons,
                    item,
                    text,
                    editor.selected == Some(slot),
                )
                .absolute()
                .left(px(column as f32 * (cell.width + gap)))
                .top(px(row as f32 * (cell.height + gap)))
                .tooltip(widgets::tooltip(hover))
                .on_click(click(edit(&with, move |editor, _| {
                    editor.selected = Some(slot)
                })))
                .on_aux_click(right_click(edit(&with, move |editor, _| {
                    editor.selected = Some(slot);
                    let slot = editor.draft.slot_mut(slot);
                    if !matches!(slot, EquipmentSlot::Item(item) if item.locked) {
                        *slot = EquipmentSlot::Empty;
                    }
                }))),
            )
        },
    );
    let details = editor.selected.map(|slot| {
        let details = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(theme::LINE_GAP)
            .child(widgets::strong(slot_name(slot)))
            .when(slot == SECONDARY_AMMO_SLOT, |this| {
                this.child(widgets::weak(SECONDARY_AMMO_HINT).text_center())
            });
        match editor.draft.slot_mut(slot) {
            EquipmentSlot::Item(item) => details
                .child(item_ui(item, (slot, false), false, i32::MAX, ui, &with, window, cx).0),
            state => {
                const EMPTY: &str = "Must be empty";
                const ANY: &str = "Any";
                let any = *state == EquipmentSlot::Any;
                let mode = |mode: EquipmentSlot| {
                    edit(&with, move |editor, _| {
                        *editor.draft.slot_mut(slot) = mode.clone()
                    })
                };
                details.child(fields::select(
                    "equipment-slot-mode",
                    if any { ANY } else { EMPTY },
                    vec![
                        Pick::new(EMPTY, !any, mode(EquipmentSlot::Empty)),
                        Pick::new(ANY, any, mode(EquipmentSlot::Any)),
                    ],
                    true,
                    None,
                ))
            }
        }
    });
    let layout = column()
        .child(header)
        .child(read.mt(px(6.0)))
        .child(centered(grid).mt(px(6.0)))
        .children(details.map(|details| details.mt(px(6.0))));
    let spells = spell_ui(&editor.draft, ui, icons, &with);
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .justify_center()
        .items_start()
        .gap(px(PART_GAP))
        .child(layout)
        .child(spells)
}

fn spell_ui(draft: &Equipment, ui: &Ui, icons: &mut Icons, with: &With<Equipment>) -> Div {
    let book = ui
        .book
        .get()
        .or_else(|| draft.spell.as_deref().and_then(spell_info).map(|s| s.book))
        .unwrap_or(Book::Standard);
    let books = [Book::Standard, Book::Ancient, Book::Arceuus]
        .into_iter()
        .map(|option| {
            let (chosen, with) = (ui.book.clone(), with.clone());
            Pick::new(option.label(), book == option, move |cx| {
                chosen.set(Some(option));
                with(cx, &mut |_, _| {});
            })
        })
        .collect();
    let mut columns: Vec<(&str, Vec<&SpellInfo>)> = Vec::new();
    for info in AUTOCAST_SPELLS.iter().filter(|s| s.book == book) {
        let column = spell_column(info);
        match columns.iter_mut().find(|(name, _)| *name == column) {
            Some((_, spells)) => spells.push(info),
            None => columns.push((column, vec![info])),
        }
    }
    for (_, spells) in &mut columns {
        spells.sort_by_key(|s| s.level);
    }
    let grid = columns.into_iter().fold(
        div().flex().justify_center().gap(px(SPELL_GAP)),
        |grid, (_, spells)| {
            grid.child(spells.into_iter().fold(
                div().flex().flex_col().gap(px(SPELL_GAP)),
                |column, info| {
                    let on = draft.spell.as_deref() == Some(info.key);
                    let key = info.key;
                    column.child(
                        frame(
                            ("spell", info.sprite as usize),
                            SPELL_CELL,
                            SPELL_CELL,
                            3.0,
                            on,
                            on,
                        )
                        .child(sprite_face(
                            icons,
                            info.sprite,
                            SPELL_CELL,
                            4.0,
                            false,
                            info.name,
                        ))
                        .tooltip(widgets::tooltip(format!(
                            "{} (level {})",
                            info.name, info.level
                        )))
                        .on_click(click(edit(with, move |editor, _| {
                            let draft = &mut editor.draft;
                            draft.spell = if draft.spell.as_deref() == Some(key) {
                                None
                            } else {
                                Some(key.to_owned())
                            };
                        }))),
                    )
                },
            ))
        },
    );
    let chosen = match draft.spell.as_deref().and_then(spell_info) {
        Some(info) => div().child(format!(
            "{} ({}, level {})",
            info.name,
            info.book.label(),
            info.level
        )),
        None => widgets::weak("No spell."),
    };
    column()
        .child(widgets::strong(if draft.autocast {
            "Autocast"
        } else {
            "Spell to cast by hand"
        }))
        .child(widgets::weak(if draft.autocast {
            "The weapon can autocast: the script sets this spell on the combat tab."
        } else {
            "The weapon can't autocast (or none was read): the script gets the spell to cast itself."
        }))
        .child(
            div().mt(theme::LINE_GAP).child(fields::select(
                "spell-book",
                book.label(),
                books,
                true,
                Some(px(COLUMN_WIDTH)),
            )),
        )
        .child(grid.mt(theme::LINE_GAP))
        .child(chosen)
}

#[derive(Clone)]
struct Dragged {
    slot: usize,
    picture: Option<Arc<RenderImage>>,
    fallback: String,
    locked: bool,
}

struct Ghost {
    dragged: Dragged,
    offset: Point<gpui_kit::Pixels>,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .left(self.offset.x - px(SLOT_CELL.width / 2.0))
            .top(self.offset.y - px(SLOT_CELL.height / 2.0))
            .child(
                frame(
                    "inventory-ghost",
                    SLOT_CELL.width,
                    SLOT_CELL.height,
                    3.0,
                    false,
                    true,
                )
                .child(crate::icons::slot(
                    self.dragged.picture.clone(),
                    &self.dragged.fallback,
                ))
                .when(self.dragged.locked, |this| {
                    this.child(padlock(SLOT_CELL.width))
                }),
            )
    }
}

pub fn inventory_ui(
    editing: Editing<Inventory>,
    ui: &mut Ui,
    icons: &mut Icons,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let Editing {
        editor,
        saved,
        rules,
        can_read,
        with,
        on_read,
    } = editing;
    let header = editor.header(saved, ui, &with, window, cx);
    let hint = if rules.required.is_empty() {
        "Drag to move.\nRight-click to empty."
    } else {
        "Drag to move. Right-click to empty.\nPadlocked items are the script's."
    };
    let read = editor.read_ui(Some(hint), can_read, false, &with, &on_read);
    let select = |slot: usize, pouch: bool| {
        edit(&with, move |editor, _| {
            editor.selected = Some(slot);
            editor.selected_in_pouch = pouch;
        })
    };
    let mut grid = div()
        .flex_none()
        .w(px(grid_width(INVENTORY_COLUMNS, SLOT_CELL.width, SLOT_GAP)))
        .grid()
        .grid_cols(INVENTORY_COLUMNS as u16)
        .gap(px(SLOT_GAP));
    for slot in 0..INVENTORY_SIZE {
        let item = editor.draft.slots.get(slot).and_then(Option::as_ref);
        let selected = editor.selected == Some(slot) && !editor.selected_in_pouch;
        let hover = item.map_or_else(|| format!("Slot {slot}: empty"), item_hover);
        let dragged = item.map(|item| Dragged {
            slot,
            picture: icons.image(item.icon_key()),
            fallback: item_fallback(item),
            locked: item.locked,
        });
        let moved = with.clone();
        grid = grid.child(
            item_slot(("inventory-slot", slot), icons, item, "", selected)
                .tooltip(widgets::tooltip(hover))
                .on_click(click(select(slot, false)))
                .on_aux_click(right_click(edit(&with, move |editor, _| {
                    let slot_item = editor.draft.slot_mut(slot);
                    if !slot_item.as_ref().is_some_and(|item| item.locked) {
                        *slot_item = None;
                    }
                    editor.selected = Some(slot);
                    editor.selected_in_pouch = false;
                })))
                .when_some(dragged, |this, dragged| {
                    this.on_drag(dragged, |dragged, offset, _, cx| {
                        let dragged = dragged.clone();
                        cx.new(|_| Ghost { dragged, offset })
                    })
                })
                .on_drop(move |dragged: &Dragged, _, cx| {
                    let from = dragged.slot;
                    if from == slot {
                        return;
                    }
                    moved(cx, &mut |editor, _| {
                        let slots = &mut editor.draft.slots;
                        slots.resize(slots.len().max(INVENTORY_SIZE), None);
                        slots.swap(from, slot);
                        editor.selected = Some(slot);
                        editor.selected_in_pouch = false;
                    });
                }),
        );
    }
    let mut details = div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .text_center()
        .gap(theme::LINE_GAP);
    if editor.draft.pouch.is_some() || editor.draft.holds_pouch() {
        let selected_rune = editor.selected.filter(|_| editor.selected_in_pouch);
        let runes = editor.draft.pouch.get_or_insert_with(Vec::new);
        let row = (0..POUCH_SIZE).fold(div().flex().gap(px(POUCH_GAP)), |row, i| {
            let hover = runes.get(i).map_or_else(|| "Empty".to_owned(), item_hover);
            row.child(
                item_slot(
                    ("pouch-slot", i),
                    icons,
                    runes.get(i),
                    "",
                    selected_rune == Some(i),
                )
                .tooltip(widgets::tooltip(hover))
                .on_click(click(select(i, true)))
                .on_aux_click(right_click(edit(&with, move |editor, _| {
                    if let Some(runes) = editor.draft.pouch.as_mut()
                        && i < runes.len()
                    {
                        runes.remove(i);
                        editor.selected = None;
                    }
                }))),
            )
        });
        details = details.child(widgets::strong("Rune pouch")).child(row);
        if let Some(rune) = selected_rune.and_then(|i| runes.get_mut(i)) {
            let index = selected_rune.unwrap_or_default();
            details = details.child(
                item_ui(
                    rune,
                    (index, true),
                    false,
                    POUCH_MAX_AMOUNT,
                    ui,
                    &with,
                    window,
                    cx,
                )
                .0,
            );
        }
        details = details
            .child(widgets::weak(
                "Read from client fills it from the pouch's contents.",
            ))
            .child(div().h(px(6.0)));
    }
    if let Some(slot) = editor.selected.filter(|_| !editor.selected_in_pouch) {
        details = details.child(widgets::strong(format!("Slot {slot}")));
        let fixed = editor
            .draft
            .slots
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(|item| !item.locked && editor.draft.script_doses(item).is_some());
        let mut resorted = false;
        details = match editor.draft.slot_mut(slot) {
            Some(item) => {
                let (shown, sorted) =
                    item_ui(item, (slot, false), fixed, i32::MAX, ui, &with, window, cx);
                resorted = sorted;
                details.child(shown)
            }
            None => details.child("Empty."),
        };
        if resorted {
            editor.draft.share_doses_of(slot, false);
        }
    }
    if let Some(invalid) = &editor.invalid {
        details = details.child(widgets::error(invalid.clone()));
    }
    centered(
        column()
            .child(header)
            .child(read.mt(px(6.0)))
            .child(centered(grid).mt(px(6.0)))
            .child(details.mt(px(6.0))),
    )
}

pub fn prayer_ui(
    editing: Editing<Prayer>,
    ui: &mut Ui,
    icons: &mut Icons,
    prayer_level: Option<u32>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let Editing {
        editor,
        saved,
        rules,
        can_read,
        with,
        on_read,
    } = editing;
    let header = editor.header(saved, ui, &with, window, cx);
    let read = editor.read_ui(None, can_read, true, &with, &on_read);
    let grid = PRAYERS.iter().enumerate().fold(
        div()
            .flex_none()
            .w(px(grid_width(PRAYER_COLUMNS, PRAYER_CELL, PRAYER_GAP)))
            .grid()
            .grid_cols(PRAYER_COLUMNS as u16)
            .gap(px(PRAYER_GAP)),
        |grid, (i, info)| {
            let on = editor.draft.has(info.key);
            let blocked = rules.blocks(info.key);
            let too_high = prayer_level.is_some_and(|level| level < info.level);
            let hover = if blocked {
                format!("{}: {CONTROLLED}", info.name)
            } else if too_high {
                format!(
                    "{} (level {}, above the client's {})",
                    info.name,
                    info.level,
                    prayer_level.unwrap_or(0)
                )
            } else {
                format!("{} (level {})", info.name, info.level)
            };
            let key = info.key;
            grid.child(
                frame(
                    ("prayer", i),
                    PRAYER_CELL,
                    PRAYER_CELL,
                    4.0,
                    on,
                    on || editor.selected == Some(i),
                )
                .child(sprite_face(
                    icons,
                    info.sprite,
                    PRAYER_CELL,
                    6.0,
                    too_high || blocked,
                    info.name,
                ))
                .when(blocked, |this| this.child(padlock(PRAYER_CELL)))
                .tooltip(widgets::tooltip(hover))
                .on_click(click(edit(&with, move |editor, _| {
                    if blocked {
                        editor.selected = Some(i);
                    } else {
                        editor.draft.toggle(key);
                        editor.selected = None;
                    }
                }))),
            )
        },
    );
    let controlled = editor
        .selected
        .and_then(|i| PRAYERS.get(i))
        .filter(|p| rules.blocks(p.key))
        .map(|info| {
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .child(widgets::strong(info.name))
                .child(
                    div()
                        .text_center()
                        .text_color(theme::BLUE)
                        .child(CONTROLLED),
                )
        });
    let names: Vec<&str> = editor
        .draft
        .prayers
        .iter()
        .filter_map(|k| prayer_info(k).map(|p| p.name))
        .collect();
    let names = if names.is_empty() {
        widgets::weak("No prayers: click them in the book, or read the ones on in the client.")
    } else {
        div().child(names.join(", "))
    };
    centered(
        column()
            .child(header)
            .child(read.mt(px(6.0)))
            .child(centered(grid).mt(px(6.0)))
            .children(controlled.map(|controlled| controlled.mt(px(6.0))))
            .child(names.mt(px(6.0))),
    )
}

pub fn picker(
    kind: Kind,
    layouts: &Layouts,
    chosen: &mut Option<String>,
    id: &str,
    rules: &Rules,
    enabled: bool,
    on_pick: impl Fn(Option<String>, &mut App) + 'static,
) -> Div {
    let names = kind.names(layouts);
    if chosen
        .as_deref()
        .is_some_and(|name| !names.contains(&name) || kind.unusable(layouts, name, rules).is_some())
    {
        *chosen = None;
    }
    let on_pick = Rc::new(on_pick);
    let pick = |name: Option<String>| {
        let on_pick = on_pick.clone();
        move |cx: &mut App| on_pick(name.clone(), cx)
    };
    let mut picks = vec![Pick::new("None", chosen.is_none(), pick(None))];
    for name in names {
        picks.push(match kind.unusable(layouts, name, rules) {
            Some(why) => Pick::refused(name.to_owned(), why),
            None => Pick::new(
                name.to_owned(),
                chosen.as_deref() == Some(name),
                pick(Some(name.to_owned())),
            ),
        });
    }
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::LINE_GAP)
        .child(fields::select(
            format!("layout-field-{id}"),
            chosen.clone().unwrap_or_else(|| "None".to_owned()),
            picks,
            enabled,
            None,
        ))
        .child(widgets::weak(format!(
            "Edit them in the {} tab.",
            kind.label()
        )))
}

pub fn paired<K: Copy, V, C: FromIterator<(K, V)>>(ids: &[K], values: Vec<Option<V>>) -> C {
    ids.iter()
        .zip(values)
        .filter_map(|(&id, value)| Some((id, value?)))
        .collect()
}

pub fn item_info<N, S>(target: &Target, settings: &Settings, ids: &[i32]) -> Result<(N, S), String>
where
    N: FromIterator<(i32, String)>,
    S: FromIterator<(i32, bool)>,
{
    let names = backend::item_names(target, settings, ids)?;
    let stacks = backend::item_stackable(target, settings, ids)?;
    Ok((paired(ids, names), paired(ids, stacks)))
}

pub fn describe(target: &Target, settings: &Settings, ids: &[i32]) -> Result<Known, String> {
    let names = backend::item_names(target, settings, ids)?;
    let stacks = backend::item_stackable(target, settings, ids)?;
    Ok(ids
        .iter()
        .zip(names)
        .zip(stacks)
        .map(|((&id, name), stacks)| (id, (name.unwrap_or_default(), stacks.unwrap_or(false))))
        .collect())
}

pub fn read_client(
    target: &Target,
    settings: &Settings,
    kind: Kind,
    quick: bool,
) -> Result<Read, String> {
    let container = match kind {
        Kind::Equipment => EQUIPMENT_CONTAINER,
        Kind::Inventory => INVENTORY_CONTAINER,
        Kind::Prayer => {
            let mut keys = Vec::new();
            if quick {
                let mask = backend::varbit(target, settings, QUICK_SELECTED_VARBIT)?
                    .ok_or("the client has no quick prayer selection")?;
                let selected: Vec<&PrayerInfo> = PRAYERS
                    .iter()
                    .filter(|p| mask >> p.quick_bit & 1 == 1)
                    .collect();
                let mut unlocked = Vec::new();
                for p in &selected {
                    if let Some(unlock) = p.unlock
                        && backend::varbit(target, settings, unlock)? == Some(1)
                    {
                        unlocked.push(p.key);
                    }
                }
                for p in selected {
                    let replaced = PRAYERS
                        .iter()
                        .any(|u| u.replaces == Some(p.key) && unlocked.contains(&u.key));
                    let locked_upgrade = p.replaces.is_some() && !unlocked.contains(&p.key);
                    if !replaced && !locked_upgrade {
                        keys.push(p.key.to_owned());
                    }
                }
            } else {
                for p in &PRAYERS {
                    if backend::varbit(target, settings, p.varbit)? == Some(1) {
                        keys.push(p.key.to_owned());
                    }
                }
            }
            return Ok(Read::Prayers(keys));
        }
    };
    let items = backend::item_container(target, settings, container)?
        .ok_or("the client holds no such container")?;
    let describe = |ids: &[i32]| -> Result<Described, String> {
        let mut ids: Vec<i32> = ids.iter().copied().filter(|&id| id >= 0).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return Ok(Default::default());
        }
        item_info(target, settings, &ids)
    };
    let ids: Vec<i32> = items.iter().map(|item| item.id).collect();
    let (names, stackable) = describe(&ids)?;
    let mut slots = items_of(&items, &names, &stackable);
    let mut single: Vec<i32> = slots
        .iter()
        .flatten()
        .filter(|item| !item.stackable)
        .map(|item| item.id)
        .collect();
    single.sort_unstable();
    single.dedup();
    if !single.is_empty() {
        let families: HashMap<i32, injector::config::ItemFamily> = single
            .iter()
            .copied()
            .zip(backend::item_families(target, settings, &single)?)
            .collect();
        add_families(slots.iter_mut().flatten(), &families);
    }
    match kind {
        Kind::Prayer => unreachable!("read above"),
        Kind::Equipment => {
            let mut slots: Vec<EquipmentSlot> = slots
                .into_iter()
                .map(|item| item.map_or(EquipmentSlot::Empty, EquipmentSlot::Item))
                .collect();
            slots.resize(SECONDARY_AMMO_SLOT, EquipmentSlot::Empty);
            slots.push(match read_secondary_ammo(target, settings, &items)? {
                None => EquipmentSlot::Any,
                Some(None) => EquipmentSlot::Empty,
                Some(Some((id, quantity))) => {
                    let (names, stacks) = describe(&[id])?;
                    EquipmentSlot::Item(Item::read(
                        id,
                        quantity,
                        names.get(&id).cloned().unwrap_or_default(),
                        stacks.get(&id).copied().unwrap_or(true),
                    ))
                }
            });
            Ok(Read::Equipment {
                autocast: backend::varbit(target, settings, WEAPON_CATEGORY_VARBIT)?
                    .is_some_and(|category| AUTOCAST_WEAPON_CATEGORIES.contains(&category)),
                slots,
            })
        }
        Kind::Inventory => {
            let has_pouch = slots.iter().flatten().any(Item::is_rune_pouch);
            let pouch = if has_pouch {
                let runes = backend::enum_def(target, settings, POUCH_RUNES_ENUM)?
                    .ok_or("the cache has no rune pouch enum")?;
                let mut held = Vec::new();
                for (rune, amount) in POUCH_RUNE_VARBITS.iter().zip(POUCH_AMOUNT_VARBITS) {
                    let index = backend::varbit(target, settings, *rune)?.unwrap_or(0);
                    let amount = backend::varbit(target, settings, amount)?.unwrap_or(0);
                    let id = runes.entries.iter().find(|e| e.key == index).and_then(|e| {
                        match &e.value {
                            injector::config::Value::Int(id) => i32::try_from(*id).ok(),
                            injector::config::Value::Str(_) => None,
                        }
                    });
                    if let Some(id) = id.filter(|&id| id > 0 && amount > 0) {
                        held.push((id, amount));
                    }
                }
                let ids: Vec<i32> = held.iter().map(|(id, _)| *id).collect();
                let (names, _) = describe(&ids)?;
                Some(
                    held.into_iter()
                        .map(|(id, quantity)| {
                            Item::read(
                                id,
                                quantity,
                                names.get(&id).cloned().unwrap_or_default(),
                                true,
                            )
                        })
                        .collect(),
                )
            } else {
                None
            };
            Ok(Read::Inventory { slots, pouch })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_layouts_are_kept_and_copied() {
        let dir = std::env::temp_dir().join(format!("volcren-layouts-{}", std::process::id()));
        let mut storage = crate::storage::Storage::at(None);
        let (none, message) = load::<ByScript>(&storage, "layouts", Some(&dir));
        assert!(none.is_empty() && message.is_none());

        let mut saved = ByScript::default();
        let zulrah = saved.entry("Zulrah".into()).or_default();
        zulrah.prayer.push(Prayer {
            name: "Boost".into(),
            prayers: vec!["rigour".into()],
        });
        let mut potion = item(2434, 1, false);
        potion.doses = Some(Doses {
            all: vec![1, 2, 3, 4],
            accepted: vec![4],
            highest_first: true,
        });
        zulrah.inventory.push(Inventory {
            name: "Trip".into(),
            slots: vec![Some(item(995, 1000, true)), None, Some(potion)],
            pouch: Some(vec![item(565, 100, true)]),
        });
        zulrah.equipment.push(Equipment {
            name: "Ranged".into(),
            slots: vec![
                EquipmentSlot::Item(item(23971, 1, false)),
                EquipmentSlot::Any,
            ],
            spell: None,
            autocast: false,
        });
        storage.set("layouts", &saved);
        let (read, message) = load::<ByScript>(&storage, "layouts", Some(&dir));
        assert_eq!(read, saved);
        assert!(message.is_none());

        let saved_text = storage.get_string("layouts").unwrap().to_owned();
        let text = saved_text.replace("prayers:[", "prayers:5,old:[");
        assert_ne!(text, saved_text);
        storage.set_string("layouts", text.clone());
        let (read, message) = load::<ByScript>(&storage, "layouts", Some(&dir));
        assert!(read.is_empty());
        assert!(message.unwrap().contains("left as they were"));
        let copies: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(copies[0].path()).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn item(id: i32, quantity: i32, stackable: bool) -> Item {
        Item::read(id, quantity, format!("item {id}"), stackable)
    }

    fn prayer(name: &str, prayers: &[&str]) -> Prayer {
        Prayer {
            name: name.into(),
            prayers: prayers.iter().map(|&p| p.to_owned()).collect(),
        }
    }

    fn inventory(name: &str, coins: i32) -> Inventory {
        Inventory {
            name: name.into(),
            slots: vec![Some(item(995, coins, true))],
            pouch: None,
        }
    }

    #[test]
    fn identical_layouts_merge_into_one() {
        let mut by_script = ByScript::default();
        for title in ["Bosses", "Miner"] {
            by_script
                .entry(title.into())
                .or_default()
                .prayer
                .push(prayer("Boost", &["piety"]));
        }
        let (merged, renamed) = merge(&by_script);
        assert_eq!(merged.prayer, [prayer("Boost", &["piety"])]);
        assert!(renamed.is_empty());
    }

    #[test]
    fn different_layouts_of_one_name_are_renamed_after_their_script() {
        let mut by_script = ByScript::default();
        let bosses = by_script.entry("Bosses".into()).or_default();
        bosses.inventory.push(inventory("Main", 5000));
        bosses.prayer.push(prayer("Main", &["piety"]));
        bosses.prayer.push(prayer("Boost", &["rigour"]));
        let miner = by_script.entry("Miner".into()).or_default();
        miner.inventory.push(inventory("Main", 5));
        miner.prayer.push(prayer("Boost", &["rigour"]));
        let (merged, renamed) = merge(&by_script);
        let names = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(
            names(merged.inventory.iter().map(|l| l.name.as_str()).collect()),
            ["Main (Bosses)", "Main (Miner)"]
        );
        assert_eq!(
            names(merged.prayer.iter().map(|l| l.name.as_str()).collect()),
            ["Main (Bosses)", "Boost"]
        );
        assert_eq!(renamed["Bosses"]["Main"], "Main (Bosses)");
        assert_eq!(renamed["Miner"]["Main"], "Main (Miner)");
        assert!(!renamed["Bosses"].contains_key("Boost"));
    }

    #[test]
    fn a_new_name_never_takes_an_existing_one() {
        let mut by_script = ByScript::default();
        let bosses = by_script.entry("Bosses".into()).or_default();
        bosses.prayer.push(prayer("Main", &["piety"]));
        bosses.prayer.push(prayer("Main (Bosses)", &["rigour"]));
        by_script
            .entry("Miner".into())
            .or_default()
            .prayer
            .push(prayer("Main", &[]));
        let (merged, renamed) = merge(&by_script);
        assert_eq!(renamed["Bosses"]["Main"], "Main (Bosses) 2");
        assert_eq!(merged.prayer.len(), 3);
    }

    #[test]
    fn imported_layouts_join_and_a_clash_is_renamed_as_shared() {
        let mut saved = Layouts::default();
        saved.prayer.push(prayer("Same", &["piety"]));
        saved.prayer.push(prayer("Main", &["piety"]));
        let mut incoming = Layouts::default();
        incoming.prayer.push(prayer("Same", &["piety"]));
        incoming.prayer.push(prayer("Main", &["rigour"]));
        incoming.inventory.push(inventory("Main", 5));
        incoming.inventory.push(inventory("New", 5));
        let renamed = import(&mut saved, &incoming);
        assert_eq!(renamed.len(), 1);
        assert_eq!(renamed["Main"], "Main (shared)");
        let names = |list: &[Prayer]| list.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&saved.prayer), ["Same", "Main", "Main (shared)"]);
        assert_eq!(saved.prayer[2].prayers, ["rigour"]);
        let inventories: Vec<&str> = saved.inventory.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(inventories, ["Main (shared)", "New"]);
    }

    #[test]
    fn chosen_layouts_follow_their_new_names() {
        let renamed = HashMap::from([("Main".to_owned(), "Main (Bosses)".to_owned())]);
        let mut values = serde_json::Map::new();
        values.insert("gear".into(), json!("Main"));
        values.insert("food".into(), json!("Other"));
        values.insert("eat_at".into(), json!(50));
        follow_renames(&mut values, &renamed);
        assert_eq!(values["gear"], "Main (Bosses)");
        assert_eq!(values["food"], "Other");
        assert_eq!(values["eat_at"], 50);
    }

    #[test]
    fn per_script_layouts_are_migrated_once_and_left_in_place() {
        let mut storage = crate::storage::Storage::at(None);
        let mut by_script = ByScript::default();
        by_script
            .entry("Bosses".into())
            .or_default()
            .prayer
            .push(prayer("Main", &["piety"]));
        by_script
            .entry("Miner".into())
            .or_default()
            .prayer
            .push(prayer("Main", &[]));
        storage.set(PER_SCRIPT_KEY, &by_script);
        let (layouts, renamed, message) = load_saved(&storage, None);
        assert!(message.is_none());
        assert_eq!(layouts.prayer.len(), 2);
        assert_eq!(renamed.len(), 2);
        storage.set(STORAGE_KEY, &layouts);
        let (again, renamed, _) = load_saved(&storage, None);
        assert_eq!(again, layouts);
        assert!(renamed.is_empty());
        assert_eq!(storage.get::<ByScript>(PER_SCRIPT_KEY), Some(by_script));
    }

    fn dose_family(doses: &[u32]) -> injector::config::ItemFamily {
        injector::config::ItemFamily {
            doses: Some(doses.iter().map(|&dose| (dose, 0)).collect()),
            variants: Vec::new(),
        }
    }

    fn rule(ids: &[i32], slot: Option<usize>) -> injector::form::Required {
        injector::form::Required {
            ids: ids.to_vec(),
            slot,
            min: 0,
            max: 0,
            doses: vec![],
        }
    }

    #[test]
    fn a_read_stack_restocks_below_a_tenth_and_tops_up_to_the_next_hundred() {
        let ranges: Vec<_> = [5000, 1347, 400, 347, 150, 50, 1]
            .into_iter()
            .map(stack_range)
            .collect();
        assert_eq!(
            ranges,
            [
                (500, 5000),
                (100, 1400),
                (40, 400),
                (30, 400),
                (10, 200),
                (10, 200),
                (10, 200)
            ]
        );
        assert_eq!((item(4151, 1, false).min, item(4151, 1, false).max), (1, 1));
        let old = item(995, 1000, true);
        assert_eq!((old.min, old.max), (100, 1000));
        assert!(!old.locked && old.doses.is_none());
        let value = old.to_value();
        assert_eq!(value["min"], 100);
        assert_eq!(value["ids"], json!([995]));
        assert_eq!(value["doses"], Value::Null);
        assert_eq!(
            range_text(&Item {
                min: 0,
                max: 0,
                ..old.clone()
            }),
            "any amount"
        );
        assert_eq!(
            range_text(&Item {
                min: 0,
                max: 50,
                ..old.clone()
            }),
            "up to 50"
        );
        assert_eq!(
            range_text(&Item {
                min: 5,
                max: 50,
                ..old
            }),
            "5 to 50"
        );
    }

    #[test]
    fn required_items_go_in_every_inventory_layout_and_stay_where_moved() {
        let rules = Rules {
            required: vec![rule(&[2434, 139], Some(5)), rule(&[563], None)],
            ..Default::default()
        };
        let known = Known::from([(2434, ("Prayer potion(4)".to_owned(), false))]);
        let mut layout = Inventory::default();
        *layout.slot_mut(5) = Some(item(1, 1, false));
        *layout.slot_mut(9) = Some(item(139, 1, false));
        assert_eq!(rules.fit_inventory(&mut layout, &known), 0);
        let potion = layout.slots[9].as_ref().unwrap();
        assert!(potion.locked);
        assert_eq!((potion.id, potion.ids.as_slice()), (2434, &[139][..]));
        assert_eq!(potion.name, "Prayer potion(4)");
        assert_eq!(layout.slots[0].as_ref().unwrap().id, 563);
        assert_eq!(layout.slots[0].as_ref().unwrap().name, "");
        layout.slots.swap(9, 20);
        assert_eq!(rules.fit_inventory(&mut layout, &known), 0);
        assert!(layout.slots[20].as_ref().unwrap().locked);
        assert!(layout.slots[9].is_none());
        let value = layout.to_value();
        assert_eq!(value["slots"][2]["ids"], json!([2434, 139]));
        assert_eq!(value["slots"][2]["locked"], true);
        assert_eq!(Rules::default().fit_inventory(&mut layout, &known), 0);
        assert!(!layout.slots[20].as_ref().unwrap().locked);
        let mut full = Inventory {
            slots: (0..28).map(|i| Some(item(1000 + i, 1, false))).collect(),
            ..Default::default()
        };
        assert_eq!(rules.fit_inventory(&mut full, &known), 2);
        let saved = Layouts {
            inventory: vec![Inventory {
                name: "Full".into(),
                ..full
            }],
            ..Default::default()
        };
        assert!(Kind::Inventory.unusable(&saved, "Full", &rules).is_some());
        assert_eq!(
            Kind::Inventory.value_of(&saved, "Full", &rules, &known),
            Value::Null
        );
        assert!(
            Kind::Inventory
                .unusable(&saved, "Full", &Rules::default())
                .is_none()
        );
    }

    #[test]
    fn fitting_again_adds_no_more_of_an_item_required_twice() {
        let rules = Rules {
            required: vec![rule(&[28577], None), rule(&[28577], None)],
            ..Default::default()
        };
        let mut layout = Inventory::default();
        for _ in 0..5 {
            assert_eq!(rules.fit_inventory(&mut layout, &Known::new()), 0);
        }
        assert_eq!(layout.slots.iter().flatten().count(), 2);
    }

    #[test]
    fn the_users_items_of_a_required_family_take_its_doses() {
        let rules = Rules {
            required: vec![injector::form::Required {
                doses: vec![4, 3],
                ..rule(&[2434], None)
            }],
            ..Default::default()
        };
        let known = Known::from([(2434, ("Prayer potion(4)".to_owned(), false))]);
        let mut layout = Inventory::default();
        let mut own = Item::read(139, 1, "Prayer potion(3)".into(), false);
        add_families(
            [&mut own],
            &HashMap::from([(139, dose_family(&[1, 2, 3, 4]))]),
        );
        *layout.slot_mut(4) = Some(own);
        assert_eq!(rules.fit_inventory(&mut layout, &known), 0);
        assert_eq!(
            layout.slots[4]
                .as_ref()
                .unwrap()
                .doses
                .as_ref()
                .unwrap()
                .accepted,
            [4, 3]
        );
        let value = layout.to_value();
        assert_eq!(value["slots"][0]["doses"], value["slots"][1]["doses"]);
    }

    #[test]
    fn a_read_keeps_the_required_items_where_the_user_put_them() {
        let mut draft = Inventory::default();
        *draft.slot_mut(12) = Some(Item {
            locked: true,
            ..item(563, 100, true)
        });
        apply_inventory(
            &mut draft,
            Read::Inventory {
                slots: vec![Some(item(1, 1, false))],
                pouch: None,
            },
        );
        assert!(draft.slots[12].as_ref().unwrap().locked);
        assert_eq!(draft.slots[0].as_ref().unwrap().id, 1);
    }

    #[test]
    fn required_equipment_replaces_the_slot() {
        let rules = Rules {
            required: vec![rule(&[1712], Some(2))],
            ..Default::default()
        };
        let mut layout = Equipment::default();
        *layout.slot_mut(2) = EquipmentSlot::Item(item(1725, 1, false));
        rules.fit_equipment(&mut layout, &Known::new());
        assert!(matches!(layout.slot(2), EquipmentSlot::Item(i) if i.id == 1712 && i.locked));
        Rules::default().fit_equipment(&mut layout, &Known::new());
        assert!(matches!(layout.slot(2), EquipmentSlot::Item(i) if i.id == 1712 && !i.locked));
    }

    #[test]
    fn dose_items_take_their_own_dose_and_share_a_setting() {
        let mut items = [
            Item::read(2434, 1, "Prayer potion(4)".into(), false),
            Item::read(139, 1, "Prayer potion(3)".into(), false),
            Item::read(995, 10, "Coins".into(), true),
            Item::read(1712, 1, "Amulet of glory(4)".into(), false),
        ];
        let families = HashMap::from([
            (2434, dose_family(&[1, 2, 3, 4])),
            (139, dose_family(&[1, 2, 3, 4])),
            (1712, dose_family(&[1, 2, 3, 4, 5, 6])),
        ]);
        add_families(items.iter_mut(), &families);
        assert_eq!(items[0].doses.as_ref().unwrap().accepted, [4]);
        assert_eq!(items[1].doses.as_ref().unwrap().accepted, [3]);
        assert!(items[2].doses.is_none());
        let mut doses = Doses {
            all: vec![1, 2, 3, 4],
            accepted: vec![3, 4],
            highest_first: true,
        };
        doses.sort();
        assert_eq!(doses.accepted, [4, 3]);
        share_doses(items.iter_mut(), "Prayer potion", &doses);
        assert_eq!(items[1].doses.as_ref().unwrap().accepted, [4, 3]);
        assert_eq!(items[3].doses.as_ref().unwrap().accepted, [4]);
        assert_eq!(items[0].to_value()["doses"], json!([4, 3]));
        let required = required_item(
            &injector::form::Required {
                doses: vec![3, 4],
                ..rule(&[139], None)
            },
            &Known::new(),
        );
        assert_eq!(required.to_value()["doses"], json!([3, 4]));
        assert!(!required.doses.unwrap().highest_first);
    }

    #[test]
    fn items_of_the_same_name_count_as_the_read_one() {
        let mut items = [
            Item::read(24125, 1, "Crystal halberd".into(), false),
            Item::read(995, 10, "Coins".into(), true),
        ];
        let variants = |ids: Vec<i32>| injector::config::ItemFamily {
            doses: None,
            variants: ids,
        };
        let families = HashMap::from([(24125, variants(vec![23987])), (995, variants(vec![617]))]);
        add_families(items.iter_mut(), &families);
        assert_eq!(items[0].to_value()["ids"], json!([24125, 23987]));
        assert_eq!(items[0].variants, [23987]);
        assert!(items[1].ids.is_empty() && items[1].variants.is_empty());
    }

    #[test]
    fn locked_prayers_and_their_conflicts_are_the_scripts() {
        let rules = Rules {
            locked: vec!["protect_from_melee".into(), "piety".into()],
            ..Default::default()
        };
        for key in [
            "protect_from_melee",
            "smite",
            "redemption",
            "piety",
            "zeal",
            "rigour",
            "steel_skin",
        ] {
            assert!(rules.blocks(key), "{key}");
        }
        assert!(!rules.blocks("rapid_heal"));
        assert!(!rules.blocks("protect_item"));
        let mut layout = Prayer {
            name: "P".into(),
            prayers: vec!["rapid_heal".into(), "rigour".into()],
        };
        rules.fit_prayer(&mut layout);
        assert_eq!(layout.prayers, ["rapid_heal"]);
        let saved = Layouts {
            prayer: vec![layout],
            ..Default::default()
        };
        let value = Kind::Prayer.value_of(&saved, "P", &rules, &Known::new());
        let locked = value["locked"].as_array().unwrap();
        assert!(locked.contains(&json!("smite")) && locked.contains(&json!("augury")));
        assert!(!locked.contains(&json!("rapid_heal")));
    }

    #[test]
    fn equipment_values_list_every_used_slot_with_its_mode() {
        let mut layout = Equipment {
            name: "Melee".into(),
            slots: vec![],
            ..Default::default()
        };
        *layout.slot_mut(3) = EquipmentSlot::Item(item(4151, 1, false));
        *layout.slot_mut(13) = EquipmentSlot::Any;
        let value = layout.to_value();
        let slots = value["slots"].as_array().unwrap();
        assert_eq!(slots.len(), EQUIPMENT_SLOTS.len());
        assert_eq!(slots[0], json!({ "slot": 0, "mode": "empty" }));
        assert_eq!(slots[3]["mode"], "item");
        assert_eq!(slots[3]["id"], 4151);
        assert_eq!(slots[10], json!({ "slot": 13, "mode": "any" }));
        assert_eq!(slots[11], json!({ "slot": 14, "mode": "any" }));
        assert_eq!(value["name"], "Melee");
        assert_eq!(value["spell"], Value::Null);
        layout.spell = Some("ice_barrage".into());
        layout.autocast = true;
        let value = layout.to_value();
        assert_eq!(value["spell"]["name"], "Ice Barrage");
        assert_eq!(value["spell"]["book"], "ancient");
        assert_eq!(value["spell"]["autocast"], true);
        assert_eq!(AUTOCAST_SPELLS.len(), 48);
        assert_eq!(spell_info("fire_surge").map(|s| s.level), Some(95));
    }

    #[test]
    fn item_params_parse_as_the_injector_prints_them() {
        let params: Vec<Option<std::collections::BTreeMap<u32, injector::config::Value>>> =
            serde_json::from_str(r#"[{"295":1},{"295":1,"595":"Empty","1910":1},null]"#).unwrap();
        assert_eq!(params.len(), 3);
        let quiver = params[1].as_ref().unwrap().get(&QUIVER_PARAM);
        assert!(matches!(quiver, Some(injector::config::Value::Int(1))));
    }

    #[test]
    fn a_layout_without_the_secondary_ammo_slot_doesnt_care_about_it() {
        let mut saved = Equipment {
            slots: vec![EquipmentSlot::Empty; SECONDARY_AMMO_SLOT],
            ..Default::default()
        };
        assert_eq!(saved.to_value()["slots"][11]["mode"], "any");
        *saved.slot_mut(0) = EquipmentSlot::Any;
        assert_eq!(saved.slots.len(), EQUIPMENT_SIZE);
        assert_eq!(*saved.slot(SECONDARY_AMMO_SLOT), EquipmentSlot::Any);
        assert_eq!(saved.to_value()["slots"][1]["mode"], "empty");
    }

    #[test]
    fn inventory_values_keep_slot_numbers_and_the_pouch() {
        let mut layout = Inventory::default();
        *layout.slot_mut(2) = Some(item(995, 1000, true));
        *layout.slot_mut(27) = Some(Item {
            name: "Rune pouch".into(),
            ..item(12791, 1, false)
        });
        layout.pouch = Some(vec![item(563, 500, true)]);
        let value = layout.to_value();
        let slots = value["slots"].as_array().unwrap();
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0]["slot"], 2);
        assert_eq!(slots[0]["max"], 1000);
        assert_eq!(slots[1]["slot"], 27);
        assert_eq!(value["pouch"][0]["id"], 563);
        assert!(layout.holds_pouch());
        let plain = Inventory::default();
        assert_eq!(plain.to_value()["pouch"], Value::Null);
        assert!(!plain.holds_pouch());
    }

    #[test]
    fn the_editor_opens_saves_and_tracks_changes() {
        let mut saved = vec![Equipment {
            name: "A".into(),
            slots: vec![],
            ..Default::default()
        }];
        let mut editor: Editor<Equipment> = Editor::default();
        assert!(editor.dirty(&saved));
        editor.open(&saved, Some(0));
        assert!(!editor.dirty(&saved));
        *editor.draft.slot_mut(0) = EquipmentSlot::Any;
        assert!(editor.dirty(&saved));
        editor.open(&saved, Some(5));
        assert_eq!(editor.index, None);
        editor.finish_read(
            Ok(Read::Equipment {
                autocast: false,
                slots: vec![EquipmentSlot::Item(item(1, 1, false))],
            }),
            apply_equipment,
        );
        assert_eq!(editor.draft.slots.len(), EQUIPMENT_SIZE);
        assert!(matches!(editor.draft.slots[0], EquipmentSlot::Item(_)));
        editor.finish_read(Err("gone".into()), apply_equipment);
        assert_eq!(editor.error.as_deref(), Some("gone"));
        saved.push(editor.draft.clone());
        assert_eq!(
            Kind::Equipment.names(&Layouts {
                equipment: saved.clone(),
                inventory: vec![],
                prayer: vec![]
            }),
            ["A", ""]
        );
    }

    #[test]
    fn saving_a_copy_of_another_layout_asks_first() {
        let mut saved = vec![prayer("A", &["piety"]), prayer("B", &["rigour"])];
        let mut editor: Editor<Prayer> = Editor::default();
        editor.open(&saved, None);
        editor.draft = prayer("C", &["piety"]);
        editor.ask_save(&mut saved);
        assert_eq!(editor.same_as.as_deref(), Some("A"));
        assert_eq!(saved.len(), 2);
        editor.answer_same(&mut saved, false);
        assert_eq!(editor.same_as, None);
        assert_eq!(saved.len(), 2);
        editor.ask_save(&mut saved);
        editor.answer_same(&mut saved, true);
        assert_eq!(saved.len(), 3);
        editor.open(&saved, Some(1));
        editor.draft.set_name("D".into());
        editor.ask_save(&mut saved);
        assert_eq!(editor.same_as, None);
        assert_eq!(saved[1].name, "D");
    }

    #[test]
    fn the_editor_follows_its_layout_when_the_list_changes_under_it() {
        let named = |name: &str| Equipment {
            name: name.into(),
            ..Default::default()
        };
        let mut saved = vec![named("A"), named("B"), named("C")];
        let mut editor: Editor<Equipment> = Editor::default();
        editor.open(&saved, Some(2));

        saved.remove(0);
        editor.follow(&saved);
        assert_eq!(editor.index, Some(1));

        saved.remove(1);
        editor.follow(&saved);
        assert_eq!(editor.index, None);
        assert_eq!(editor.draft.name, "C");
        assert!(editor.dirty(&saved));
    }

    #[test]
    fn a_sent_layout_replaces_one_of_its_name_or_is_added() {
        let sent = |name: &str, prayers: &[&str]| Delivery {
            layout: Sent::Prayer(Prayer {
                name: name.into(),
                prayers: prayers.iter().map(|&p| p.to_owned()).collect(),
            }),
        };
        let text = serde_json::to_string(&sent("A", &["piety"])).unwrap();
        let back: Delivery = serde_json::from_str(&text).unwrap();
        assert_eq!(back, sent("A", &["piety"]));
        let mut all = Layouts::default();
        assert!(!store(&mut all, back));
        assert!(!store(&mut all, sent("B", &[])));
        assert!(store(&mut all, sent("A", &["rigour"])));
        let prayers = &all.prayer;
        assert_eq!(prayers.len(), 2);
        assert_eq!(prayers[0].prayers, ["rigour"]);
    }

    #[test]
    fn a_copy_gets_a_name_no_layout_has() {
        let named = |name: &str| Equipment {
            name: name.into(),
            ..Default::default()
        };
        let mut saved = vec![named("X")];
        assert_eq!(copy_name(&saved, "X"), "X copy");
        saved.push(named("X copy"));
        assert_eq!(copy_name(&saved, "X"), "X copy 2");
        saved.push(named("X copy 2"));
        assert_eq!(copy_name(&saved, "X"), "X copy 3");
    }

    #[test]
    fn a_prayer_takes_out_the_ones_it_conflicts_with() {
        let mut layout = Prayer::default();
        layout.toggle("protect_from_melee");
        layout.toggle("steel_skin");
        layout.toggle("ultimate_strength");
        layout.toggle("rapid_heal");
        assert_eq!(
            layout.prayers,
            [
                "rapid_heal",
                "steel_skin",
                "ultimate_strength",
                "protect_from_melee"
            ]
        );
        layout.toggle("smite");
        layout.toggle("piety");
        assert_eq!(layout.prayers, ["rapid_heal", "smite", "piety"]);
        layout.toggle("piety");
        assert_eq!(layout.prayers, ["rapid_heal", "smite"]);
        assert_eq!(layout.to_value()["prayers"][1], "smite");
        assert_eq!(PRAYERS.len(), 32);
        let mut bits: Vec<u32> = PRAYERS
            .iter()
            .filter(|p| p.replaces.is_none())
            .map(|p| p.quick_bit)
            .collect();
        bits.sort_unstable();
        assert_eq!(bits, (0..29).collect::<Vec<u32>>());
        assert_eq!(
            prayer_info("zeal").unwrap().quick_bit,
            prayer_info("piety").unwrap().quick_bit
        );
        layout.toggle("piety");
        layout.toggle("zeal");
        assert_eq!(layout.prayers, ["rapid_heal", "smite", "zeal"]);
    }

    #[test]
    fn container_items_carry_names_and_stackability() {
        let container = vec![
            injector::Item {
                slot: 0,
                id: 995,
                quantity: 5,
            },
            injector::Item {
                slot: 1,
                id: -1,
                quantity: 0,
            },
        ];
        let names = HashMap::from([(995, "Coins".to_owned())]);
        let stackable = HashMap::from([(995, true)]);
        let items = items_of(&container, &names, &stackable);
        assert_eq!(items[0].as_ref().unwrap().name, "Coins");
        assert!(items[0].as_ref().unwrap().stackable);
        assert!(items[1].is_none());
        assert!(item(12791, 1, false).to_value()["stackable"] == false);
        assert!(
            Item {
                name: "Divine rune pouch".into(),
                ..item(1, 1, false)
            }
            .is_rune_pouch()
        );
    }
}
