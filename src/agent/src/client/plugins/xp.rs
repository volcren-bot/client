use std::sync::{Mutex, PoisonError};

use super::{
    controls::Face,
    format::{duration, tracked},
    game::{later, Ask, Game},
    panel::{Panel, Tracker, TrackerBar},
    run_xp::{self, Experience, Gain},
    runs::Run,
    script::{op, Code},
    skills::{name, sprite, virtual_level_at, xp_at, LAST_VIRTUAL_LEVEL, SKILLS},
    strip::{now_ms, unchanged},
    Picture, Plugin,
};

const SLOT: i32 = 0;
const REFRESH_MS: u64 = 600;
const CYCLES_PER_SECOND: i64 = 50;
const CYCLE_MS: i64 = 20;
const CLOCK_SLACK_MS: i64 = 2000;
const SHORTEST_CYCLES: i64 = 3000;
const CYCLES_PER_HOUR: i64 = 180_000;
const MOST_XP: i32 = 200_000_000;
const OVERALL: i32 = -1;

const PLACE: i32 = 5383;
const TRAINED: i32 = 5392;
const START: i32 = 5386;
const LAST: i32 = 5388;
const PAUSED: i32 = 5394;
const GOAL: i32 = 1002;
const ACTIONS_LEFT: i32 = 5379;
const KILLS_LEFT: i32 = 5380;
const CLOSE: i32 = 5466;
const CLOSE_OTHERS: i32 = 5455;
const SET_PAUSED: i32 = 5395;
const NO_KILLS: i32 = -1;
const UNKNOWN_KILLS: i32 = -2;
const OVERALL_ICON: i32 = 222;
const GAP: i32 = 2;
const RUN_GAP: i32 = 46;
const LONGEST_WAIT: i64 = 100 * 3600;

const SCRIPTS: [(i32, u64); 13] = [
    (run_xp::STATS_CHANGED, 0x251d_88e4_ef10_9de7),
    (run_xp::GOAL_CHANGED, 0x256e_5174_4144_3adb),
    (PLACE, 0x84df_8e7d_d900_111b),
    (TRAINED, 0x0820_4130_9dcb_c52f),
    (START, 0xc1ec_c0cd_a8f0_de96),
    (LAST, 0x48a5_78ab_3778_b959),
    (PAUSED, 0xc3e3_9884_16e0_c6ea),
    (CLOSE, 0x3667_6209_a7ec_ad64),
    (SET_PAUSED, 0x1d1b_5bba_d70f_3eea),
    (CLOSE_OTHERS, 0x7822_c1d1_36d2_cde2),
    (GOAL, 0x2d2f_3f8a_742b_d339),
    (ACTIONS_LEFT, 0x6e58_dba4_f634_087d),
    (KILLS_LEFT, 0x69aa_d2b1_aea6_d304),
];

static STATE: Mutex<State> = Mutex::new(State {
    works: None,
    seen: None,
    next: 0,
    version: None,
    selected: None,
});

struct State {
    works: Option<bool>,
    seen: Option<Seen>,
    next: u64,
    version: Option<u32>,
    selected: Option<i32>,
}

