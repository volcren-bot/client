use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

use decode::{
    GameState,
    account::{Limits, Region, WorldKind, WorldRow},
    world_select::{World, WorldSelect},
};
use serde::Serialize;

pub const LONGITUDES: i32 = 4992;
const US_WEST: i32 = -73;

const MEMBERS: u32 = 0x1;
const PVP: u32 = 0x4;
const SPEEDRUNNING: u32 = 0x100;
const HARDCORE: u32 = 0x800;
const DEADMAN: u32 = 0x2000_0000;
const TOTAL_LEVEL: u32 = 0x80;
const DANGEROUS: u32 = PVP | 0x20 | 0x40 | 0x400;
const GAME_MODES: u32 = SPEEDRUNNING
    | HARDCORE
    | 0x4000
    | 0x1_0000
    | 0x200_0000
    | 0x400_0000
    | 0x800_0000
    | DEADMAN
    | 0x4000_0000;
const DANGEROUS_ACTIVITIES: [&str; 3] = ["pvp", "wilderness", "clan wars"];

const FREE_STAR: i32 = 1130;
const STARS: [(u32, i32); 5] = [
    (DEADMAN, 1238),
    (PVP, 1237),
    (SPEEDRUNNING, 4350),
    (HARDCORE, 4931),
    (MEMBERS, 1131),
];

const WEST: usize = 0;
const EAST: usize = 1;
const OTHER: usize = 9;
const REGIONS: [(&str, i32); 10] = [
    ("US West", 4936),
    ("US East", 4937),
    ("UK", 1135),
    ("Germany", 1140),
    ("Australia", 1137),
    ("Brazil", 4938),
    ("Japan", 8351),
    ("Singapore", 8352),
    ("South Africa", 8354),
    ("Other", 1132),
];

pub fn regions() -> Vec<Region> {
    REGIONS
        .iter()
        .map(|&(label, flag)| Region {
            label: label.to_owned(),
            flag,
        })
        .collect()
}

fn region(world: &World, longitude: Option<i32>) -> usize {
    match world.location {
        0 if longitude == Some(US_WEST) => WEST,
        0 => EAST,
        1 => 2,
        7 => 3,
        3 => 4,
        8 => 5,
        9 => 6,
        10 => 7,
        12 => 8,
        _ => OTHER,
    }
}

fn star(types: u32) -> i32 {
    STARS
        .iter()
        .find(|(flag, _)| types & flag != 0)
        .map_or(FREE_STAR, |&(_, star)| star)
}

fn total_level(world: &World) -> i32 {
    if world.types & TOTAL_LEVEL == 0 {
        return 0;
    }
    let digits = world.activity.split_whitespace().next();
    digits.and_then(|level| level.parse().ok()).unwrap_or(0)
}

fn kind(world: &World) -> WorldKind {
    let activity = world.activity.to_lowercase();
    if world.types & GAME_MODES != 0 {
        WorldKind::GameMode
    } else if world.types & DANGEROUS != 0
        || DANGEROUS_ACTIVITIES
            .iter()
            .any(|dangerous| activity.contains(dangerous))
    {
        WorldKind::Dangerous
    } else if world.types & TOTAL_LEVEL != 0 {
        WorldKind::TotalLevel
    } else {
        WorldKind::Normal
    }
}

pub fn rows(worlds: Vec<World>, longitude: impl Fn(i32) -> Option<i32>) -> Vec<WorldRow> {
    let mut rows: Vec<WorldRow> = worlds
        .into_iter()
        .map(|world| {
            let kind = kind(&world);
            WorldRow {
                id: world.id,
                region: region(&world, longitude(world.id)) as u8,
                star: star(world.types),
                members: world.types & MEMBERS != 0,
                kind,
                total_level: total_level(&world),
                on: kind == WorldKind::Normal,
                barred: false,
                activity: world.activity,
            }
        })
        .collect();
    rows.sort_by_key(|row| row.id);
    rows
}

