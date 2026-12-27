use std::time::Duration;

#[derive(Clone)]
pub struct SkillXp {
    pub name: String,
    pub level: i64,
    pub xp: i64,
}

#[derive(Default)]
pub struct Skills {
    latest: Vec<SkillXp>,
}

impl Skills {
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
        self.latest = skills;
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
    fn level_ups_need_a_level_and_xp_rise_since_the_last_read() {
        let mut tracker = Skills::default();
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