#[derive(Clone, Default)]
struct Seen {
    overall: Track,
    skills: Vec<Skill>,
    run: Vec<Skill>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Track {
    trained: i32,
    start: i32,
    last: i32,
    paused: bool,
    began: i64,
}

#[derive(Clone, Copy, Debug)]
struct Skill {
    id: i32,
    place: i32,
    track: Track,
    from: i32,
    target: i32,
    aim: Aim,
    left: Left,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Aim {
    #[default]
    Level,
    Goal,
    Done,
    Cap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Left {
    Kills(Option<i32>),
    Actions(Option<i32>),
}

impl Track {
    fn gained(self) -> i64 {
        i64::from(self.last) - i64::from(self.start)
    }

    fn per_hour(self) -> i64 {
        if self.trained < 0 {
            return 0;
        }
        self.gained() * CYCLES_PER_HOUR / i64::from(self.trained).max(SHORTEST_CYCLES)
    }

    fn seconds(self, now: u64) -> i64 {
        if self.paused || self.trained < 0 {
            return i64::from(self.trained.max(0)) / CYCLES_PER_SECOND;
        }
        (now as i64 - self.began).max(0) / 1000
    }

    fn keep_time(&mut self, before: Option<Self>, now: u64) {
        let exact = now as i64 - i64::from(self.trained.max(0)) * CYCLE_MS;
        self.began = before
            .filter(|before| !before.paused && before.trained >= 0)
            .map(|before| before.began)
            .filter(|began| (began - exact).abs() <= CLOCK_SLACK_MS)
            .unwrap_or(exact);
    }
}

impl Skill {
    fn aim(&mut self, [from, to]: [i32; 2]) {
        let xp = self.track.last;
        let level = virtual_level_at(xp);
        (self.aim, self.from, self.target) = if xp >= MOST_XP || to > 0 && xp >= to {
            (Aim::Done, 0, 0)
        } else if to > 0 {
            (Aim::Goal, from.clamp(0, xp), to)
        } else if level < LAST_VIRTUAL_LEVEL {
            (Aim::Level, xp_at(level), xp_at(level + 1))
        } else {
            (Aim::Cap, xp_at(LAST_VIRTUAL_LEVEL), MOST_XP)
        };
    }

    fn share(&self) -> f32 {
        if self.aim == Aim::Done {
            return 1.0;
        }
        let whole = i64::from(self.target) - i64::from(self.from);
        let done = i64::from(self.track.last) - i64::from(self.from);
        done as f32 / whole.max(1) as f32
    }

    fn missing(&self) -> Option<i64> {
        let missing = i64::from(self.target) - i64::from(self.track.last);
        (self.aim != Aim::Done).then_some(missing)
    }

    fn until(&self) -> &'static str {
        if self.aim == Aim::Level {
            "Lvl"
        } else {
            "Goal"
        }
    }

    fn seconds_left(&self) -> Option<i64> {
        let rate = self.track.per_hour();
        self.missing()
            .filter(|_| rate > 0)
            .map(|missing| missing * 3600 / rate)
    }

    fn tracker(&self) -> Tracker {
        let level = virtual_level_at(self.track.last);
        let named = |xp: i32, other: &str| {
            let level = virtual_level_at(xp);
            if xp_at(level) == xp {
                format!("Lvl. {level}")
            } else {
                other.to_owned()
            }
        };
        let [from, to] = match self.aim {
            Aim::Level => [format!("Lvl. {level}"), format!("Lvl. {}", level + 1)],
            Aim::Goal => [named(self.from, "Start"), named(self.target, "Goal")],
            Aim::Done => [String::new(), String::new()],
            Aim::Cap => [format!("Lvl. {level}"), "Max!".into()],
        };
        let middle = if self.track.paused {
            "Paused.".into()
        } else if self.aim == Aim::Done {
            "Done!".into()
        } else {
            format!("{:.2}%", (self.share() * 10_000.0).floor() / 100.0)
        };
        let until = self.until();
        let (what, left) = match self.left {
            Left::Kills(left) => ("Kills", left),
            Left::Actions(left) => ("Acts", left),
        };
        let left = left.map_or(String::new(), |left| tracked(left.into()));
        let missing = self.missing().map_or("Done!".into(), tracked);
        Tracker {
            name: format!("{} Tracker", name(self.id)),
            sprite: sprite(self.id),
            left: [
                ["XP/Hr:".into(), tracked(self.track.per_hour())],
                [format!("XP>{until}:"), missing],
            ],
            below: None,
            right: Some([
                ["XP Gained:".into(), tracked(self.track.gained())],
                [format!("{what}>{until}:"), left],
            ]),
            bar: Some(TrackerBar {
                share: self.share(),
                done: self.aim == Aim::Done,
                texts: [from, middle, to],
            }),
        }
    }
}

impl Seen {
    fn keep_time(&mut self, before: Option<&Self>, now: u64) {
        self.overall.keep_time(before.map(|seen| seen.overall), now);
        for skill in &mut self.skills {
            let before = before
                .and_then(|seen| seen.skills.iter().find(|other| other.id == skill.id))
                .map(|other| other.track);
            skill.track.keep_time(before, now);
        }
    }
}

fn state<T>(with: impl FnOnce(&mut State) -> T) -> T {
    with(&mut STATE.lock().unwrap_or_else(PoisonError::into_inner))
}

fn ask_track(ask: &mut Ask, stat: i32) {
    ask.row(5, 0, |code| {
        for script in [PLACE, TRAINED, START, LAST, PAUSED] {
            code.int(stat).op(op::CALL, script);
        }
    });
}

fn read(game: &Game) -> Option<Seen> {
    let stats: Vec<i32> = std::iter::once(OVERALL).chain(0..SKILLS).collect();
    let rows = game.ask_each(&stats, |ask, &stat| ask_track(ask, stat))?;
    let tracks = rows.iter().map(|row| Track {
        trained: row.int(1),
        start: row.int(2),
        last: row.int(3),
        paused: row.int(4) == 1,
        began: 0,
    });
    let mut all = stats.iter().zip(rows.iter()).zip(tracks);
    let overall = all.next()?.1;
    let mut skills: Vec<Skill> = all
        .filter(|((_, row), track)| row.int(0) > 0 && track.trained >= 0)
        .map(|((&id, row), track)| Skill {
            id,
            place: row.int(0),
            track,
            from: 0,
            target: 0,
            aim: Aim::default(),
            left: Left::Actions(None),
        })
        .collect();
    skills.sort_by_key(|skill| skill.place);
    let gains = run_xp::shown().map_or_else(Vec::new, |run| run.gains.gains());
    let mut run: Vec<Skill> = gains.iter().map(run_skill).collect();
    aim_all(game, &mut skills)?;
    aim_all(game, &mut run)?;
    Some(Seen {
        overall,
        skills,
        run,
    })
}

fn read_times(game: &Game, seen: &mut Seen) -> Option<()> {
    let mut tracks: Vec<(i32, &mut Track)> = std::iter::once((OVERALL, &mut seen.overall))
        .chain(
            seen.skills
                .iter_mut()
                .map(|skill| (skill.id, &mut skill.track)),
        )
        .collect();
    let times = game.ask_each(&tracks, |ask, (stat, _)| {
        ask.number(|code| {
            code.int(*stat).op(op::CALL, TRAINED);
        });
    })?;
    for ((_, track), time) in tracks.iter_mut().zip(times) {
        track.trained = time.int(0);
    }
    Some(())
}

fn aim_all(game: &Game, skills: &mut [Skill]) -> Option<()> {
    if skills.is_empty() {
        return Some(());
    }
    let goals = game.ask_each(skills, |ask, skill| {
        ask.row(2, 0, |code| {
            code.int(skill.id).op(op::CALL, GOAL);
        });
    })?;
    for (skill, goal) in skills.iter_mut().zip(goals) {
        skill.aim([goal.int(0), goal.int(1)]);
    }
    let left = game.ask_each(skills, |ask, skill| {
        ask.row(2, 0, |code| {
            for script in [KILLS_LEFT, ACTIONS_LEFT] {
                code.ints(&[skill.id, skill.target]).op(op::CALL, script);
            }
        });
    })?;
    for (skill, left) in skills.iter_mut().zip(left) {
        skill.left = match (left.int(0), left.int(1)) {
            (kills @ 0.., _) => Left::Kills(Some(kills)),
            (UNKNOWN_KILLS, _) => Left::Kills(None),
            (NO_KILLS, actions @ 0..) => Left::Actions(Some(actions)),
            _ => Left::Actions(None),
        };
    }
    Some(())
}

fn change(edit: impl FnOnce(&mut Code) + Send + 'static) {
    later(move |game| {
        let mut code = Code::default();
        edit(&mut code);
        game.run(code);
        state(|state| {
            state.next = 0;
            state.version = None;
        });
    });
}

fn pause(stats: std::ops::Range<i32>, paused: bool) {
    change(move |code| {
        for stat in stats {
            code.ints(&[stat, paused.into()]).op(op::CALL, SET_PAUSED);
        }
    });
}

fn close_others(stat: i32) {
    change(move |code| {
        code.ints(&[stat, 1]).op(op::CALL, CLOSE_OTHERS);
    });
}

fn close(stat: i32) {
    change(move |code| {
        code.int(stat).op(op::CALL, CLOSE);
    });
}

fn pause_name(paused: bool) -> &'static str {
    if paused {
        "Resume"
    } else {
        "Pause"
    }
}

fn select(stat: i32, selected: bool) {
    state(|state| state.selected = (!selected).then_some(stat));
}

fn run_skill(gain: &Gain) -> Skill {
    Skill {
        id: gain.skill,
        place: 0,
        track: Track {
            trained: 0,
            start: gain.from,
            last: gain.to,
            paused: false,
            began: 0,
        },
        from: 0,
        target: 0,
        aim: Aim::default(),
        left: Left::Actions(None),
    }
}

fn total_tracker(rate: String, gained: i64) -> Tracker {
    Tracker {
        name: "All Trackers".into(),
        sprite: OVERALL_ICON,
        left: [
            ["Total XP/Hr:".into(), rate],
            ["Total XP Gained:".into(), tracked(gained)],
        ],
        right: None,
        below: None,
        bar: None,
    }
}

fn draw_run(panel: &mut Panel, run: &Run<Experience>, skills: &[Skill]) {
    let seconds = run.seconds();
    let total: i64 = skills.iter().map(|skill| skill.track.gained()).sum();
    let what = if run.ended() { "Stopped" } else { "Script" };
    panel.heading(what, &duration(seconds));
    panel.gap(GAP);
    let rate = total * 3600 / seconds.max(SHORTEST_CYCLES / CYCLES_PER_SECOND);
    panel.tracker_row(&total_tracker(tracked(rate), total));
    for skill in skills {
        let mut skill = *skill;
        skill.track.trained = (seconds * CYCLES_PER_SECOND) as i32;
        let left = match skill.seconds_left() {
            Some(LONGEST_WAIT..) => ">99h".into(),
            Some(left) => duration(left),
            None => "-".into(),
        };
        let mut tracker = skill.tracker();
        tracker.below = Some([format!("Time>{}:", skill.until()), left]);
        panel.tracker_row(&tracker);
    }
    if run.ended() {
        panel.gap(GAP);
        panel.button(Face::text("Dismiss"), "Dismiss", run_xp::dismiss);
    }
    panel.gap(RUN_GAP);
}

fn draw_overall(panel: &mut Panel, overall: Track, selected: bool) {
    let paused = overall.paused;
    let rate = if paused {
        "Paused.".into()
    } else {
        tracked(overall.per_hour())
    };
    panel.heading("Session", &duration(overall.seconds(now_ms())));
    panel.gap(GAP);
    let tracker = total_tracker(rate, overall.gained());
    panel.tracker(&tracker, move || select(OVERALL, selected));
    if !selected {
        return;
    }
    panel.gap(4);
    panel.columns(2, |panel, column| {
        if column == 0 {
            let name = pause_name(paused);
            panel.button(Face::text(name), name, move || {
                pause(OVERALL..SKILLS, !paused)
            });
        } else {
            panel.button(Face::text("Reset all"), "Reset all", || {
                close_others(OVERALL)
            });
        }
    });
}

fn draw_skill(panel: &mut Panel, skill: &Skill, selected: bool) {
    let id = skill.id;
    panel.tracker(&skill.tracker(), move || select(id, selected));
    if !selected {
        return;
    }
    panel.value("Time", &duration(skill.track.seconds(now_ms())));
    if let Some(left) = skill.seconds_left() {
        panel.value("Time left", &duration(left));
    }
    panel.gap(4);
    let paused = skill.track.paused;
    panel.columns(3, |panel, column| match column {
        0 => {
            let name = pause_name(paused);
            panel.button(Face::text(name), name, move || pause(id..id + 1, !paused));
        }
        1 => panel.button(Face::text("Close"), "Close", move || close(id)),
        _ => panel.button(Face::text("Only this"), "Close all others", move || {
            close_others(id)
        }),
    });
}

pub struct XpTracker;

impl Plugin for XpTracker {
    fn name(&self) -> &str {
        "XP Tracker"
    }

