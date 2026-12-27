use std::sync::{Mutex, PoisonError};

use super::{
    controls::{Face, Label},
    format::{grouped, scored},
    game::{later, Ask, Game},
    panel::{Entry, Panel},
    script::{op, Code},
    settings_link,
    skills::{combat_level, level_at},
    strip::{now_ms, unchanged},
    Picture, Plugin,
};

pub const NAME: &str = "Hiscores";

const SLOT: i32 = 2;
const LONGEST_NAME: usize = 12;
const POLL_MS: u64 = 200;

const LOOK_UP: i32 = 7800;
const RANK: i32 = 7803;
const XP: i32 = 7805;
const TOTAL_RANK: i32 = 7807;
const STATUS: i32 = 7809;
const FORGET: i32 = 7810;
const PROBLEM: i32 = 7811;
const SET_SOURCE: i32 = 7812;
const SCORE_RANK: i32 = 7813;
const SCORE: i32 = 7814;
const ENUM_SIZE: i32 = 3411;
const TABLE_FIELD: i32 = 7502;

const LOOKUP_ON_PLAYERS: i32 = 11519;

const PLAYERS: i32 = 0;
const LOADING: i32 = 1;
const LOADED: i32 = 2;
const FAILED: i32 = 3;

const INT: i32 = 105;
const TEXT: i32 = 115;
const TABLE_ROW: i32 = 208;
const TYPE_NAMES: i32 = 5622;
const TYPES: i32 = 11;
const GROUP_TYPES: [i32; 2] = [7, 8];

const ICON: i32 = 100;
const TYPE_ICONS: i32 = 5623;
const COMBAT_ICON: i32 = 168;
const TOTAL_ICON: i32 = 898;

const SKILLS: Listed = Listed {
    rows: 5624,
    name: 323_584,
    id: 323_600,
    icon: 323_616,
};
const ACTIVITIES: Listed = Listed {
    rows: 5625,
    name: 327_696,
    id: 327_680,
    icon: 327_712,
};
const BOSSES: Listed = Listed {
    rows: 5626,
    name: 331_776,
    id: 331_808,
    icon: 331_792,
};

const SCRIPTS: [(i32, u64); 5] = [
    (7473, 0xb038_f96d_48ab_6ca2),
    (7479, 0x94e7_78eb_7f0f_d818),
    (7484, 0x48fe_6a33_ebe8_a03a),
    (7529, 0xa48c_57bf_7e80_8a38),
    (7542, 0xd5b4_b968_fdf9_bf1a),
];

static STATE: Mutex<State> = Mutex::new(State {
    works: None,
    on_players: false,
    names: None,
    name: String::new(),
    kind: 0,
    closed: [false; 3],
    next: 0,
    shown: Shown::Nothing,
});

struct Listed {
    rows: i32,
    name: i32,
    id: i32,
    icon: i32,
}

struct State {
    works: Option<bool>,
    on_players: bool,
    names: Option<Names>,
    name: String,
    kind: usize,
    closed: [bool; 3],
    next: u64,
    shown: Shown,
}

#[derive(Clone)]
struct Named {
    id: i32,
    name: String,
    icon: i32,
}

#[derive(Clone)]
struct Names {
    types: Vec<Named>,
    skills: Vec<Named>,
    activities: Vec<Named>,
    bosses: Vec<Named>,
}

#[derive(Clone)]
enum Shown {
    Nothing,
    Loading,
    Problem(String),
    Player(Player),
}

#[derive(Clone)]
struct Score {
    of: Named,
    value: i32,
    rank: i32,
}

#[derive(Clone)]
struct Player {
    rank: i32,
    skills: Vec<Score>,
    activities: Vec<Score>,
    bosses: Vec<Score>,
}

fn state<T>(with: impl FnOnce(&mut State) -> T) -> T {
    with(&mut STATE.lock().unwrap_or_else(PoisonError::into_inner))
}

fn listed(game: &Game, list: &Listed) -> Option<Vec<Named>> {
    let mut ask = Ask::default();
    ask.number(|code| {
        code.int(list.rows).run(ENUM_SIZE);
    });
    let count = game.ask(ask)?[0].int(0);
    let row = |code: &mut Code, index: i32| {
        code.ints(&[INT, TABLE_ROW, list.rows, index])
            .run(op::ENUM_VALUE);
    };
    let indices: Vec<i32> = (0..count).collect();
    let rows = game.ask_each(&indices, |ask, &index| {
        ask.number(|code| row(code, index));
    })?;
    let filled: Vec<i32> = indices
        .into_iter()
        .zip(rows)
        .filter(|(_, row)| row.int(0) != -1)
        .map(|(index, _)| index)
        .collect();
    let rows = game.ask_each(&filled, |ask, &index| {
        ask.row(2, 1, |code| {
            for field in [list.id, list.icon, list.name] {
                row(code, index);
                code.ints(&[field, 0]).run(TABLE_FIELD);
            }
        });
    })?;
    Some(
        rows.iter()
            .map(|row| Named {
                id: row.int(0),
                name: row.text().to_owned(),
                icon: row.int(1),
            })
            .collect(),
    )
}

