use std::sync::{Mutex, MutexGuard, PoisonError};

use decode::account::{Page, WorldKind, WorldRow};

use super::{
    controls::{Face, Font, Image, Label},
    panel::{scroll_to_top, Panel},
};

const GAP: i32 = 4;
const FLAG: [i32; 2] = [30, 15];
const STAR: [i32; 2] = [16, 16];
const LONGEST_SEARCH: usize = 30;

type Shows = fn(&WorldRow) -> bool;

const TYPES: [(&str, Shows); 6] = [
    ("All types", |_| true),
    ("Members", |world| world.members),
    ("Free", |world| !world.members),
    ("Total level", |world| world.kind == WorldKind::TotalLevel),
    ("Dangerous", |world| world.kind == WorldKind::Dangerous),
    ("Game modes", |world| world.kind == WorldKind::GameMode),
];

static FILTER: Mutex<Filter> = Mutex::new(Filter {
    region: None,
    kind: 0,
    search: String::new(),
});

struct Filter {
    region: Option<u8>,
    kind: usize,
    search: String,
}

impl Filter {
    fn shows(&self, world: &WorldRow) -> bool {
        let search = self.search.trim().to_lowercase();
        self.region.is_none_or(|region| world.region == region)
            && TYPES[self.kind].1(world)
            && (world.id.to_string().starts_with(&search)
                || world.activity.to_lowercase().contains(&search))
    }
}

fn filter() -> MutexGuard<'static, Filter> {
    FILTER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn change(edit: impl FnOnce(&mut Filter)) {
    edit(&mut filter());
    scroll_to_top();
}

fn barred_by(world: &WorldRow) -> Option<String> {
    world.barred.then(|| {
        if world.total_level > 0 {
            let members = if world.members { "Members only. " } else { "" };
            format!("{members}Needs a total level of {}.", world.total_level)
        } else {
            "Needs membership.".into()
        }
    })
}

pub fn draw(panel: &mut Panel, page: &Page, turn: fn(Vec<i32>, bool)) {
    if page.worlds.is_empty() {
        panel.paragraph(Label::new("The game hasn't sent its list of worlds yet."));
        return;
    }
    let regions: Vec<u8> = (0..page.regions.len() as u8)
        .filter(|region| page.worlds.iter().any(|world| world.region == *region))
        .collect();
    let (region, kind, search) = {
        let filter = filter();
        (filter.region, filter.kind, filter.search.clone())
    };
    panel.columns(2, |panel, column| {
        if column == 0 {
            let options: Vec<&str> = std::iter::once("All regions")
                .chain(
                    regions
                        .iter()
                        .map(|&at| page.regions[at as usize].label.as_str()),
                )
                .collect();
            let picked = regions.iter().position(|&at| Some(at) == region);
            let regions = regions.clone();
            panel.dropdown(
                "Region",
                &options,
                picked.map_or(0, |at| at + 1),
                move |at| {
                    change(|filter| filter.region = at.checked_sub(1).map(|at| regions[at]));
                },
            );
        } else {
            panel.dropdown("Type", &TYPES.map(|(name, _)| name), kind, |at| {
                change(|filter| filter.kind = at);
            });
        }
    });
    panel.short_edit("World or activity", &search, LONGEST_SEARCH, |typed| {
        change(|filter| typed.clone_into(&mut filter.search));
    });
    panel.gap(GAP * 2);
    let shown: Vec<&WorldRow> = {
        let filter = filter();
        page.worlds
            .iter()
            .filter(|world| filter.shows(world))
            .collect()
    };
    let on = shown.iter().filter(|world| world.on).count();
    let barred = shown.iter().filter(|world| world.barred).count();
    let mut counts = format!("{} shown, {on} on", shown.len());
    if barred > 0 {
        counts.push_str(&format!(", {barred} unavailable"));
    }
    panel.label(Label::new(counts).font(Font::Small));
    panel.gap(GAP);
    if shown.is_empty() {
        return;
    }
    let usable = shown.iter().filter(|world| !world.barred);
    let ids: Vec<i32> = usable.map(|world| world.id).collect();
    panel.columns(2, |panel, column| {
        let (name, on) = [("Turn all on", true), ("Turn all off", false)][column as usize];
        let ids = ids.clone();
        panel.button(Face::text(name), name, move || turn(ids.clone(), on));
        panel.tooltip("Changes only the worlds shown below.");
    });
    let room = panel.room();
    panel.boxed("", Some(room), |panel| {
        for world in &shown {
            let flag = page.regions.get(world.region as usize);
            let flag = flag.map_or(-1, |region| region.flag);
            let (id, on) = (world.id, world.on);
            panel.check_row(
                [Image::game(world.star, STAR), Image::game(flag, FLAG)],
                [&id.to_string(), &world.activity],
                on,
                barred_by(world).as_deref(),
                move |on| turn(vec![id], on),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_world_shows_when_every_filter_fits() {
        let world = WorldRow {
            id: 420,
            region: 3,
            star: 1131,
            members: true,
            kind: WorldKind::TotalLevel,
            activity: "1500 skill total".into(),
            total_level: 1500,
            on: false,
            barred: false,
        };
        let shows = |region, kind, search: &str| {
            let search = search.to_owned();
            Filter {
                region,
                kind,
                search,
            }
            .shows(&world)
        };
        assert!(shows(None, 0, "") && shows(Some(3), 3, "42") && shows(None, 1, "SKILL "));
        assert!(!shows(Some(2), 0, "") && !shows(None, 2, "") && !shows(None, 0, "20"));
    }
}
