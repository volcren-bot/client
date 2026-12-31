use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    LampSkill,
    JewelleryBox,
    Altar,
    FairyRing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Group {
    House,
    Transports,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    Pin(String),
    Pick(Field, String),
    Toggle(Group, String, bool),
    ReadHouse,
    Worlds(Vec<i32>, bool),
    Travel(TravelChange),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TravelChange {
    Update,
    RollBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered {
    pub number: u64,
    pub account: String,
    pub change: Change,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub session: u64,
    pub account: Option<String>,
    pub open: bool,
    pub changes: Vec<Numbered>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pick {
    pub options: Vec<Choice>,
    pub picked: usize,
}

impl Pick {
    pub fn new<'a>(options: impl IntoIterator<Item = (&'a str, &'a str)>, picked: &str) -> Self {
        let options: Vec<Choice> = options
            .into_iter()
            .map(|(id, label)| Choice {
                id: id.to_owned(),
                label: label.to_owned(),
            })
            .collect();
        let mut pick = Self { options, picked: 0 };
        pick.pick(picked);
        pick
    }

    fn pick(&mut self, id: &str) {
        if let Some(found) = self.options.iter().position(|option| option.id == id) {
            self.picked = found;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toggle {
    pub id: String,
    pub label: String,
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorldKind {
    Normal,
    TotalLevel,
    Dangerous,
    GameMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub label: String,
    pub flag: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldRow {
    pub id: i32,
    pub region: u8,
    pub star: i32,
    pub members: bool,
    pub kind: WorldKind,
    pub activity: String,
    pub total_level: i32,
    pub on: bool,
    pub barred: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    pub member: Option<bool>,
    pub total_level: Option<i32>,
}

impl Limits {
    pub fn new(
        membership_days: Option<i32>,
        on_members_world: bool,
        total_level: Option<i32>,
    ) -> Self {
        Self {
            member: membership_days.map(|days| days > 0 || on_members_world),
            total_level,
        }
    }

    pub fn bar(self, world: &mut WorldRow) {
        world.barred = (world.members && self.member == Some(false))
            || self
                .total_level
                .is_some_and(|level| level < world.total_level);
        world.on &= !world.barred;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub text: String,
    pub problem: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Travel {
    pub version: String,
    pub message: String,
    pub busy: bool,
    pub can_roll_back: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub session: u64,
    pub answered: u64,
    pub account: String,
    pub hash: String,
    pub problem: Option<String>,
    pub locked: bool,
    pub pin_ready: bool,
    pub pin_saved: bool,
    pub lamp_skill: Pick,
    pub jewellery_box: Pick,
    pub altar: Pick,
    pub house: Vec<Toggle>,
    pub house_note: Option<Note>,
    pub fairy_ring: Pick,
    pub transports: Vec<Toggle>,
    pub regions: Vec<Region>,
    pub worlds: Vec<WorldRow>,
    pub travel: Travel,
}

impl Page {
    pub fn bar_worlds(&mut self, limits: Limits) {
        for world in &mut self.worlds {
            limits.bar(world);
        }
    }

    pub fn preview(&mut self, change: &Change) {
        match change {
            Change::Pin(pin) => self.pin_saved = !pin.is_empty(),
            Change::Pick(field, id) => match field {
                Field::LampSkill => &mut self.lamp_skill,
                Field::JewelleryBox => &mut self.jewellery_box,
                Field::Altar => &mut self.altar,
                Field::FairyRing => &mut self.fairy_ring,
            }
            .pick(id),
            Change::Toggle(group, id, on) => {
                let toggles = match group {
                    Group::House => &mut self.house,
                    Group::Transports => &mut self.transports,
                };
                if let Some(toggle) = toggles.iter_mut().find(|toggle| toggle.id == *id) {
                    toggle.on = *on;
                }
            }
            Change::Worlds(ids, on) => {
                for world in &mut self.worlds {
                    if ids.contains(&world.id) {
                        world.on = *on;
                    }
                }
            }
            Change::Travel(_) => self.travel.busy = true,
            Change::ReadHouse => {
                self.house_note = Some(Note {
                    text: "Reading the house...".into(),
                    problem: false,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worlds_the_account_cannot_use_are_off() {
        let world = |id, members, total_level| WorldRow {
            id,
            region: 0,
            star: 0,
            members,
            kind: WorldKind::Normal,
            activity: String::new(),
            total_level,
            on: true,
            barred: false,
        };
        let on = |member, total_level| {
            let mut page = Page {
                worlds: vec![
                    world(1, false, 0),
                    world(2, true, 0),
                    world(3, false, 500),
                    world(4, true, 1500),
                ],
                ..Page::default()
            };
            page.bar_worlds(Limits {
                member,
                total_level,
            });
            assert!(page.worlds.iter().all(|world| world.on != world.barred));
            let on = page.worlds.into_iter().filter(|world| world.on);
            on.map(|world| world.id).collect::<Vec<_>>()
        };
        assert_eq!(on(Some(false), Some(275)), [1]);
        assert_eq!(on(Some(false), Some(500)), [1, 3]);
        assert_eq!(on(Some(true), Some(1499)), [1, 2, 3]);
        assert_eq!(on(Some(true), Some(1500)), [1, 2, 3, 4]);
        assert_eq!(on(None, None), [1, 2, 3, 4]);
    }

    #[test]
    fn a_change_shows_before_it_is_answered() {
        let mut page = Page {
            lamp_skill: Pick::new([("Magic", "Magic"), ("Slayer", "Slayer")], "Magic"),
            transports: vec![Toggle {
                id: "items".into(),
                label: "Teleport items".into(),
                on: true,
            }],
            ..Page::default()
        };
        page.preview(&Change::Pin("1234".into()));
        page.preview(&Change::Pick(Field::LampSkill, "Slayer".into()));
        page.preview(&Change::Pick(Field::LampSkill, "Unknown".into()));
        page.preview(&Change::Toggle(Group::Transports, "items".into(), false));
        assert!(page.pin_saved && !page.transports[0].on);
        assert_eq!(page.lamp_skill.picked, 1);
        page.preview(&Change::Pin(String::new()));
        assert!(!page.pin_saved);
    }
}
