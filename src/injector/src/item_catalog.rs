use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
};

use crate::config::{ObjDef, condition_of, dose_of};

const CONDITIONS: [u32; 5] = [0, 25, 50, 75, 100];
const STATES: [&str; 8] = [
    "(uncharged)",
    "(empty)",
    "(inactive)",
    "(inert)",
    "(broken)",
    "(full)",
    OPENED.1,
    "(u)",
];
const RENAMED: [(&str, &str); 3] = [
    ("Uncharged toxic trident", "Trident of the Swamp"),
    ("Uncharged trident", "Trident of the Seas"),
    ("Toxic staff (uncharged)", "Toxic staff of the dead"),
];
const OPENED: (&str, &str) = ("Open ", "(open)");
const IMBUED_UNCHARGED: (&str, &str) = ("(au)", "(a)");

type Family<'a> = BTreeMap<u32, Vec<(i32, &'a ObjDef)>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unit {
    Item(i32),
    Dose(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doses {
    pub per_item: i64,
    pub drinkable: bool,
    pub empty: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Makeup {
    Nothing,
    Item(i32),
    Doses {
        full: i32,
        doses: i64,
        empty: Option<i32>,
    },
}

#[derive(Default)]
pub struct Catalog {
    makeup: HashMap<i32, Makeup>,
    doses: HashMap<i32, Doses>,
    names: HashMap<i32, String>,
}

fn is_opened(name: &str) -> bool {
    name.starts_with(OPENED.0) || name.ends_with(OPENED.1)
}

fn same_thing(name: &str) -> Option<String> {
    if let Some(rest) = name.strip_prefix(OPENED.0) {
        let mut letters = rest.chars();
        let first = letters.next()?;
        return Some(first.to_uppercase().chain(letters).collect());
    }
    for (from, to) in RENAMED {
        if let Some(rest) = name.strip_prefix(from) {
            return Some(format!("{to}{rest}"));
        }
    }
    if let Some(base) = name.strip_suffix(IMBUED_UNCHARGED.0) {
        return Some(format!("{base}{}", IMBUED_UNCHARGED.1));
    }
    if let Some(base) = STATES.iter().find_map(|state| name.strip_suffix(state)) {
        return Some(base.trim_end().to_owned());
    }
    condition_of(name)
        .filter(|(_, condition)| CONDITIONS.contains(condition))
        .map(|(base, _)| base.to_owned())
}

impl Catalog {
    pub fn new(defs: &BTreeMap<i32, ObjDef>) -> Self {
        let real: Vec<(i32, &str, &ObjDef)> = defs
            .iter()
            .filter(|(_, def)| !def.copy)
            .filter_map(|(&id, def)| {
                let name = def.name.as_deref()?;
                (!name.is_empty() && name != "null").then_some((id, name, def))
            })
            .collect();
        let mut by_name: HashMap<&str, Vec<(i32, &ObjDef)>> = HashMap::new();
        for &(id, name, def) in &real {
            by_name.entry(name).or_default().push((id, def));
        }
        let worn = |name: &str| {
            by_name
                .get(name)
                .is_some_and(|items| items.iter().any(|(_, def)| def.wearable))
        };
        let root = |name: &str, def: &ObjDef| {
            let mut name = name.to_owned();
            while let Some(base) = same_thing(&name) {
                let exists = if is_opened(&name) {
                    by_name.contains_key(base.as_str())
                } else {
                    worn(&base) && (def.wearable || condition_of(&name).is_some())
                };
                if !exists {
                    break;
                }
                name = base;
            }
            name
        };

        let mut families: HashMap<&str, Family> = HashMap::new();
        for &(id, name, def) in &real {
            if let Some((base, dose)) = dose_of(name) {
                families
                    .entry(base.trim_end())
                    .or_default()
                    .entry(dose)
                    .or_default()
                    .push((id, def));
            }
        }
        families.retain(|_, doses| {
            let most = doses.keys().next_back().copied().unwrap_or(0);
            most > 1 && (1..=most).all(|dose| doses.contains_key(&dose))
        });

        let mut catalog = Self::default();
        let mut variants: HashMap<String, Vec<(i32, &str, &ObjDef)>> = HashMap::new();
        for &(id, name, def) in &real {
            catalog.names.insert(id, name.to_owned());
            let dosed =
                dose_of(name).is_some_and(|(base, _)| families.contains_key(base.trim_end()));
            if dosed {
                continue;
            }
            let root = root(name, def);
            if def.wearable || !def.tradeable || root != name {
                variants.entry(root).or_default().push((id, name, def));
            }
        }
        for (root, items) in &variants {
            let Some(&(shown, ..)) = items
                .iter()
                .min_by_key(|(id, name, def)| (Reverse(def.tradeable), name != root, *id))
            else {
                continue;
            };
            for (id, ..) in items {
                catalog.makeup.insert(*id, Makeup::Item(shown));
            }
        }
        let preferred = |items: &[(i32, &ObjDef)]| {
            items
                .iter()
                .min_by_key(|(id, def)| (Reverse(def.tradeable), *id))
                .map(|&(id, _)| id)
        };
        for (base, doses) in &families {
            let Some((&most, top)) = doses.iter().next_back() else {
                continue;
            };
            let Some(full) = preferred(top) else {
                continue;
            };
            let empty =
                by_name
                    .get(base)
                    .and_then(|items| preferred(items))
                    .map(|id| match catalog.makeup.get(&id) {
                        Some(Makeup::Item(shown)) => *shown,
                        _ => id,
                    });
            catalog.doses.insert(
                full,
                Doses {
                    per_item: i64::from(most),
                    drinkable: top.iter().any(|(_, def)| def.drinkable),
                    empty,
                },
            );
            for (&dose, items) in doses {
                for &(id, _) in items {
                    let makeup = Makeup::Doses {
                        full,
                        doses: i64::from(dose),
                        empty,
                    };
                    catalog.makeup.insert(id, makeup);
                }
            }
        }
        for (&id, def) in defs.iter().filter(|(_, def)| def.copy) {
            let makeup = match def.named_after.map(i32::from) {
                Some(real) if !def.placeholder => catalog.makeup_of(real),
                _ => Makeup::Nothing,
            };
            catalog.makeup.insert(id, makeup);
        }
        catalog
    }

    fn makeup_of(&self, id: i32) -> Makeup {
        self.makeup.get(&id).copied().unwrap_or(Makeup::Item(id))
    }

    pub fn add(&self, bag: &mut Bag, id: i32, quantity: i64) {
        if id < 0 || quantity == 0 {
            return;
        }
        match self.makeup_of(id) {
            Makeup::Nothing => {}
            Makeup::Item(id) => bag.add(Unit::Item(id), quantity),
            Makeup::Doses { full, doses, empty } => {
                bag.add(Unit::Dose(full), doses * quantity);
                if let Some(empty) = empty {
                    bag.add(Unit::Item(empty), quantity);
                }
            }
        }
    }

    pub fn bag(&self, items: impl IntoIterator<Item = (i32, i64)>) -> Bag {
        let mut bag = Bag::default();
        for (id, quantity) in items {
            self.add(&mut bag, id, quantity);
        }
        bag
    }

    pub fn doses(&self, full: i32) -> Option<&Doses> {
        self.doses.get(&full)
    }

    pub fn name(&self, id: i32) -> &str {
        self.names.get(&id).map_or("?", String::as_str)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bag(BTreeMap<Unit, i64>);

impl Bag {
    pub fn add(&mut self, unit: Unit, quantity: i64) {
        let held = self.0.entry(unit).or_default();
        *held += quantity;
        if *held == 0 {
            self.0.remove(&unit);
        }
    }

    pub fn plus(mut self, other: &Self) -> Self {
        self.extend(other);
        self
    }

    pub fn minus(mut self, other: &Self) -> Self {
        for (&unit, &quantity) in &other.0 {
            self.add(unit, -quantity);
        }
        self
    }

    pub fn extend(&mut self, other: &Self) {
        for (&unit, &quantity) in &other.0 {
            self.add(unit, quantity);
        }
    }

    pub fn get(&self, unit: Unit) -> i64 {
        self.0.get(&unit).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Unit, i64)> {
        self.0.iter().map(|(&unit, &quantity)| (unit, quantity))
    }

    pub fn gains(&self) -> Self {
        Self(self.iter().filter(|&(_, quantity)| quantity > 0).collect())
    }

    pub fn losses(&self) -> Self {
        Self(
            self.iter()
                .filter(|&(_, quantity)| quantity < 0)
                .map(|(unit, quantity)| (unit, -quantity))
                .collect(),
        )
    }

    pub fn take(&mut self, wanted: &Self) {
        for (unit, quantity) in self.at_most(wanted).iter() {
            self.add(unit, -quantity);
        }
    }

    pub fn at_most(&self, other: &Self) -> Self {
        Self(
            self.iter()
                .map(|(unit, quantity)| (unit, quantity.min(other.get(unit))))
                .filter(|&(_, quantity)| quantity > 0)
                .collect(),
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const NAMED: [(i32, &str, &str); 37] = [
        (995, "Coins", "s"),
        (385, "Shark", "t"),
        (229, "Vial", "t"),
        (2434, "Prayer potion(4)", "td"),
        (139, "Prayer potion(3)", "td"),
        (141, "Prayer potion(2)", "td"),
        (143, "Prayer potion(1)", "td"),
        (20393, "Prayer potion(1)", "d"),
        (2552, "Ring of dueling(2)", "tw"),
        (2566, "Ring of dueling(1)", "w"),
        (1704, "Amulet of glory", "tw"),
        (1706, "Amulet of glory(1)", "w"),
        (1708, "Amulet of glory(2)", "tw"),
        (22325, "Scythe of Vitur", "w"),
        (22486, "Scythe of Vitur (uncharged)", "tw"),
        (11905, "Trident of the Seas (full)", "tw"),
        (11907, "Trident of the Seas", "w"),
        (11908, "Uncharged trident", "tw"),
        (4708, "Ahrim's hood", "tw"),
        (4856, "Ahrim's hood 100", "w"),
        (4860, "Ahrim's hood 0", ""),
        (839, "Longbow", "tw"),
        (48, "Longbow (u)", "t"),
        (5070, "Bird nest", ""),
        (5074, "Bird nest", ""),
        (5075, "Bird nest", "t"),
        (13226, "Herb sack", ""),
        (24478, "Open herb sack", ""),
        (27665, "Accursed sceptre (a)", "w"),
        (27679, "Accursed sceptre (au)", "tw"),
        (20855, "Pysk fish (0)", ""),
        (561, "Nature rune", "ts"),
        (6705, "Potato with cheese", "t"),
        (4151, "Abyssal whip", "tw"),
        (892, "Rune arrow", "tsw"),
        (453, "Coal", "t"),
        (526, "Bones", "t"),
    ];

    pub(crate) const NOTED_POTION: i32 = 2435;
    pub(crate) const SHARK_PLACEHOLDER: i32 = 14000;

    pub(crate) fn catalog() -> Catalog {
        let mut defs: BTreeMap<i32, ObjDef> = NAMED
            .iter()
            .map(|&(id, name, flags)| {
                let def = ObjDef {
                    name: Some(name.into()),
                    stackable: flags.contains('s'),
                    tradeable: flags.contains('t'),
                    wearable: flags.contains('w'),
                    drinkable: flags.contains('d'),
                    ..Default::default()
                };
                (id, def)
            })
            .collect();
        defs.insert(
            NOTED_POTION,
            ObjDef {
                copy: true,
                stackable: true,
                named_after: Some(2434),
                ..Default::default()
            },
        );
        defs.insert(
            SHARK_PLACEHOLDER,
            ObjDef {
                copy: true,
                placeholder: true,
                named_after: Some(385),
                ..Default::default()
            },
        );
        Catalog::new(&defs)
    }

    fn units(id: i32) -> Vec<(Unit, i64)> {
        catalog().bag([(id, 1)]).iter().collect()
    }

    #[test]
    fn potions_count_in_doses_noted_or_not() {
        for (id, doses) in [(2434, 4), (139, 3), (143, 1), (20393, 1), (NOTED_POTION, 4)] {
            assert_eq!(units(id), [(Unit::Dose(2434), doses)], "item {id}");
        }
        let catalog = catalog();
        let doses = catalog.doses(2434).unwrap();
        assert_eq!(
            (doses.per_item, doses.drinkable, doses.empty),
            (4, true, None)
        );
    }

    #[test]
    fn jewellery_that_keeps_its_empty_item_counts_both() {
        assert_eq!(units(2552), [(Unit::Dose(2552), 2)]);
        assert_eq!(units(1704), [(Unit::Item(1704), 1)]);
        assert_eq!(units(1708), [(Unit::Item(1704), 1), (Unit::Dose(1708), 2)]);
    }

    #[test]
    fn charged_worn_and_damaged_gear_is_the_item_that_trades() {
        for (id, shown) in [
            (22325, 22486),
            (22486, 22486),
            (11907, 11905),
            (11908, 11905),
            (4856, 4708),
            (4860, 4708),
            (27665, 27679),
        ] {
            assert_eq!(units(id), [(Unit::Item(shown), 1)], "item {id}");
        }
    }

    #[test]
    fn different_things_stay_apart() {
        assert_eq!(units(48), [(Unit::Item(48), 1)], "an unstrung bow");
        assert_eq!(units(839), [(Unit::Item(839), 1)]);
        assert_eq!(
            units(5074),
            [(Unit::Item(5070), 1)],
            "nests with something in"
        );
        assert_eq!(units(5075), [(Unit::Item(5075), 1)], "an empty nest");
        assert_eq!(units(20855), [(Unit::Item(20855), 1)], "a tier, not a dose");
        assert_eq!(units(24478), [(Unit::Item(13226), 1)], "an opened sack");
        assert_eq!(units(99999), [(Unit::Item(99999), 1)], "an unknown item");
    }

    #[test]
    fn placeholders_and_empty_slots_are_nothing() {
        assert!(units(SHARK_PLACEHOLDER).is_empty());
        assert!(catalog().bag([(-1, 1), (385, 0)]).is_empty());
    }
}