fn names(game: &Game) -> Option<Names> {
    let types: Vec<i32> = (0..TYPES)
        .filter(|kind| !GROUP_TYPES.contains(kind))
        .collect();
    let rows = game.ask_each(&types, |ask, &kind| {
        ask.row(1, 1, |code| {
            code.ints(&[INT, TEXT, TYPE_NAMES, kind])
                .run(op::ENUM_VALUE)
                .ints(&[INT, ICON, TYPE_ICONS, kind])
                .run(op::ENUM_VALUE);
        });
    })?;
    let named = types.into_iter().zip(rows).map(|(id, row)| Named {
        id,
        name: row.text().to_owned(),
        icon: row.int(0),
    });
    Some(Names {
        types: named.filter(|kind| !kind.name.is_empty()).collect(),
        skills: listed(game, &SKILLS)?,
        activities: listed(game, &ACTIVITIES)?,
        bosses: listed(game, &BOSSES)?,
    })
}

fn scores(game: &Game, of: &[Named], [value, rank]: [i32; 2]) -> Option<Vec<Score>> {
    let rows = game.ask_each(of, |ask, named| {
        ask.row(2, 0, |code| {
            code.int(named.id).run(value).int(named.id).run(rank);
        });
    })?;
    let scores = of.iter().zip(rows).map(|(of, row)| Score {
        of: of.clone(),
        value: row.int(0).max(0),
        rank: row.int(1).saturating_add(1).max(0),
    });
    Some(scores.collect())
}

fn player(game: &Game, names: &Names) -> Option<Player> {
    let mut ask = Ask::default();
    ask.number(|code| {
        code.run(TOTAL_RANK);
    });
    let rank = game.ask(ask)?[0].int(0).saturating_add(1).max(0);
    Some(Player {
        rank,
        skills: scores(game, &names.skills, [XP, RANK])?,
        activities: scores(game, &names.activities, [SCORE, SCORE_RANK])?,
        bosses: scores(game, &names.bosses, [SCORE, SCORE_RANK])?,
    })
}

fn status(game: &Game) -> Option<i32> {
    let mut ask = Ask::default();
    ask.number(|code| {
        code.run(STATUS);
    });
    Some(game.ask(ask)?[0].int(0))
}

fn problem(game: &Game) -> String {
    let mut ask = Ask::default();
    ask.text(|code| {
        code.run(PROBLEM);
    });
    let said = game.ask(ask).and_then(|rows| rows.into_iter().next());
    said.map(|row| row.text().to_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "No hiscores were found for this player.".into())
}

fn start(game: &Game) {
    let (name, kind) = state(|state| {
        let types = state.names.as_ref().map(|names| &names.types);
        let kind = types.and_then(|types| Some(types.get(state.kind)?.id));
        (state.name.trim().to_owned(), kind.unwrap_or(0))
    });
    if name.is_empty() || status(game) == Some(LOADING) {
        return;
    }
    let mut code = Code::default();
    code.run(FORGET)
        .int(PLAYERS)
        .run(SET_SOURCE)
        .string(&name)
        .int(kind)
        .run(LOOK_UP);
    game.run(code);
    state(|state| {
        state.shown = Shown::Loading;
        state.next = now_ms() + POLL_MS;
    });
}

pub fn supported() -> bool {
    state(|state| {
        state.works = state.works.or_else(|| unchanged(&SCRIPTS));
        state.works == Some(true)
    })
}

pub fn look_up(name: String) {
    state(|state| state.name = name);
    later(start);
}

fn ranked(rank: i32) -> String {
    match rank {
        1.. => grouped(rank.into()),
        _ => "Unranked".into(),
    }
}

fn skill_entry(score: &Score) -> Entry {
    let level = match score.value {
        1.. => level_at(score.value).to_string(),
        _ => "--".into(),
    };
    Entry {
        sprite: score.of.icon,
        text: level,
        about: format!(
            "{}\nRank: {}\nXP: {}",
            score.of.name,
            ranked(score.rank),
            grouped(score.value.into())
        ),
    }
}

