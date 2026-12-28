use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use decode::{plugins::Cell, run_loot::Report};

use super::{
    super::saved::{Saved, Stored},
    controls::{Face, Font, Label, Tabs},
    format::{compact, duration, grouped, short, shortened},
    game::{later, Ask, Game},
    panel::{Amount, IconButton, Panel, Slot},
    run_loot::{self, Row},
    script::{op, Code},
    strip::{now_ms, unchanged},
    typing, Picture, Plugin,
};

const SLOT: i32 = 1;
const RECORDED_SCRIPTS: std::ops::RangeInclusive<i32> = 7191..=7198;
const ROWS_PER_ASK: usize = 100;
const ENTRIES: std::ops::RangeInclusive<i32> = 10..=200;
const OPEN_AT_FIRST: usize = 10;
const SETTLE_MS: u64 = 700;
const WORK_GAP: u32 = 6;
const WORK_TIME: Duration = Duration::from_millis(4);
const LONGEST_ITEM: usize = 40;

const SOURCE_COUNT: i32 = 7601;
const SOURCE_NAME: i32 = 7602;
const SOURCE_KILLS: i32 = 7604;
const QUERY: i32 = 7605;
const QUERIED: i32 = 7606;
const MOST_KILLS: i32 = 7608;
const LOOT_COUNT: i32 = 7609;
const KILL_LOOT_COUNT: i32 = 7610;
const LOOT: i32 = 7611;
const KILL_LOOT: i32 = 7612;
const CLEAR: i32 = 7613;
const REMOVE_SOURCE: i32 = 7614;
const REMOVE_KILL: i32 = 7615;
const IGNORED_ITEMS: [i32; 2] = [7619, 7620];
const IGNORE_ITEM: [i32; 2] = [7617, 7616];
const IGNORED_SOURCES: [i32; 2] = [7625, 7626];
const IGNORE_SOURCE: [i32; 2] = [7623, 7622];
const KILL_SOURCE: i32 = 7630;
const ITEM_NAME: i32 = 4200;
const FIND_ITEMS: i32 = 4210;
const NEXT_ITEM: i32 = 4211;
const LIST_ENTRY: i32 = 7406;
const LIST_SIZE: i32 = 7407;

const OWN_NAME: i32 = 5015;

const BY_SOURCE: i32 = 1;
const EVERY_KILL: i32 = 2;
const BY_KILL: i32 = 3;

const ITEM_VALUES: i32 = 7178;
const READ_IGNORED_ITEMS: i32 = 7200;
const READ_IGNORED_SOURCES: i32 = 1792;
const ADD_TO_LIST: i32 = 7221;
const REMOVE_FROM_LIST: i32 = 7222;

const GROUND_ITEMS_ON: i32 = 14869;
const TRACKER_OFF: i32 = 14879;
const HIDDEN: i32 = 3;
const HIGHLIGHTED: i32 = 4;
const LISTS: [(i32, &str); 2] = [(HIGHLIGHTED, "Highlighted"), (HIDDEN, "Hidden")];

const TITLE_LETTERS: usize = 24;
const LIST_LETTERS: usize = 22;

const EXCHANGE_ICON: i32 = 4911;
const ALCHEMY_ICON: i32 = 4912;
const SHOW_ICON: i32 = 4913;
const HIDE_ICON: i32 = 4914;
const SOURCES_ICON: i32 = 4915;
const KILLS_ICON: i32 = 4916;
const COLLAPSE_ICON: i32 = 4917;
const EXPAND_ICON: i32 = 4919;

const WHITE: i32 = 0xffffff;
const GREEN: i32 = 0x00_c000;
const RED: i32 = 0xff_4040;

const COINS: i32 = 995;
const COIN_PILE: i32 = 10_000;
const SHORTEST_RUN: i64 = 60;
const RUN_GAP: i32 = 46;

const SCRIPTS: [(i32, u64); 6] = [
    (7166, 0xb7ab_7a26_2875_4eeb),
    (ITEM_VALUES, 0x3abb_1a1d_acee_be8f),
    (READ_IGNORED_ITEMS, 0xda1f_6c86_8e4b_0182),
    (READ_IGNORED_SOURCES, 0x1bb7_2406_4f4c_a856),
    (ADD_TO_LIST, 0x8196_be08_6028_5afc),
    (REMOVE_FROM_LIST, 0xa13e_f326_dee1_8dda),
];

const PAGES: [&str; 3] = ["Loot Tracker", "Ground Items", "Settings"];
const GROUND_ITEMS: usize = 1;
const ON: &str = "on";
const OFF: &str = "off";

static PAGE: Tabs = Tabs::new();
pub static CHOICES: Saved<Choices> = Saved::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    alchemy: bool,
    by_kill: bool,
    show_ignored: bool,
    show_empty: bool,
    entries: i32,
}

impl Stored for Choices {
    const FILE: &'static str = "loot_tools.txt";
    const DEFAULT: Self = Self {
        alchemy: false,
        by_kill: false,
        show_ignored: false,
        show_empty: false,
        entries: *ENTRIES.start(),
    };

    fn to_text(self) -> String {
        let switches = [
            self.alchemy,
            self.by_kill,
            self.show_ignored,
            self.show_empty,
        ]
        .map(|on| if on { ON } else { OFF });
        format!("{} {}\n", switches.join(" "), self.entries)
    }

