pub const SKILLS: i32 = NAMES.len() as i32;
pub const LAST_LEVEL: i32 = 99;
pub const LAST_VIRTUAL_LEVEL: i32 = 126;

const NAMES: [(&str, i32); 24] = [
    ("Attack", 197),
    ("Defence", 199),
    ("Strength", 198),
    ("Hitpoints", 203),
    ("Ranged", 200),
    ("Prayer", 201),
    ("Magic", 202),
    ("Cooking", 212),
    ("Woodcutting", 214),
    ("Fletching", 208),
    ("Fishing", 211),
    ("Firemaking", 213),
    ("Crafting", 207),
    ("Smithing", 210),
    ("Mining", 209),
    ("Herblore", 205),
    ("Agility", 204),
    ("Thieving", 206),
    ("Slayer", 216),
    ("Farming", 217),
    ("Runecraft", 215),
    ("Hunter", 220),
    ("Construction", 221),
    ("Sailing", 228),
];

fn skill(id: i32) -> Option<&'static (&'static str, i32)> {
    NAMES.get(usize::try_from(id).ok()?)
}

pub fn name(id: i32) -> &'static str {
    skill(id).map_or("Unknown", |(name, _)| name)
}

pub fn sprite(id: i32) -> i32 {
    skill(id).map_or(-1, |&(_, sprite)| sprite)
}

pub fn xp_at(level: i32) -> i32 {
    let points: f64 = (1..level)
        .map(|level| (f64::from(level) + 300.0 * 2f64.powf(f64::from(level) / 7.0)).floor())
        .sum();
    (points / 4.0).floor() as i32
}

pub fn level_at(xp: i32) -> i32 {
    virtual_level_at(xp).min(LAST_LEVEL)
}

pub fn virtual_level_at(xp: i32) -> i32 {
    (2..=LAST_VIRTUAL_LEVEL)
        .take_while(|&level| xp_at(level) <= xp)
        .last()
        .unwrap_or(1)
}

pub fn combat_level(level: impl Fn(i32) -> i32) -> f64 {
    let [attack, defence, strength, hitpoints, ranged, prayer, magic] =
        [0, 1, 2, 3, 4, 5, 6].map(|id| f64::from(level(id)));
    let base = (defence + hitpoints + (prayer / 2.0).floor()) / 4.0;
    let melee = attack + strength;
    let best = [ranged, magic]
        .map(|level| (level * 1.5).floor())
        .into_iter()
        .fold(melee, f64::max);
    base + best * 13.0 / 40.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_the_games_table() {
        assert_eq!([2, 50, 99].map(xp_at), [83, 101_333, 13_034_431]);
        assert_eq!(
            [0, 82, 83, 101_333, 200_000_000].map(level_at),
            [1, 1, 2, 50, 99]
        );
        assert_eq!(xp_at(LAST_VIRTUAL_LEVEL), 188_884_740);
        assert_eq!(virtual_level_at(200_000_000), LAST_VIRTUAL_LEVEL);
    }

    #[test]
    fn combat_levels_take_the_best_style() {
        assert_eq!(combat_level(|_| 99), 126.1);
        let new = |id| if id == 3 { 10 } else { 1 };
        assert_eq!(combat_level(new).floor(), 3.0);
    }
}