    fn icon(&self) -> Picture<'_> {
        Picture::Game(SLOT)
    }

    fn title(&self, panel: &mut Panel) {
        panel.use_whole_width();
    }

    fn update(&self, game: &Game) {
        let version = run_xp::version();
        let (seen, stale) = state(|state| {
            state.works = state.works.or_else(|| unchanged(&SCRIPTS));
            let stale = state.version != Some(version);
            let due = now_ms() >= state.next || stale && state.version.is_some();
            let due = due && state.works == Some(true);
            (due.then(|| state.seen.clone()), stale)
        });
        let Some(seen) = seen else {
            return;
        };
        let mut now_seen = match &seen {
            Some(seen) if !stale => {
                let mut seen = seen.clone();
                read_times(game, &mut seen).map(|()| seen)
            }
            _ => read(game),
        };
        if let Some(now_seen) = &mut now_seen {
            now_seen.keep_time(seen.as_ref(), now_ms());
        }
        state(|state| {
            state.next = now_ms() + REFRESH_MS;
            state.version = now_seen.as_ref().map(|_| version);
            state.seen = now_seen;
        });
    }

    fn draw(&self, panel: &mut Panel) {
        let (works, seen, selected) =
            state(|state| (state.works, state.seen.clone(), state.selected));
        if works == Some(false) {
            panel.unsupported();
            return;
        }
        let Some(seen) = seen else {
            panel.label("Loading...");
            return;
        };
        if let Some(run) = run_xp::shown() {
            draw_run(panel, &run, &seen.run);
        }
        draw_overall(panel, seen.overall, selected == Some(OVERALL));
        for skill in &seen.skills {
            draw_skill(panel, skill, selected == Some(skill.id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(last: i32) -> Skill {
        Skill {
            id: 0,
            place: 1,
            track: Track {
                trained: 90_000,
                start: last - 500,
                last,
                paused: false,
                began: 0,
            },
            from: 0,
            target: 0,
            aim: Aim::default(),
            left: Left::Actions(None),
        }
    }

    #[test]
    fn rates_count_the_time_trained() {
        assert_eq!(skill(1000).track.per_hour(), 1000);
        let paused = Track {
            paused: true,
            ..skill(1000).track
        };
        assert_eq!(paused.seconds(0), 1800);
        let fresh = Track {
            trained: -1,
            ..Track::default()
        };
        assert_eq!((fresh.per_hour(), fresh.seconds(5000)), (0, 0));
    }

    #[test]
    fn the_clock_runs_evenly_between_the_games_updates() {
        let track = |trained| Track {
            trained,
            ..Track::default()
        };
        let mut first = track(500);
        first.keep_time(None, 100_000);
        assert_eq!([100_000, 101_000].map(|now| first.seconds(now)), [10, 11]);
        let mut next = track(560);
        next.keep_time(Some(first), 101_900);
        assert_eq!(next.began, first.began);
        let mut earlier = track(90_000);
        earlier.keep_time(None, 1000);
        assert_eq!(earlier.seconds(2000), 1801);
        let mut reset = track(0);
        reset.keep_time(Some(next), 102_000);
        assert_eq!(reset.seconds(102_000), 0);
    }

    #[test]
    fn a_skill_aims_for_its_goal_then_the_next_level_then_the_cap() {
        let mut near = skill(1000);
        near.aim([0, 0]);
        assert_eq!((near.aim, near.target), (Aim::Level, 1154));
        near.aim([500, 2000]);
        assert_eq!((near.aim, near.from, near.target), (Aim::Goal, 500, 2000));
        assert_eq!(near.missing(), Some(1000));
        near.aim([500, 900]);
        assert_eq!((near.aim, near.share()), (Aim::Done, 1.0));
        let mut high = skill(20_000_000);
        high.aim([0, 0]);
        assert_eq!((high.aim, high.target), (Aim::Level, xp_at(104)));
        let mut capped = skill(190_000_000);
        capped.aim([0, 0]);
        assert_eq!((capped.aim, capped.target), (Aim::Cap, MOST_XP));
        let mut done = skill(MOST_XP);
        done.aim([0, 0]);
        assert_eq!((done.aim, done.missing()), (Aim::Done, None));
    }
}
