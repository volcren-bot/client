use std::time::Duration;

#[derive(Clone)]
pub struct SkillXp {
    pub name: String,
    pub level: i64,
    pub xp: i64,
}

#[derive(Default)]
pub struct XpTracker {
    first: Vec<SkillXp>,
    latest: Vec<SkillXp>,
}

pub struct XpRow {
    pub name: String,
    pub level: i64,
    pub gained: i64,
    pub per_hour: Option<i64>,
    pub to_level: Option<Duration>,
}

pub fn xp_for_level(level: i64) -> i64 {
    let points: f64 = (1..level)
        .map(|l| (l as f64 + 300.0 * 2f64.powf(l as f64 / 7.0)).floor())
        .sum();
    (points / 4.0).floor() as i64
}

pub fn skill_sprite(name: &str) -> Option<i32> {
    Some(match name {
        "Attack" => 197,
        "Strength" => 198,
        "Defence" => 199,
        "Ranged" => 200,
        "Prayer" => 201,
        "Magic" => 202,
        "Hitpoints" => 203,
        "Agility" => 204,
        "Herblore" => 205,
        "Thieving" => 206,
        "Crafting" => 207,
        "Fletching" => 208,
        "Mining" => 209,
        "Smithing" => 210,
        "Fishing" => 211,
        "Cooking" => 212,
        "Firemaking" => 213,
        "Woodcutting" => 214,
        "Runecraft" => 215,
        "Slayer" => 216,
        "Farming" => 217,
        "Hunter" => 220,
        "Construction" => 221,
        "Sailing" => 228,
        _ => return None,
    })
}

impl XpTracker {
    pub fn is_empty(&self) -> bool {
        self.first.is_empty()
    }

    pub fn level_ups(&self, skills: &[SkillXp]) -> Vec<(String, i64)> {
        skills
            .iter()
            .filter_map(|skill| {
                let before = self
                    .latest
                    .iter()
                    .find(|before| before.name == skill.name)?;
                (skill.level > before.level && skill.xp > before.xp)
                    .then(|| (skill.name.clone(), skill.level))
            })
            .collect()
    }

    pub fn level(&self, name: &str) -> Option<i64> {
        let skill = self.latest.iter().find(|skill| skill.name == name)?;
        Some(skill.level)
    }

    pub fn update(&mut self, skills: Vec<SkillXp>) {
        for skill in &skills {
            if !self.first.iter().any(|first| first.name == skill.name) {
                self.first.push(skill.clone());
            }
        }
        self.latest = skills;
    }

    fn gains(&self) -> impl Iterator<Item = (&SkillXp, i64)> {
        self.latest.iter().filter_map(|skill| {
            let first = self.first.iter().find(|first| first.name == skill.name)?;
            let gained = skill.xp - first.xp;
            (gained > 0).then_some((skill, gained))
        })
    }

    pub fn total(&self) -> i64 {
        self.gains().map(|(_, gained)| gained).sum()
    }

    pub fn rows(&self, time: Duration) -> Vec<XpRow> {
        let hours = time.as_secs_f64() / 3600.0;
        let mut rows: Vec<XpRow> = self
            .gains()
            .map(|(skill, gained)| {
                let per_hour = (hours > 0.0).then(|| (gained as f64 / hours).round() as i64);
                let to_level = per_hour
                    .filter(|&rate| rate > 0 && skill.level < 99)
                    .map(|rate| {
                        let missing = (xp_for_level(skill.level + 1) - skill.xp).max(0) as f64;
                        Duration::from_secs_f64(missing / rate as f64 * 3600.0)
                    });
                XpRow {
                    name: skill.name.clone(),
                    level: skill.level,
                    gained,
                    per_hour,
                    to_level,
                }
            })
            .collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.gained));
        rows
    }
}

pub fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub fn duration(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(name: &str, level: i64, xp: i64) -> SkillXp {
        SkillXp {
            name: name.into(),
            level,
            xp,
        }
    }

    #[test]
    fn level_table_matches_the_game() {
        assert_eq!(xp_for_level(1), 0);
        assert_eq!(xp_for_level(2), 83);
        assert_eq!(xp_for_level(92), 6_517_253);
        assert_eq!(xp_for_level(99), 13_034_431);
    }

    #[test]
    fn every_skill_has_its_own_icon() {
        let sprites: std::collections::BTreeSet<i32> = ipc::state::SKILL_NAMES
            .iter()
            .map(|name| skill_sprite(name).unwrap_or_else(|| panic!("{name} has no icon")))
            .collect();
        assert_eq!(sprites.len(), ipc::state::SKILL_NAMES.len());
    }

    #[test]
    fn tracks_gains_from_the_first_snapshot() {
        let mut tracker = XpTracker::default();
        assert!(tracker.is_empty());
        tracker.update(vec![
            skill("Fishing", 70, 737_627),
            skill("Attack", 50, 100),
        ]);
        assert!(tracker.rows(Duration::from_secs(60)).is_empty());
        tracker.update(vec![
            skill("Fishing", 70, 747_627),
            skill("Attack", 50, 100),
        ]);
        assert_eq!(tracker.rows(Duration::ZERO)[0].per_hour, None);
        assert_eq!(
            tracker.rows(Duration::from_secs(7200))[0].per_hour,
            Some(5_000)
        );
        let rows = tracker.rows(Duration::from_secs(3600));
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].gained, rows[0].per_hour), (10_000, Some(10_000)));
        assert_eq!(tracker.total(), 10_000);
        let missing = xp_for_level(71) - 747_627;
        assert_eq!(
            rows[0].to_level.unwrap().as_secs(),
            (missing as f64 / 10_000.0 * 3600.0) as u64
        );
        tracker = Default::default();
        assert!(tracker.is_empty());
    }

    #[test]
    fn level_ups_need_a_level_and_xp_rise_since_the_last_read() {
        let mut tracker = XpTracker::default();
        assert!(
            tracker
                .level_ups(&[skill("Mining", 70, 737_627)])
                .is_empty()
        );
        tracker.update(vec![skill("Mining", 69, 737_000), skill("Attack", 50, 100)]);
        assert_eq!(
            tracker.level_ups(&[skill("Mining", 70, 737_627), skill("Attack", 50, 200)]),
            vec![("Mining".to_owned(), 70)]
        );
        assert!(
            tracker
                .level_ups(&[skill("Mining", 70, 737_000)])
                .is_empty()
        );
    }

    #[test]
    fn formats() {
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(-5), "-5");
        assert_eq!(duration(Duration::from_secs(3725)), "1:02:05");
    }
}
