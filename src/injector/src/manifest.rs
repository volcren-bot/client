use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const FILE_NAME: &str = "manifest.json";
pub const DEFAULT_FINISH_GRACE_MINUTES: u32 = 5;
pub const MAX_FINISH_GRACE_MINUTES: u32 = 120;
const MAX_GOALS: usize = 16;
const MAX_ANNOUNCED_DROPS: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Announcements {
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub drops: Vec<u32>,
    #[serde(default)]
    pub uniques: Vec<u32>,
}

impl Announcements {
    pub fn skill(&self, name: &str) -> bool {
        self.skills.iter().any(|skill| skill == name)
    }

    pub fn drop(&self, id: u32) -> bool {
        self.drops.contains(&id) || self.uniques.contains(&id)
    }

    fn validate(&mut self) -> Result<(), String> {
        for i in 0..self.skills.len() {
            let skill = &self.skills[i];
            let Some(name) = ipc::state::SKILL_NAMES
                .iter()
                .find(|name| name.eq_ignore_ascii_case(skill))
            else {
                return Err(format!(
                    "announcements: \"{skill}\" isn't a skill; skills are named as in the game, such as \"Mining\""
                ));
            };
            if self.skills[..i].iter().any(|listed| listed == name) {
                return Err(format!("announcements: \"{skill}\" is listed twice"));
            }
            self.skills[i] = (*name).to_owned();
        }
        validate_items("drops", &self.drops)?;
        validate_items("uniques", &self.uniques)?;
        if let Some(id) = self.drops.iter().find(|id| self.uniques.contains(id)) {
            return Err(format!("announcements: {id} is in both drops and uniques"));
        }
        Ok(())
    }
}

fn validate_items(key: &str, items: &[u32]) -> Result<(), String> {
    if items.len() > MAX_ANNOUNCED_DROPS {
        return Err(format!(
            "announcements: at most {MAX_ANNOUNCED_DROPS} {key}"
        ));
    }
    for (i, id) in items.iter().enumerate() {
        if !(1..=crate::form::ITEM_ID_MAX).contains(id) {
            return Err(format!(
                "announcements: {key} holds item ids from 1 to {}",
                crate::form::ITEM_ID_MAX
            ));
        }
        if items[..i].contains(id) {
            return Err(format!("announcements: {key} lists {id} twice"));
        }
    }
    Ok(())
}

fn default_grace() -> u32 {
    DEFAULT_FINISH_GRACE_MINUTES
}

fn default_auto_forward() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub queueable: bool,
    #[serde(default)]
    pub goals: Vec<Goal>,
    #[serde(default)]
    pub settings: Option<Value>,
    #[serde(default = "default_grace")]
    pub finish_grace_minutes: u32,
    #[serde(default = "default_auto_forward")]
    pub auto_forward: bool,
    #[serde(default)]
    pub announcements: Option<Announcements>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            queueable: false,
            goals: Vec::new(),
            settings: None,
            finish_grace_minutes: DEFAULT_FINISH_GRACE_MINUTES,
            auto_forward: true,
            announcements: None,
        }
    }
}

