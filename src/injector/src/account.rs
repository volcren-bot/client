use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{
    accounts::{Entry, Folder},
    bank_pin::hash_name,
};

pub const PREFIX: &str = "\u{1e}ACCOUNTS ";
pub const DATA_VARIABLE: &str = "VOLCREN_DATA";
const ACCOUNTS: &str = "accounts";
const TRAVEL: &str = "transports";
const KEPT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub off: Vec<String>,
    pub house: Vec<String>,
    pub fairy_ring: String,
}

pub type Accounts = BTreeMap<String, Settings>;

pub fn line(accounts: &Accounts) -> String {
    format!(
        "{PREFIX}{}",
        serde_json::to_string(accounts).expect("accounts serialize")
    )
}

fn data_folder(name: &str) -> Option<PathBuf> {
    std::env::var_os(DATA_VARIABLE).map(|root| PathBuf::from(root).join(name))
}

pub fn accounts_folder() -> Option<Folder> {
    data_folder(ACCOUNTS).map(Folder::new)
}

pub fn travel_folder() -> Option<PathBuf> {
    data_folder(TRAVEL)
}

type Saved = Result<Option<Entry>, String>;

static LAST: Mutex<Option<(String, Instant, Saved)>> = Mutex::new(None);

pub fn saved(account: &str) -> Saved {
    accounts_folder().map_or(Ok(None), |folder| saved_in(&folder, account))
}

fn saved_in(folder: &Folder, account: &str) -> Saved {
    let hash = hash_name(account);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((of, at, saved)) = &*last
        && *of == hash
        && at.elapsed() < KEPT
    {
        return saved.clone();
    }
    let saved = folder.load(&hash);
    *last = Some((hash, Instant::now(), saved.clone()));
    saved
}

pub fn lamp_skill(account: &str) -> Result<Option<&'static str>, String> {
    if accounts_folder().is_none() {
        return Ok(None);
    }
    Ok(Some(saved(account)?.unwrap_or_default().lamp_skill()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_reads_what_the_panel_saved_and_follows_changes() {
        let path = std::env::temp_dir().join(format!("volcren-saved-{}", std::process::id()));
        let folder = Folder::new(&path);
        let save = |lamp: &str| {
            let entry = Entry {
                lamp_skill: lamp.into(),
                ..Entry::default()
            };
            folder.save(&hash_name("some_name"), &entry).unwrap();
        };
        let lamp = |account| {
            let saved = saved_in(&folder, account).unwrap();
            saved.map(|entry| entry.lamp_skill())
        };
        save("Slayer");
        assert_eq!(lamp("Some Name"), Some("Slayer"));
        assert_eq!(lamp("other"), None);
        assert_eq!(lamp("some name"), Some("Slayer"));
        save("Magic");
        std::thread::sleep(KEPT);
        assert_eq!(lamp("some name"), Some("Magic"));
        std::fs::remove_dir_all(path).unwrap();
    }
}