fn score_entry(score: &Score) -> Entry {
    Entry {
        sprite: score.of.icon,
        text: scored(score.value),
        about: format!(
            "{}\nRank: {}\nScore: {}",
            score.of.name,
            ranked(score.rank),
            grouped(score.value.into())
        ),
    }
}

fn totals(player: &Player) -> [Entry; 2] {
    let level = |id: i32| {
        let score = player.skills.iter().find(|score| score.of.id == id);
        score.map_or(1, |score| level_at(score.value))
    };
    let combat = combat_level(level);
    let total: i32 = player
        .skills
        .iter()
        .map(|score| level_at(score.value))
        .sum();
    let xp: i64 = player
        .skills
        .iter()
        .map(|score| i64::from(score.value))
        .sum();
    [
        Entry {
            sprite: COMBAT_ICON,
            text: format!("{combat:.0}", combat = combat.floor()),
            about: format!("Combat\nExact level: {combat:.2}"),
        },
        Entry {
            sprite: TOTAL_ICON,
            text: total.to_string(),
            about: format!(
                "Overall\nRank: {}\nXP: {}",
                ranked(player.rank),
                grouped(xp)
            ),
        },
    ]
}

fn draw_player(panel: &mut Panel, player: &Player, closed: [bool; 3]) {
    let entries = |scores: &[Score], entry: fn(&Score) -> Entry| -> Vec<Entry> {
        scores.iter().map(entry).collect()
    };
    let sections = [
        (
            "Skills",
            entries(&player.skills, skill_entry),
            totals(player).into(),
        ),
        (
            "Activities",
            entries(&player.activities, score_entry),
            Vec::new(),
        ),
        ("Bosses", entries(&player.bosses, score_entry), Vec::new()),
    ];
    for (index, (title, entries, totals)) in sections.iter().enumerate() {
        panel.section(title, !closed[index], entries, totals, move || {
            state(|state| state.closed[index] = !state.closed[index])
        });
    }
}

pub struct Hiscores;

impl Plugin for Hiscores {
    fn name(&self) -> &str {
        NAME
    }

    fn icon(&self) -> Picture<'_> {
        Picture::Game(SLOT)
    }

    fn update(&self, game: &Game) {
        if !supported() {
            return;
        }
        if let Some(on) = game.is_on(LOOKUP_ON_PLAYERS) {
            state(|state| state.on_players = on);
        }
        if state(|state| state.names.is_none()) {
            let names = names(game);
            state(|state| state.names = names);
        }
        let waiting =
            state(|state| matches!(state.shown, Shown::Loading) && now_ms() >= state.next);
        if !waiting {
            return;
        }
        let names = state(|state| {
            state.next = now_ms() + POLL_MS;
            state.names.clone()
        });
        let shown = match (status(game), names) {
            (Some(LOADED), Some(names)) => player(game, &names).map(Shown::Player),
            (Some(FAILED), _) => Some(Shown::Problem(problem(game))),
            _ => None,
        };
        if let Some(shown) = shown {
            state(|state| state.shown = shown);
        }
    }

    fn title(&self, panel: &mut Panel) {
        panel.use_scores_layout();
    }

    fn draw(&self, panel: &mut Panel) {
        let (works, names, name, kind, closed, on, shown) = state(|state| {
            (
                state.works,
                state.names.clone(),
                state.name.clone(),
                state.kind,
                state.closed,
                state.on_players,
                state.shown.clone(),
            )
        });
        if works == Some(false) {
            panel.unsupported();
            return;
        }
        let Some(names) = names else {
            panel.label("Loading...");
            return;
        };
        panel.inset(5);
        let types: Vec<_> = names
            .types
            .iter()
            .map(|kind| (kind.name.as_str(), Some(kind.icon)))
            .collect();
        panel.picker(
            "Hiscores type",
            &types,
            kind,
            |picked| state(|state| state.kind = picked),
            || settings_link::open("Hiscores"),
        );
        panel.gap(10);
        panel.name_box(
            "Player name",
            &name,
            LONGEST_NAME,
            |typed| state(|state| typed.clone_into(&mut state.name)),
            || later(start),
        );
        panel.gap(11);
        let on = if on {
            "<col=00ff00>Enabled"
        } else {
            "<col=ff0000>Disabled"
        };
        panel.form_button(
            &Face::text(format!("In-world lookup: {on}")),
            "In-world lookup",
            || settings_link::open("Hiscores"),
        );
        panel.gap(10);
        match shown {
            Shown::Nothing => {}
            Shown::Loading => panel.label("Loading..."),
            Shown::Problem(problem) => panel.paragraph(Label::new(problem)),
            Shown::Player(player) => {
                panel.inset(-5);
                draw_player(panel, &player, closed);
            }
        }
    }
}