fn valid_goal_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 32
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl Manifest {
    pub fn parse(value: Value) -> Result<Self, String> {
        if value.is_null() {
            return Ok(Self::default());
        }
        if value
            .get("announcements")
            .is_some_and(|announcements| !announcements.is_object())
        {
            return Err(format!("{FILE_NAME}: announcements is an object"));
        }
        let mut manifest: Self =
            serde_json::from_value(value).map_err(|e| format!("{FILE_NAME}: {e}"))?;
        manifest
            .validate()
            .map_err(|e| format!("{FILE_NAME}: {e}"))?;
        Ok(manifest)
    }

    pub fn read(path: &Path) -> Result<Option<Self>, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Couldn't read {}: {e}", path.display())),
        };
        let value = serde_json::from_str(&text)
            .map_err(|e| format!("{FILE_NAME} isn't valid JSON: {e}"))?;
        Self::parse(value).map(Some)
    }

    pub fn beside(script: &Path) -> Result<Option<Self>, String> {
        script
            .parent()
            .map_or(Ok(None), |dir| Self::read(&dir.join(FILE_NAME)))
    }

    fn validate(&mut self) -> Result<(), String> {
        if !(1..=MAX_FINISH_GRACE_MINUTES).contains(&self.finish_grace_minutes) {
            return Err(format!(
                "finish_grace_minutes is 1 to {MAX_FINISH_GRACE_MINUTES}"
            ));
        }
        if self.goals.len() > MAX_GOALS {
            return Err(format!("at most {MAX_GOALS} goals"));
        }
        for (i, goal) in self.goals.iter().enumerate() {
            if !valid_goal_id(&goal.id) {
                return Err(format!(
                    "goal \"{}\": an id is 1 to 32 lowercase letters, digits or _, starting with a letter",
                    goal.id
                ));
            }
            if goal.label.is_empty() || goal.label.chars().count() > 64 {
                return Err(format!(
                    "goal \"{}\": a label is 1 to 64 characters",
                    goal.id
                ));
            }
            if self.goals[..i].iter().any(|g| g.id == goal.id) {
                return Err(format!("goal \"{}\" is listed twice", goal.id));
            }
        }
        if let Some(settings) = &self.settings {
            crate::form::validate(settings).map_err(|e| format!("settings: {e}"))?;
        }
        if let Some(announcements) = &mut self.announcements {
            announcements.validate()?;
        }
        Ok(())
    }

    pub fn defaults(&self) -> Value {
        self.settings
            .as_ref()
            .map_or_else(|| json!({}), crate::form::defaults)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_manifest_is_an_empty_one() {
        let manifest = Manifest::parse(Value::Null).unwrap();
        assert_eq!(manifest, Manifest::default());
        assert_eq!(manifest.defaults(), json!({}));
    }

    #[test]
    fn a_full_manifest_parses_and_gives_its_defaults() {
        let manifest = Manifest::parse(json!({
            "queueable": true,
            "goals": [{ "id": "kills", "label": "Kills" }],
            "finish_grace_minutes": 10,
            "auto_forward": false,
            "settings": { "fields": [{ "id": "eat_at", "kind": "number", "default": 50 }] },
            "announcements": { "skills": ["mining", "SMITHING"], "drops": [21270, 13582], "uniques": [12922] }
        }))
        .unwrap();
        let announcements = manifest.announcements.as_ref().unwrap();
        assert_eq!(announcements.skills, ["Mining", "Smithing"]);
        assert!(announcements.skill("Mining") && !announcements.skill("Crafting"));
        assert!(announcements.drop(13582) && announcements.drop(12922) && !announcements.drop(995));
        assert!(manifest.queueable);
        assert_eq!(manifest.finish_grace_minutes, 10);
        assert!(!manifest.auto_forward);
        assert_eq!(manifest.goals[0].label, "Kills");
        assert_eq!(manifest.defaults(), json!({ "eat_at": 50 }));
    }

    #[test]
    fn mistakes_are_refused() {
        for bad in [
            json!({ "queuable": true }),
            json!({ "queueable": "yes" }),
            json!({ "auto_forward": "no" }),
            json!({ "finish_grace_minutes": 0 }),
            json!({ "finish_grace_minutes": 121 }),
            json!({ "goals": [{ "id": "Kills", "label": "Kills" }] }),
            json!({ "goals": [{ "id": "kills", "label": "" }] }),
            json!({ "goals": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }] }),
            json!({ "settings": { "fields": [{ "id": "x", "kind": "slider" }] } }),
            json!({ "announcements": { "skill": ["Mining"] } }),
            json!({ "announcements": { "skills": ["Minning"] } }),
            json!({ "announcements": { "skills": ["Mining", "mining"] } }),
            json!({ "announcements": { "skills": ["Mining", "Mining"] } }),
            json!({ "announcements": { "drops": [0] } }),
            json!({ "announcements": { "drops": [-1] } }),
            json!({ "announcements": { "drops": [1.5] } }),
            json!({ "announcements": { "drops": [2147483648_u64] } }),
            json!({ "announcements": { "drops": [526, 526] } }),
            json!({ "announcements": { "uniques": [0] } }),
            json!({ "announcements": { "drops": [526], "uniques": [526] } }),
            json!({ "announcements": { "drops": (1..=501).collect::<Vec<u32>>() } }),
            json!({ "announcements": [] }),
            json!({ "announcements": null }),
        ] {
            assert!(Manifest::parse(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_manifest_is_read_beside_the_script() {
        let dir = std::env::temp_dir().join(format!("manifest-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("main.luau");
        assert_eq!(Manifest::beside(&script).unwrap(), None);
        std::fs::write(dir.join(FILE_NAME), r#"{ "queueable": true }"#).unwrap();
        assert!(Manifest::beside(&script).unwrap().unwrap().queueable);
        std::fs::write(dir.join(FILE_NAME), "{").unwrap();
        assert!(Manifest::beside(&script).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
