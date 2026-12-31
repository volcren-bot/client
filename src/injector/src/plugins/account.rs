use std::path::PathBuf;

use decode::{
    account::{Asked, Change, Note, Page, TravelChange, WorldRow},
    plugins::{decode, encode},
};
use ipc::{Mapped, block::Fetch, plugins::Plugins};

use crate::{
    account::{accounts_folder, travel_folder},
    accounts::{Entry, Folder},
    bank_pin::hash_name,
    config::Value,
    house::PIECES,
    travel, worlds,
};

const NO_LOADER: &str = "the agent wasn't loaded by the VOLCREN loader";

pub struct AccountServer {
    pid: u32,
    folder: Option<Folder>,
    travel: Option<PathBuf>,
    travel_seen: u64,
    asked: Asked,
    seen: Option<u32>,
    answered: u64,
    error: Option<String>,
    house_note: Option<(String, Note)>,
    open: bool,
    worlds: Vec<WorldRow>,
}

impl AccountServer {
    pub fn new(pid: u32) -> Self {
        let travel = travel_folder();
        if let Some(root) = travel.clone() {
            travel::keep_updated(root);
        }
        Self {
            pid,
            folder: accounts_folder(),
            travel,
            travel_seen: 0,
            asked: Asked::default(),
            seen: None,
            answered: 0,
            error: None,
            house_note: None,
            open: false,
            worlds: Vec::new(),
        }
    }

    pub fn step(&mut self, shared: Mapped<'_, Plugins>) -> Result<(), String> {
        let travel = travel::revision();
        match shared.account_asked().fetch(self.seen) {
            Fetch::Changed {
                sequence, bytes, ..
            } => {
                self.seen = Some(sequence);
                let Some(asked) = decode(&bytes) else {
                    return Ok(());
                };
                self.asked = asked;
            }
            Fetch::Same | Fetch::Busy if travel == self.travel_seen => return Ok(()),
            Fetch::Same | Fetch::Busy => {}
        }
        self.travel_seen = travel;
        let asked = self.asked.clone();
        let opened = asked.open && !self.open;
        self.open = asked.open;
        if opened || self.worlds.is_empty() {
            self.worlds = read_worlds(self.pid).unwrap_or_default();
        }
        for change in &asked.changes {
            if change.number > self.answered {
                self.answered = change.number;
                self.error = self
                    .apply(&change.account, &change.change)
                    .err()
                    .map(|why| format!("Couldn't save the settings: {why}."));
            }
        }
        let Some(account) = asked.account else {
            return Ok(());
        };
        let page = Page {
            session: asked.session,
            answered: self.answered,
            travel: travel::status(self.travel.as_deref()),
            ..self.page(account)
        };
        shared
            .account_page()
            .publish(std::process::id(), &encode(&page))
    }

    fn folder(&self) -> Result<&Folder, String> {
        self.folder.as_ref().ok_or_else(|| NO_LOADER.into())
    }

    fn apply(&mut self, account: &str, change: &Change) -> Result<(), String> {
        if let Change::Travel(change) = change {
            let root = self.travel.clone().ok_or(NO_LOADER)?;
            match change {
                TravelChange::Update => travel::update_now(root),
                TravelChange::RollBack => travel::roll_back_now(root),
            }
            return Ok(());
        }
        let hash = hash_name(account);
        if *change == Change::ReadHouse {
            let read = self.read_house(&hash);
            let note = match read {
                Ok(0) => note("None of these are built.".into(), false),
                Ok(1) => note("1 piece found.".into(), false),
                Ok(found) => note(format!("{found} pieces found."), false),
                Err(why) => note(why, true),
            };
            self.house_note = Some((hash, note));
            return Ok(());
        }
        let folder = self.folder()?;
        let mut entry = folder.load(&hash)?.unwrap_or_default();
        if let Change::Worlds(ids, on) = change {
            entry.set_worlds(&self.worlds, ids, *on);
        } else if !entry.change(&hash, folder.key()?.as_ref(), change) {
            return Err("that value can't be saved".into());
        }
        folder.save(&hash, &entry)
    }

    fn read_house(&self, hash: &str) -> Result<usize, String> {
        let state = crate::game_state(self.pid)?;
        if state.account_name.as_deref().map(hash_name).as_deref() != Some(hash) {
            return Err("Another account is logged in now.".into());
        }
        let survey = crate::house(self.pid)?;
        if !survey.inside {
            return Err("You aren't in a house. Enter your own and read again.".into());
        }
        let folder = self.folder()?;
        let mut entry = folder.load(hash)?.unwrap_or_default();
        entry.house = survey.pieces;
        folder.save(hash, &entry)?;
        let built = |kind: &str| entry.house.iter().any(|piece| piece == kind);
        Ok(PIECES.iter().filter(|(kind, _, _)| built(kind)).count())
    }

    fn page(&self, account: String) -> Page {
        let hash = hash_name(&account);
        let read = self.folder().and_then(|folder| {
            let entry = folder.load(&hash)?.unwrap_or_default();
            Ok(Page {
                regions: worlds::regions(),
                worlds: entry.worlds(&self.worlds),
                ..entry.page(&hash, folder.key()?.as_ref())
            })
        });
        let house_note = self
            .house_note
            .as_ref()
            .filter(|(read, _)| *read == hash)
            .map(|(_, note)| note.clone());
        match read {
            Ok(page) => Page {
                account,
                house_note,
                problem: self.error.clone(),
                ..page
            },
            Err(why) => Page {
                account,
                problem: Some(format!("The settings can't be opened: {why}.")),
                locked: true,
                ..Entry::default().page(&hash, None)
            },
        }
    }
}

fn read_worlds(pid: u32) -> Result<Vec<WorldRow>, String> {
    let worlds = crate::world_select(pid)?.map_or(Vec::new(), |select| select.worlds);
    let longitudes = crate::enum_def(pid, worlds::LONGITUDES)?;
    let entries = longitudes.map_or(Vec::new(), |found| found.entries);
    Ok(worlds::rows(worlds, |id| {
        let entry = entries.iter().find(|entry| entry.key == id)?;
        match entry.value {
            Value::Int(longitude) => i32::try_from(longitude).ok(),
            Value::Str(_) => None,
        }
    }))
}

fn note(text: String, problem: bool) -> Note {
    Note { text, problem }
}