    fn from_text(text: &str) -> Option<Self> {
        let (switches, entries) = text.trim().rsplit_once(' ')?;
        let entries = entries.parse().ok()?;
        let choices: Option<Vec<bool>> = switches
            .split_whitespace()
            .map(|word| match word {
                ON => Some(true),
                OFF => Some(false),
                _ => None,
            })
            .collect();
        let [alchemy, by_kill, show_ignored, show_empty] = choices?.try_into().ok()?;
        ENTRIES.contains(&entries).then_some(Self {
            alchemy,
            by_kill,
            show_ignored,
            show_empty,
            entries,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Group {
    Source(String),
    Kill(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    group: Group,
    name: String,
    kills: i32,
    items: Option<Vec<Loot>>,
    ignored: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Loot {
    id: i32,
    count: i32,
    info: Info,
    ignored: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Info {
    name: String,
    alchemy: i32,
    exchange: i32,
}

#[derive(Clone, PartialEq, Eq)]
struct Heading {
    group: Group,
    name: String,
    kills: i32,
}

struct Reading {
    heading: Heading,
    count: i32,
    items: Vec<[i32; 2]>,
}

struct Kept {
    kills: i32,
    items: Vec<[i32; 2]>,
}

#[derive(Default)]
struct Ignored {
    items: Vec<String>,
    sources: Vec<String>,
}

#[derive(Default)]
struct State {
    owner: String,
    works: Option<bool>,
    tracker_off: bool,
    ground_items_on: bool,
    stale: Option<u64>,
    next_work: u64,
    headings: Vec<Heading>,
    ignored: Ignored,
    names: HashMap<i32, String>,
    infos: HashMap<i32, Info>,
    kept: HashMap<Group, Kept>,
    reading: Option<Reading>,
    sources: Option<Arc<Vec<Source>>>,
    opened: HashMap<Group, bool>,
    selected: Option<(Group, i32)>,
    clearing: bool,
    lists: Option<[Vec<String>; 2]>,
    icons: HashMap<String, Option<i32>>,
    list: usize,
    typed: String,
}

impl State {
    fn forget(&mut self) {
        self.kept.clear();
        self.names.clear();
        self.reading = None;
        self.sources = None;
        self.stale = Some(0);
    }

    fn forget_group(&mut self, group: &Group) {
        let name = self.headings.iter().find(|heading| heading.group == *group);
        if let Some(name) = name.map(|heading| heading.name.clone()) {
            self.kept.remove(&Group::Source(name));
        }
        self.kept.remove(group);
        self.reading = None;
        self.stale = Some(0);
    }

    fn left_out(&self, heading: &Heading, choices: Choices) -> bool {
        let shows = |id| {
            let info = self.infos.get(id);
            info.is_some_and(|info| {
                choices.show_ignored || !contains(&self.ignored.items, &info.name)
            })
        };
        let kept = self.kept.get(&heading.group);
        !choices.show_empty && kept.is_some_and(|kept| !kept.items.iter().any(|[id, _]| shows(id)))
    }

    fn unread(&self, choices: Choices) -> Option<&Heading> {
        let mut room = choices.entries;
        self.headings
            .iter()
            .take_while(|heading| {
                let fits = room > 0;
                room -= i32::from(!self.left_out(heading, choices));
                fits
            })
            .find(|heading| {
                let kept = self.kept.get(&heading.group);
                kept.is_none_or(|kept| kept.kills != heading.kills)
            })
    }

    fn open(&self) -> HashSet<Group> {
        let show_ignored = CHOICES.get().show_ignored;
        let sources = self.sources.iter().flat_map(|sources| sources.iter());
        open_groups(
            sources.filter(|source| show_ignored || !source.ignored),
            &self.opened,
        )
    }

    fn arrange(&mut self) {
        let choices = CHOICES.get();
        let listed = self.headings.iter();
        let listed = listed
            .filter(|heading| !self.left_out(heading, choices))
            .take(choices.entries as usize);
        let sources = listed.map(|heading| {
            let kept = self.kept.get(&heading.group);
            Source {
                group: heading.group.clone(),
                name: heading.name.clone(),
                kills: heading.kills,
                items: kept.map(|kept| self.loot(&kept.items)),
                ignored: contains(&self.ignored.sources, &heading.name),
            }
        });
        self.sources = Some(Arc::new(sources.collect()));
    }

    fn loot(&self, items: &[[i32; 2]]) -> Vec<Loot> {
        items
            .iter()
            .filter_map(|&[id, count]| {
                let info = self.infos.get(&id)?;
                Some(Loot {
                    id,
                    count,
                    ignored: contains(&self.ignored.items, &info.name),
                    info: info.clone(),
                })
            })
            .collect()
    }
}

impl Loot {
    fn worth(&self, alchemy: bool) -> i64 {
        let each = if alchemy {
            self.info.alchemy
        } else {
            self.info.exchange
        };
        i64::from(each.max(0)) * i64::from(self.count)
    }
}

impl Source {
    fn worth(&self, alchemy: bool, show_ignored: bool) -> i64 {
        self.items
            .iter()
            .flatten()
            .filter(|item| show_ignored || !item.ignored)
            .map(|item| item.worth(alchemy))
            .sum()
    }
}

fn open_groups<'a>(
    shown: impl Iterator<Item = &'a Source>,
    opened: &HashMap<Group, bool>,
) -> HashSet<Group> {
    shown
        .enumerate()
        .filter(|(index, source)| {
            let picked = opened.get(&source.group).copied();
            picked.unwrap_or(*index < OPEN_AT_FIRST)
        })
        .map(|(_, source)| source.group.clone())
        .collect()
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE
        .get_or_init(|| {
            Mutex::new(State {
                stale: Some(0),
                ..State::default()
            })
        })
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn ask_all<T>(
    game: &Game,
    of: &[T],
    mut add: impl FnMut(&mut Ask, &T),
) -> Option<Vec<super::game::Row>> {
    let mut rows = Vec::with_capacity(of.len());
    for part in of.chunks(ROWS_PER_ASK) {
        rows.extend(game.ask_each(part, &mut add)?);
    }
    Some(rows)
}

fn number(game: &Game, code: impl FnOnce(&mut Code)) -> Option<i32> {
    let mut ask = Ask::default();
    ask.number(code);
    Some(game.ask(ask)?[0].int(0))
}

fn texts(game: &Game, [count, entry]: [i32; 2]) -> Option<Vec<String>> {
    let count = number(game, |code| {
        code.run(count);
    })?;
    let places: Vec<i32> = (1..=count).collect();
    let rows = ask_all(game, &places, |ask, &place| {
        ask.text(|code| {
            code.int(place).run(entry);
        });
    })?;
    Some(rows.iter().map(|row| row.text().to_owned()).collect())
}

fn queried(game: &Game, most: i32, order: i32) -> Option<Vec<i32>> {
    let count = number(game, |code| {
        code.ints(&[0, most, order]).run(QUERY);
    })?;
    let places: Vec<i32> = (0..count.min(most)).collect();
    let rows = ask_all(game, &places, |ask, &place| {
        ask.number(|code| {
            code.int(place).run(QUERIED);
        });
    })?;
    Some(rows.iter().map(|row| row.int(0)).collect())
}

fn contains(list: &[String], name: &str) -> bool {
    list.iter().any(|entry| entry.eq_ignore_ascii_case(name))
}

fn headings(
    game: &Game,
    choices: Choices,
    known: &mut HashMap<i32, String>,
) -> Option<Vec<Heading>> {
    let command = if choices.by_kill {
        MOST_KILLS
    } else {
        SOURCE_COUNT
    };
    let recorded = number(game, |code| {
        code.run(command);
    })?;
    let most = if choices.show_empty {
        recorded.min(choices.entries)
    } else {
        recorded
    };
    if choices.by_kill {
        let ids = queried(game, most, BY_KILL)?;
        let names = source_texts(game, &ids, KILL_SOURCE)?;
        let kills = ids.into_iter().zip(names);
        return Some(
            kills
                .map(|(id, name)| Heading {
                    group: Group::Kill(id),
                    name,
                    kills: 1,
                })
                .collect(),
        );
    }
    let ids = queried(game, most, BY_SOURCE)?;
    let new: Vec<i32> = ids
        .iter()
        .copied()
        .filter(|id| !known.contains_key(id))
        .collect();
    let names = source_texts(game, &new, SOURCE_NAME)?;
    known.extend(new.into_iter().zip(names));
    let names: Vec<&String> = ids.iter().filter_map(|id| known.get(id)).collect();
    let kills = ask_all(game, &names, |ask, name| {
        ask.number(|code| {
            code.string(name).run(SOURCE_KILLS);
        });
    })?;
    let named = names.into_iter().zip(kills);
    Some(
        named
            .filter(|(_, kills)| kills.int(0) > 0)
            .map(|(name, kills)| Heading {
                group: Group::Source(name.clone()),
                name: name.clone(),
                kills: kills.int(0),
            })
            .collect(),
    )
}

fn source_texts(game: &Game, ids: &[i32], command: i32) -> Option<Vec<String>> {
    let rows = ask_all(game, ids, |ask, &id| {
        ask.text(|code| {
            code.int(id).run(command);
        });
    })?;
    Some(rows.iter().map(|row| row.text().to_owned()).collect())
}

fn learn(
    game: &Game,
    infos: &mut HashMap<i32, Info>,
    ids: impl Iterator<Item = i32>,
) -> Option<()> {
    let unknown: HashSet<i32> = ids.filter(|id| !infos.contains_key(id)).collect();
    let unknown: Vec<i32> = unknown.into_iter().collect();
    let rows = ask_all(game, &unknown, |ask, &id| {
        ask.row(3, 1, |code| {
            code.int(id)
                .op(op::CALL, ITEM_VALUES)
                .int(id)
                .run(ITEM_NAME);
        });
    })?;
    infos.extend(unknown.into_iter().zip(rows).map(|(id, row)| {
        let info = Info {
            name: row.text().to_owned(),
            alchemy: row.int(0),
            exchange: row.int(1),
        };
        (id, info)
    }));
    Some(())
}

fn start_reading(game: &Game, heading: Heading) -> Option<Reading> {
    let count = number(game, |code| {
        match &heading.group {
            Group::Source(name) => code.string(name).run(LOOT_COUNT),
            Group::Kill(id) => code.int(*id).run(KILL_LOOT_COUNT),
        };
    })?;
    Some(Reading {
        heading,
        count,
        items: Vec::new(),
    })
}

fn read_item(game: &Game, reading: &Reading) -> Option<[i32; 2]> {
    let place = reading.items.len() as i32 + 1;
    let mut ask = Ask::default();
    ask.row(2, 0, |code| {
        match &reading.heading.group {
            Group::Source(name) => code.string(name).int(place).run(LOOT),
            Group::Kill(id) => code.ints(&[*id, place]).run(KILL_LOOT),
        };
    });
    let rows = game.ask(ask)?;
    Some([rows[0].int(0), rows[0].int(1)])
}

fn read_step(game: &Game, state: &mut State) -> Option<()> {
    let Some(mut reading) = state.reading.take() else {
        let heading = state.unread(CHOICES.get())?.clone();
        state.reading = Some(start_reading(game, heading)?);
        return Some(());
    };
    if (reading.items.len() as i32) < reading.count {
        reading.items.push(read_item(game, &reading)?);
        state.reading = Some(reading);
        return Some(());
    }
    let ids = reading.items.iter().map(|&[id, _]| id);
    learn(game, &mut state.infos, ids)?;
    let kept = Kept {
        kills: reading.heading.kills,
        items: reading.items,
    };
    state.kept.insert(reading.heading.group, kept);
    state.arrange();
    Some(())
}

fn refresh(game: &Game, state: &mut State) -> Option<()> {
    state.ignored = Ignored {
        items: texts(game, IGNORED_ITEMS)?,
        sources: texts(game, IGNORED_SOURCES)?,
    };
    state.headings = headings(game, CHOICES.get(), &mut state.names)?;
    let headings = &state.headings;
    state.reading = state
        .reading
        .take()
        .filter(|reading| headings.contains(&reading.heading));
    state.arrange();
    let [highlighted, hidden] = LISTS.map(|(list, _)| read_list(game, list));
    state.lists = Some([highlighted?, hidden?]);
    Some(())
}

fn item_called(game: &Game, name: &str) -> Option<i32> {
    let count = number(game, |code| {
        code.string(name).int(0).run(FIND_ITEMS);
    })?;
    let places: Vec<i32> = (0..count).collect();
    let found = ask_all(game, &places, |ask, _| {
        ask.number(|code| {
            code.run(NEXT_ITEM);
        });
    })?;
    let ids: Vec<i32> = found.iter().map(|row| row.int(0)).collect();
    let names = ask_all(game, &ids, |ask, &id| {
        ask.text(|code| {
            code.int(id).run(ITEM_NAME);
        });
    })?;
    ids.into_iter()
        .zip(names)
        .filter(|(_, row)| row.text().eq_ignore_ascii_case(name))
        .map(|(id, _)| id)
        .min()
}

fn find_icon(game: &Game, state: &mut State) -> bool {
    let names = state.lists.iter().flatten().flatten();
    let unknown = names
        .into_iter()
        .find(|name| !state.icons.contains_key(*name))
        .cloned();
    let Some(name) = unknown else {
        return false;
    };
    let icon = item_called(game, &name);
    state.icons.insert(name, icon);
    true
}

fn read_list(game: &Game, list: i32) -> Option<Vec<String>> {
    let count = number(game, |code| {
        code.int(list).run(LIST_SIZE);
    })?;
    let places: Vec<i32> = (0..count).collect();
    let rows = ask_all(game, &places, |ask, &place| {
        ask.text(|code| {
            code.ints(&[list, place]).run(LIST_ENTRY);
        });
    })?;
    Some(rows.iter().map(|row| row.text().to_owned()).collect())
}

fn change(edit: impl FnOnce(&mut Code) + Send + 'static) {
    later(move |game| {
        let mut code = Code::default();
        edit(&mut code);
        game.run(code);
        state().stale = Some(0);
    });
}

fn ignore(name: String, [edit, read]: [i32; 2]) {
    change(move |code| {
        code.string(&name).run(edit).op(op::CALL, read);
    });
}

fn ignore_item(name: String, ignored: bool) {
    let edit = IGNORE_ITEM[usize::from(ignored)];
    ignore(name, [edit, READ_IGNORED_ITEMS]);
}

fn ignore_source(name: String, ignored: bool) {
    let edit = IGNORE_SOURCE[usize::from(ignored)];
    ignore(name, [edit, READ_IGNORED_SOURCES]);
}

fn remove(group: Group) {
    later(move |game| {
        let kills = match &group {
            Group::Kill(id) => vec![*id],
            Group::Source(name) => {
                let mut code = Code::default();
                code.string(name).run(REMOVE_SOURCE);
                game.run(code);
                kills_of(game, name).unwrap_or_default()
            }
        };
        let mut code = Code::default();
        for id in kills {
            code.int(id).run(REMOVE_KILL);
        }
        game.run(code);
        state().forget_group(&group);
    });
}

fn kills_of(game: &Game, name: &str) -> Option<Vec<i32>> {
    let most = number(game, |code| {
        code.run(MOST_KILLS);
    })?;
    let ids = queried(game, most, EVERY_KILL)?;
    let names = ask_all(game, &ids, |ask, &id| {
        ask.text(|code| {
            code.int(id).run(KILL_SOURCE);
        });
    })?;
    let kills = ids.into_iter().zip(names);
    Some(
        kills
            .filter(|(_, row)| row.text() == name)
            .map(|(id, _)| id)
            .collect(),
    )
}

fn add_to_list(list: i32, name: String) {
    change(move |code| {
        for (other, _) in LISTS {
            if other != list {
                code.int(other)
                    .string(&name)
                    .int(0)
                    .op(op::CALL, REMOVE_FROM_LIST);
            }
        }
        code.int(list)
            .string(&name)
            .int(0)
            .op(op::CALL, ADD_TO_LIST);
    });
}

fn remove_from_list(list: i32, name: String) {
    change(move |code| {
        code.int(list)
            .string(&name)
            .int(0)
            .op(op::CALL, REMOVE_FROM_LIST);
    });
}

pub fn on_script(id: i32) {
    if RECORDED_SCRIPTS.contains(&id) {
        state().stale = Some(now_ms() + SETTLE_MS);
    }
}

fn gp(value: i64) -> String {
    format!("{} gp", short(value))
}

fn hint(item: &Loot) -> String {
    let count = i64::from(item.count);
    let worth = |each: i32, decimals| match i64::from(each) {
        each @ 1.. => format!(
            "{} ({} ea)",
            compact(each * count, decimals),
            compact(each, 2)
        ),
        _ => "N/A".into(),
    };
    format!(
        "{} x {}\nGE: {}\nHA: {}",
        item.info.name,
        compact(count, 2),
        worth(item.info.exchange, 1),
        worth(item.info.alchemy, 2)
    )
}

fn about(item: &Loot) -> String {
    let count = i64::from(item.count);
    let worth = |each: i32| match i64::from(each) {
        each @ 1.. => format!("{} ({} ea)", grouped(each * count), grouped(each)),
        _ => "N/A".into(),
    };
    format!(
        "{} x {}\nGE: {}\nHA: {}",
        item.info.name,
        grouped(count),
        worth(item.info.exchange),
        worth(item.info.alchemy)
    )
}

fn draw_chosen(panel: &mut Panel, source: &Source, item: &Loot) {
    panel.gap(4);
    for line in about(item).lines() {
        panel.label(Label::new(line).font(Font::Small).color(WHITE));
    }
    panel.gap(4);
    let (item_text, ignored) = if item.ignored {
        ("Show item", true)
    } else {
        ("Ignore item", false)
    };
    let name = item.info.name.clone();
    panel.button(Face::text(item_text), item_text, move || {
        ignore_item(name.clone(), !ignored)
    });
    panel.columns(2, |panel, column| {
        if column == 0 {
            let group = source.group.clone();
            let text = match group {
                Group::Source(_) => "Clear source",
                Group::Kill(_) => "Clear kill",
            };
            panel.button(Face::text(text), text, move || remove(group.clone()));
        } else {
            let text = if source.ignored {
                "Show source"
            } else {
                "Ignore source"
            };
            let (name, ignored) = (source.name.clone(), source.ignored);
            panel.button(Face::text(text), text, move || {
                ignore_source(name.clone(), !ignored)
            });
        }
    });
}

fn draw_source(panel: &mut Panel, source: &Source, view: &View) {
    let open = view.open.contains(&source.group);
    let title = match source.group {
        Group::Source(_) => {
            let kills = format!(" x {}", grouped(source.kills.into()));
            let room = TITLE_LETTERS.saturating_sub(kills.len());
            format!("{}{kills}", shortened(&source.name, room))
        }
        Group::Kill(_) => shortened(&source.name, TITLE_LETTERS),
    };
    let worth = source.items.as_ref().map_or("...".into(), |_| {
        gp(source.worth(view.choices.alchemy, view.choices.show_ignored))
    });
    let group = source.group.clone();
    let action = if open { "Collapse" } else { "Expand" };
    panel.source_head(
        [&title, &worth],
        [action, &source.name],
        source.ignored,
        move || {
            state().opened.insert(group.clone(), !open);
        },
    );
    let Some(items) = source.items.as_ref().filter(|_| open) else {
        return;
    };
    let items: Vec<&Loot> = items
        .iter()
        .filter(|item| view.choices.show_ignored || !item.ignored)
        .collect();
    if items.is_empty() {
        panel.source_note("No loot to display.");
        return;
    }
    let slots: Vec<Slot> = items
        .iter()
        .map(|item| Slot {
            item: Cell {
                id: item.id,
                sprite: None,
                count: item.count,
                name: item.info.name.clone(),
                color: None,
            },
            ignored: item.ignored,
            about: hint(item),
        })
        .collect();
    let chosen = view
        .selected
        .as_ref()
        .filter(|(group, _)| *group == source.group)
        .and_then(|&(_, id)| items.iter().position(|item| item.id == id));
    let ids: Vec<i32> = items.iter().map(|item| item.id).collect();
    let group = source.group.clone();
    panel.slots(&slots, chosen, move |index| {
        let picked = ids.get(index).map(|&id| (group.clone(), id));
        let mut state = state();
        state.selected = picked.filter(|picked| state.selected.as_ref() != Some(picked));
    });
    if let Some(item) = chosen.and_then(|index| items.get(index)) {
        draw_chosen(panel, source, item);
    }
}

fn draw_run(panel: &mut Panel) -> bool {
    let Some(run) = run_loot::shown() else {
        return false;
    };
    let alchemy = CHOICES.get().alchemy;
    let sides = {
        let state = state();
        run_loot::sides(&run.gains, |id| {
            let info = state.infos.get(&id)?;
            Some(if alchemy { info.alchemy } else { info.exchange })
        })
    };
    let seconds = run.seconds();
    let what = if run.ended() { "Stopped" } else { "Script" };
    panel.heading(what, &duration(seconds));
    panel.gap(2);
    let [earned, spent] = sides
        .each_ref()
        .map(|rows| rows.iter().filter_map(Row::worth).sum::<i64>());
    let net = earned - spent;
    let net_color = match net {
        0 => WHITE,
        1.. => GREEN,
        _ => RED,
    };
    let amount = |name, worth: i64, color| Amount {
        name,
        worth: gp(worth),
        per_hour: format!("{}/hr", short(worth * 3600 / seconds.max(SHORTEST_RUN))),
        color,
    };
    let amounts = [
        amount("Earned:", earned, GREEN),
        amount("Spent:", spent, RED),
        amount("Net:", net, net_color),
    ];
    panel.amounts([COINS, COIN_PILE], &amounts);
    let closed = run_loot::closed();
    let names = [("Earned", "Nothing earned."), ("Spent", "Nothing spent.")];
    for (side, ((name, empty), rows)) in names.into_iter().zip(&sides).enumerate() {
        let worth = gp([earned, spent][side]);
        let action = if closed[side] { "Expand" } else { "Collapse" };
        panel.source_head([name, &worth], [action, name], false, move || {
            run_loot::flip_closed(side)
        });
        if closed[side] {
            continue;
        }
        if rows.is_empty() {
            panel.source_note(empty);
            continue;
        }
        let slots: Vec<Slot> = rows.iter().map(run_slot).collect();
        panel.slots_to_see(&slots);
    }
    draw_run_notes(panel, &run.gains);
    if run.ended() {
        panel.gap(4);
        panel.button(Face::text("Dismiss"), "Dismiss", run_loot::dismiss);
    }
    panel.gap(RUN_GAP);
    true
}

fn run_slot(row: &Row) -> Slot {
    let worth = match (row.each, row.worth()) {
        (Some(each), Some(worth)) if row.count > 1 => {
            format!("{} ({} ea)", grouped(worth), grouped(each.round() as i64))
        }
        (_, Some(worth)) => grouped(worth),
        _ => "N/A".into(),
    };
    Slot {
        item: Cell {
            id: row.id,
            sprite: None,
            count: row.count.try_into().unwrap_or(i32::MAX),
            name: row.name.clone(),
            color: None,
        },
        ignored: false,
        about: format!(
            "{} x {}{}\nWorth: {worth}",
            row.name,
            grouped(row.count),
            row.unit
        ),
    }
}

fn draw_run_notes(panel: &mut Panel, report: &Report) {
    let held = report.held.iter().map(|held| {
        let kinds = if held.items == 1 { "kind" } else { "kinds" };
        format!(
            "{} {kinds} of items in the {} count as neither earned nor spent yet.",
            held.items, held.place
        )
    });
    for note in held {
        panel.gap(4);
        panel.paragraph(Label::new(note));
    }
    if report.unseen.is_empty() {
        return;
    }
    panel.gap(4);
    panel.paragraph(Label::new("Not opened in this run:"));
    for place in &report.unseen {
        panel.paragraph(Label::new(format!("- {place}")));
    }
    panel.paragraph(Label::new("Changes there show after the first opening."));
}

struct View {
    tracker_off: bool,
    sources: Option<Arc<Vec<Source>>>,
    open: HashSet<Group>,
    selected: Option<(Group, i32)>,
    choices: Choices,
    clearing: bool,
}

fn choose(change: impl FnOnce(&mut Choices)) {
    CHOICES.change(change);
    state().stale = Some(0);
}

fn group_by_kill(by_kill: bool) {
    CHOICES.change(|choices| choices.by_kill = by_kill);
    let mut state = state();
    state.sources = None;
    state.stale = Some(0);
}

fn flip_closed() {
    let mut state = state();
    let open = state.open().is_empty();
    let sources = state.sources.clone().unwrap_or_default();
    let groups = sources.iter().map(|source| source.group.clone());
    state.opened = groups.map(|group| (group, open)).collect();
}

fn draw_summary(panel: &mut Panel, shown: &[&Source], view: &View) {
    let total: i64 = shown
        .iter()
        .map(|source| source.worth(view.choices.alchemy, view.choices.show_ignored))
        .sum();
    let count: i64 = shown.iter().map(|source| i64::from(source.kills)).sum();
    let reading = shown.iter().any(|source| source.items.is_none());
    let more = if reading { "..." } else { "" };
    let groups = if view.choices.by_kill {
        (KILLS_ICON, "Source view")
    } else {
        (SOURCES_ICON, "Drop view")
    };
    let value = if view.choices.alchemy {
        (EXCHANGE_ICON, "Grand Exchange value")
    } else {
        (ALCHEMY_ICON, "High Alchemy value")
    };
    let closed = if view.open.is_empty() {
        (EXPAND_ICON, "Expand all")
    } else {
        (COLLAPSE_ICON, "Collapse all")
    };
    let ignored = if view.choices.show_ignored {
        (HIDE_ICON, "Hide ignored")
    } else {
        (SHOW_ICON, "Show ignored")
    };
    let button = |(sprite, name), press| IconButton {
        sprite,
        name,
        press,
    };
    panel.summary(
        &button(groups, || group_by_kill(!CHOICES.get().by_kill)),
        [
            &format!("Total count: {}", short(count)),
            &format!("Total value: {}{more}", gp(total)),
        ],
        &[
            button(value, || {
                CHOICES.change(|choices| choices.alchemy = !choices.alchemy)
            }),
            button(closed, flip_closed),
            button(ignored, || {
                choose(|choices| choices.show_ignored = !choices.show_ignored)
            }),
        ],
    );
}

fn draw_loot(panel: &mut Panel) {
    let view = {
        let state = state();
        View {
            tracker_off: state.tracker_off,
            sources: state.sources.clone(),
            open: state.open(),
            selected: state.selected.clone(),
            choices: CHOICES.get(),
            clearing: state.clearing,
        }
    };
    if !view.clearing && draw_run(panel) {
        panel.heading("All loot", "");
        panel.gap(2);
    }
    let Some(sources) = &view.sources else {
        panel.label("Loading...");
        return;
    };
    if view.clearing {
        let lines = [
            "This clears all the loot the".into(),
            "game has recorded.".into(),
        ];
        panel.modal("Clear loot", &lines, ["Cancel", "Clear"], |agreed| {
            state().clearing = false;
            if agreed {
                later(|game| {
                    let mut code = Code::default();
                    code.run(CLEAR);
                    game.run(code);
                    state().forget();
                });
            }
        });
        return;
    }
    let shown: Vec<&Source> = sources
        .iter()
        .filter(|source| view.choices.show_ignored || !source.ignored)
        .collect();
    draw_summary(panel, &shown, &view);
    if view.tracker_off {
        panel.paragraph(Label::new(
            "The loot tracker is off in the game's settings.",
        ));
    }
    if shown.is_empty() {
        panel.label(Label::new("No loot recorded yet.").font(Font::Small));
        return;
    }
    for source in shown {
        draw_source(panel, source, &view);
    }
    panel.gap(8);
    panel.button(Face::text("Clear all"), "Clear all", || {
        state().clearing = true
    });
}

fn draw_ground_items(panel: &mut Panel) {
    let (lists, icons, list, typed) = {
        let state = state();
        (
            state.lists.clone(),
            state.icons.clone(),
            state.list,
            state.typed.clone(),
        )
    };
    panel.gap(4);
    panel.inset(6);
    let on = state().ground_items_on;
    panel.value("Names on the ground", if on { "On" } else { "Off" });
    panel.gap(4);
    let Some(lists) = lists else {
        panel.label("Loading...");
        return;
    };
    panel.dropdown("List", &LISTS.map(|(_, name)| name), list, |picked| {
        state().list = picked
    });
    panel.short_edit("Item name", &typed, LONGEST_ITEM, |typed| {
        typed.clone_into(&mut state().typed)
    });
    let (id, _) = LISTS[list];
    panel.button(Face::text("Add"), "Add item", move || {
        later(move |_| {
            typing::stop();
            let name = std::mem::take(&mut state().typed).trim().to_owned();
            if !name.is_empty() {
                add_to_list(id, name);
            }
        });
    });
    if lists[list].is_empty() {
        panel.label("This list is empty.");
    }
    for name in &lists[list] {
        let removed = name.clone();
        panel.item_row(
            icons.get(name).copied().flatten(),
            Label::new(shortened(name, LIST_LETTERS)).color(WHITE),
            "Remove",
            ["Remove", name],
            move || remove_from_list(id, removed.clone()),
        );
    }
}

fn draw_settings(panel: &mut Panel) {
    let choices = CHOICES.get();
    panel.gap(4);
    panel.inset(6);
    panel.label("Value loot by:");
    panel.gap(4);
    panel.dropdown(
        "Loot value",
        &["Grand Exchange price", "High Alchemy value"],
        choices.alchemy.into(),
        |picked| CHOICES.change(|choices| choices.alchemy = picked == 1),
    );
    panel.gap(4);
    panel.label("Group loot by:");
    panel.gap(4);
    panel.dropdown(
        "Loot groups",
        &["Source", "Kill"],
        choices.by_kill.into(),
        |picked| group_by_kill(picked == 1),
    );
    panel.gap(4);
    panel.spinner("Recent entries", ENTRIES, choices.entries, |entries| {
        choose(|choices| choices.entries = entries)
    });
    panel.gap(4);
    panel.checkbox("Show ignored loot", choices.show_ignored, |on| {
        choose(|choices| choices.show_ignored = on)
    });
    panel.gap(4);
    panel.checkbox("Hide entries without loot", !choices.show_empty, |on| {
        choose(|choices| choices.show_empty = !on)
    });
}

pub struct LootTools;

impl Plugin for LootTools {
    fn name(&self) -> &str {
        "Loot Tools"
    }

    fn icon(&self) -> Picture<'_> {
        Picture::Game(SLOT)
    }

    fn title(&self, panel: &mut Panel) {
        panel.use_loot_layout();
    }

    fn update(&self, game: &Game) {
        let mut state = state();
        state.works = state.works.or_else(|| unchanged(&SCRIPTS));
        if state.works != Some(true) {
            return;
        }
        state.tracker_off = game.is_on(TRACKER_OFF).unwrap_or_default();
        state.ground_items_on = game.is_on(GROUND_ITEMS_ON).unwrap_or_default();
        let mut ask = Ask::default();
        ask.text(|code| {
            code.run(OWN_NAME);
        });
        let Some(rows) = game.ask(ask) else {
            return;
        };
        if rows[0].text() != state.owner {
            rows[0].text().clone_into(&mut state.owner);
            state.forget();
        }
        let due = state.stale.is_some_and(|at| now_ms() >= at);
        if due {
            state.stale = None;
            refresh(game, &mut state);
        }
        if let Some(run) = run_loot::shown() {
            learn(game, &mut state.infos, run_loot::item_ids(&run.gains));
        }
    }

    fn work(&self, game: &Game) {
        let mut state = state();
        if state.works != Some(true) || state.stale.is_some() || now_ms() < state.next_work {
            return;
        }
        let started = Instant::now();
        while started.elapsed() < WORK_TIME
            && (PAGE.selected() == GROUND_ITEMS && find_icon(game, &mut state)
                || read_step(game, &mut state).is_some())
        {}
        let rest = started.elapsed() * WORK_GAP;
        state.next_work = now_ms() + rest.as_millis() as u64;
    }

    fn draw(&self, panel: &mut Panel) {
        if state().works == Some(false) {
            panel.unsupported();
            return;
        }
        match PAGE.selected() {
            0 => draw_loot(panel),
            GROUND_ITEMS => draw_ground_items(panel),
            _ => draw_settings(panel),
        }
        panel.loot_head(|panel| {
            let tabs = PAGES.map(|name| (name, Face::text(name)));
            panel.tabs(&PAGE, &tabs, |_| state().stale = Some(0));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i32, count: i32, ignored: bool) -> Loot {
        Loot {
            id,
            count,
            ignored,
            info: Info {
                name: "Coins".into(),
                alchemy: 60,
                exchange: 100,
            },
        }
    }

    #[test]
    fn choices_survive_a_save() {
        let choices = Choices {
            by_kill: true,
            entries: 200,
            ..Choices::DEFAULT
        };
        assert_eq!(Choices::from_text(&choices.to_text()), Some(choices));
        for text in [
            "on off on 10",
            "on off on maybe 10",
            "on off on off 9",
            "on off on off 201",
        ] {
            assert_eq!(Choices::from_text(text), None);
        }
    }

    #[test]
    fn entries_without_loot_take_no_place_among_the_latest() {
        let heading = |id| Heading {
            group: Group::Kill(id),
            name: String::new(),
            kills: 1,
        };
        let mut state = State {
            headings: (0..5).map(heading).collect(),
            infos: HashMap::from([(7, item(7, 1, false).info)]),
            ..State::default()
        };
        let choices = Choices {
            entries: 2,
            ..Choices::DEFAULT
        };
        let next = |state: &State, choices| {
            let unread = state.unread(choices)?;
            Some(unread.group.clone())
        };
        let mut read = |id, items: &[[i32; 2]]| {
            let items = items.to_vec();
            state.kept.insert(Group::Kill(id), Kept { kills: 1, items });
        };
        read(0, &[]);
        read(1, &[[7, 1]]);
        read(2, &[]);
        assert_eq!(next(&state, choices), Some(Group::Kill(3)));
        let all = Choices {
            show_empty: true,
            ..choices
        };
        assert_eq!(next(&state, all), None);
        state.ignored.items.push("coins".into());
        assert!(state.left_out(&state.headings[1], choices));
        let ignored = Choices {
            show_ignored: true,
            ..choices
        };
        assert!(!state.left_out(&state.headings[1], ignored));
    }

    #[test]
    fn the_first_entries_are_open_until_picked_otherwise() {
        let sources: Vec<Source> = (0..12)
            .map(|id| Source {
                group: Group::Kill(id),
                name: String::new(),
                kills: 1,
                items: None,
                ignored: false,
            })
            .collect();
        let open = |opened: &[(i32, bool)]| {
            let opened = opened.iter().map(|&(id, open)| (Group::Kill(id), open));
            open_groups(sources.iter(), &opened.collect())
        };
        let groups = |ids: &[i32]| ids.iter().copied().map(Group::Kill).collect::<HashSet<_>>();
        assert_eq!(open(&[]), groups(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]));
        assert_eq!(
            open(&[(0, false), (11, true)]),
            groups(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 11])
        );
    }

    #[test]
    fn a_source_is_worth_what_shows() {
        let source = Source {
            group: Group::Kill(1),
            name: "Goblin".into(),
            kills: 1,
            items: Some(vec![item(1, 2, false), item(2, i32::MAX, true)]),
            ignored: false,
        };
        assert_eq!(source.worth(false, false), 200);
        assert_eq!(source.worth(true, false), 120);
        assert_eq!(source.worth(true, true), 120 + 60 * i64::from(i32::MAX));
    }
}