pub fn choose(rows: &mut [WorldRow], saved: &BTreeMap<i32, bool>) {
    for row in rows {
        row.on = saved.get(&row.id).copied().unwrap_or(row.on);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choices {
    pub on: Vec<i32>,
    pub played: bool,
}

#[derive(Clone)]
struct Played {
    account: String,
    limits: Option<Limits>,
}

static PLAYED: Mutex<BTreeMap<u32, Played>> = Mutex::new(BTreeMap::new());

pub fn played(pid: u32, account: &str) {
    let mut played = PLAYED.lock().unwrap_or_else(PoisonError::into_inner);
    if played.get(&pid).is_none_or(|last| last.account != account) {
        let account = account.to_owned();
        played.insert(
            pid,
            Played {
                account,
                limits: None,
            },
        );
    }
}

fn on_members_world(select: &WorldSelect) -> bool {
    let mut worlds = select.worlds.iter();
    worlds.any(|world| world.id == select.current && world.types & MEMBERS != 0)
}

fn guess(select: &WorldSelect) -> Limits {
    Limits {
        member: Some(on_members_world(select)),
        total_level: Some(0),
    }
}

fn usable(select: WorldSelect, saved: &BTreeMap<i32, bool>, limits: Limits) -> Vec<i32> {
    let mut rows = rows(select.worlds, |_| None);
    choose(&mut rows, saved);
    rows.iter_mut().for_each(|row| limits.bar(row));
    let on = rows.into_iter().filter(|row| row.on);
    on.map(|row| row.id).collect()
}

pub fn choices(
    pid: u32,
    select: WorldSelect,
    state: GameState,
    membership_days: Option<i32>,
    launched_as: impl Fn() -> Option<String>,
    saved: impl Fn(&str) -> Result<BTreeMap<i32, bool>, String>,
) -> Result<Option<Choices>, String> {
    if select.worlds.is_empty() {
        return Ok(None);
    }
    let mut played = PLAYED.lock().unwrap_or_else(PoisonError::into_inner);
    if let (Some(account), Some(skills)) = (&state.account_name, &state.skills) {
        let total = skills.iter().map(|skill| skill.real_level).sum();
        let limits = Limits::new(membership_days, on_members_world(&select), Some(total));
        played.insert(
            pid,
            Played {
                account: account.clone(),
                limits: Some(limits),
            },
        );
    }
    let last = played.get(&pid);
    let limits = last
        .and_then(|last| last.limits)
        .unwrap_or_else(|| guess(&select));
    let Some(account) = last.map(|last| last.account.clone()).or_else(launched_as) else {
        return Ok(None);
    };
    Ok(Some(Choices {
        on: usable(select, &saved(&account)?, limits),
        played: last.is_some(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(id: i32, types: u32, location: i32, activity: &str) -> World {
        World {
            id,
            types,
            players: 100,
            location,
            activity: activity.into(),
        }
    }

    #[test]
    fn only_ordinary_worlds_start_on() {
        let on = |types, activity| rows(vec![world(301, types, 0, activity)], |_| None)[0].on;
        for (types, activity) in [
            (0x0, "Trade - Free"),
            (0x1, "-"),
            (0x1000_0001, "Castle Wars 1"),
        ] {
            assert!(on(types, activity), "{activity}");
        }
        for (types, activity) in [
            (0x81, "2000 skill total"),
            (0x5, "PvP World"),
            (0x401, "High Risk World"),
            (0x1000_0021, "Bounty Hunter World"),
            (0x1000_0041, "PvP Arena (UK)"),
            (0x0, "Wilderness PK - Free"),
            (0x101, "Speedrunning World"),
            (0x801, "Hardcore World"),
            (0x4001, "LMS Competitive"),
            (0x800_0001, "Fresh Start"),
            (0x2000_0001, "Deadman - Permanent"),
        ] {
            assert!(!on(types, activity), "{activity}");
        }
    }

    #[test]
    fn scripts_get_the_worlds_that_are_on_and_usable() {
        let select = |current| WorldSelect {
            open: false,
            current,
            worlds: vec![
                world(301, 0, 0, "-"),
                world(302, 1, 1, "-"),
                world(303, 1, 7, "-"),
                world(308, 0, 1, "Wilderness PK - Free"),
                world(349, 0x81, 0, "2000 skill total"),
            ],
            panel: None,
        };
        let saved = BTreeMap::from([(303, false), (308, true), (349, true)]);
        let member = |level| Limits::new(Some(5), false, Some(level));
        assert_eq!(
            usable(select(301), &saved, member(2100)),
            [301, 302, 308, 349]
        );
        assert_eq!(usable(select(301), &saved, member(1999)), [301, 302, 308]);
        let free = Limits::new(Some(0), false, Some(2100));
        assert_eq!(usable(select(301), &saved, free), [301, 308]);
        for (current, expected) in [(301, vec![301, 308]), (302, vec![301, 302, 308])] {
            let select = select(current);
            let limits = guess(&select);
            assert_eq!(usable(select, &saved, limits), expected);
        }
        assert_eq!(
            usable(select(302), &BTreeMap::new(), member(2100)),
            [301, 302, 303]
        );
    }

    #[test]
    fn the_login_screen_uses_the_last_account_or_the_launchers() {
        let select = || WorldSelect {
            open: false,
            current: 301,
            worlds: vec![
                world(301, 0, 0, "-"),
                world(302, 1, 1, "-"),
                world(303, 0, 1, "-"),
            ],
            panel: None,
        };
        let out = GameState::default;
        let saved = |account: &str| {
            let off = BTreeMap::from([(303, false)]);
            (account == "mine")
                .then_some(off)
                .ok_or("unreadable".into())
        };
        let on = |pid, launched: Option<&str>| {
            let launched = launched.map(str::to_owned);
            choices(pid, select(), out(), None, || launched.clone(), saved).unwrap()
        };
        assert_eq!(on(1, None), None);
        let guessed = on(1, Some("mine")).unwrap();
        assert_eq!((guessed.on, guessed.played), (vec![301], false));

        let playing = GameState {
            account_name: Some("mine".into()),
            skills: Some(Vec::new()),
            ..out()
        };
        let member = choices(1, select(), playing, Some(9), || None, saved)
            .unwrap()
            .unwrap();
        assert_eq!((member.on, member.played), (vec![301, 302], true));
        let after = on(1, None).unwrap();
        assert_eq!((after.on, after.played), (vec![301, 302], true));
        assert_eq!(on(2, None), None);
        let broken = choices(2, select(), out(), None, || Some("other".into()), saved);
        assert!(broken.is_err());
    }

    #[test]
    fn a_total_level_world_carries_its_level() {
        let level = |types, activity| total_level(&world(301, types, 0, activity));
        assert_eq!(level(0x81, "1500 skill total"), 1500);
        assert_eq!(level(0x1, "1500 skill total"), 0);
        assert_eq!(level(0x81, "-"), 0);
    }

    #[test]
    fn worlds_have_the_star_of_the_games_switcher() {
        for (types, expected) in [
            (0x0, 1130),
            (0x80, 1130),
            (0x1, 1131),
            (0x401, 1131),
            (0x1000_0021, 1131),
            (0x4, 1237),
            (0x405, 1237),
            (0x101, 4350),
            (0x800, 4931),
            (0x2000_0001, 1238),
        ] {
            assert_eq!(star(types), expected, "{types:#x}");
        }
    }

    #[test]
    fn worlds_are_sorted_and_the_us_is_split_in_two() {
        let worlds = vec![
            world(306, 1, 0, "-"),
            world(303, 1, 7, "-"),
            world(301, 0, 0, "-"),
            world(999, 0, 77, "-"),
        ];
        let regions = regions();
        let found: Vec<(i32, String)> = rows(worlds, |id| (id == 306).then_some(US_WEST))
            .into_iter()
            .map(|row| (row.id, regions[row.region as usize].label.clone()))
            .collect();
        let expected = [
            (301, "US East"),
            (303, "Germany"),
            (306, "US West"),
            (999, "Other"),
        ];
        assert_eq!(found, expected.map(|(id, label)| (id, label.to_owned())));
    }
}
