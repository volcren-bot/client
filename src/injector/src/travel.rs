use std::{
    fs::{self, File as DiskFile},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use decode::account::Travel;
use serde::{Deserialize, Serialize};

use crate::{
    transports::{self, Clause, Data, ItemName, Tile, Transport},
    web,
};

const BUNDLED: &str = "bundled";
const REPO: &str = "Skretzo/shortest-path";
const MAX_FILE: usize = 1 << 20;
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const LOOK_EVERY: Duration = Duration::from_secs(60 * 60);
const KEPT_VERSIONS: usize = 3;
const LOCK_FILE: &str = "update.lock";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Transports,
    ItemNames,
}

struct File {
    name: &'static str,
    path: &'static str,
    kind: Kind,
    keep: Option<fn(&Transport) -> bool>,
    climbs: Option<fn(&Transport) -> bool>,
}

fn is_toll(t: &Transport) -> bool {
    t.origin.is_some() && t.destination.is_some() && t.menu.starts_with("Pay-toll")
}

fn is_trip(t: &Transport) -> bool {
    is_toll(t) || transports::is_far_hop(t) || transports::is_item_on(t)
}

const BUNDLED_ONLY: &[&str] = &["teleportation_levers"];

struct Correction {
    file: &'static str,
    name: &'static str,
    destination: Option<Tile>,
    varbits: &'static [(u32, i64)],
    copy: Option<Duplicate>,
}

struct Duplicate {
    name: &'static str,
    varbits: &'static [(u32, i64)],
}

const VARROCK_DEFAULT_VARBIT: u32 = 4585;

const CORRECTIONS: &[Correction] = &[
    Correction {
        file: "teleportation_spells",
        name: "Watchtower Teleport",
        destination: Some(Tile {
            x: 2932,
            y: 4712,
            plane: 2,
        }),
        varbits: &[],
        copy: None,
    },
    Correction {
        file: "teleportation_items",
        name: "Varrock tablet",
        destination: None,
        varbits: &[(VARROCK_DEFAULT_VARBIT, 0)],
        copy: Some(Duplicate {
            name: "Varrock tablet: Varrock",
            varbits: &[(VARROCK_DEFAULT_VARBIT, 1)],
        }),
    },
];

const LIGHT_SOURCE: &str = "LIGHT_SOURCE";
const SAFE_LIGHT: &str = "SAFE_LIGHT";

const LIT_NAKED_FLAMES: &[u32] = &[32, 33, 594, 4524];
const LIT_LANTERNS: &[u32] = &[4531, 4534, 4539, 4550, 4702, 9065];
const WORN_LIGHTS: &[u32] = &[
    5013, 9804, 9805, 13137, 13138, 13139, 13140, 13280, 13342, 20720, 29777, 26824, 26826, 26828,
    26830, 26832, 26834, 26836, 26838, 26840, 26842, 26844, 26846, 26848,
];

struct DarkEntrance {
    file: &'static str,
    menu: &'static str,
    light: &'static str,
}

const fn dark(menu: &'static str, light: &'static str) -> DarkEntrance {
    DarkEntrance {
        file: "transports",
        menu,
        light,
    }
}

const DARK_ENTRANCES: &[DarkEntrance] = &[
    dark("Climb-down Dark hole 5947", SAFE_LIGHT),
    dark("Enter Tunnel 6658", SAFE_LIGHT),
    dark("Enter Cave entrance 2805", LIGHT_SOURCE),
    dark("Enter Cave entrance 2806", LIGHT_SOURCE),
    dark("Enter Cave entrance 2807", LIGHT_SOURCE),
    dark("Enter Cave entrance 2808", LIGHT_SOURCE),
    dark("Enter Cave entrance 2809", LIGHT_SOURCE),
    dark("Enter Cave entrance 2811", LIGHT_SOURCE),
    dark("Enter Crypt Entrance 32403", LIGHT_SOURCE),
    dark("Climb-down Crevice 10416", LIGHT_SOURCE),
    dark("Enter Cave entrance 3650", LIGHT_SOURCE),
    dark("Mines Kazgar 7301", LIGHT_SOURCE),
    dark("Mines Dartog 7301", LIGHT_SOURCE),
    dark("Open Bone door 22945", LIGHT_SOURCE),
];

struct Guard {
    menu: &'static str,
    quest: &'static str,
    steps_in: &'static [(Tile, Tile)],
}

const fn plain(x: i32, y: i32) -> Tile {
    Tile { x, y, plane: 0 }
}

struct Misplaced {
    file: &'static str,
    menu: &'static str,
    wrong: Tile,
    right: Tile,
}

const MISPLACED: &[Misplaced] = &[Misplaced {
    file: "agility_shortcuts",
    menu: "Jump-to Stepping stone 19042",
    wrong: plain(3714, 2969),
    right: plain(3715, 2969),
}];

struct WrongObject {
    file: &'static str,
    near: Tile,
    wrong: &'static str,
    right: &'static str,
}

const WRONG_OBJECT_REACH: i32 = 5;

const WRONG_OBJECTS: &[WrongObject] = &[
    WrongObject {
        file: "agility_shortcuts",
        near: plain(3714, 3830),
        wrong: "Climb through Hole 31481",
        right: "Climb through Hole 31482",
    },
    WrongObject {
        file: "agility_shortcuts",
        near: plain(3715, 3815),
        wrong: "Climb through Hole 31482",
        right: "Climb through Hole 31481",
    },
];

impl WrongObject {
    fn starts(&self, row: &Transport) -> bool {
        row.origin.is_some_and(|from| {
            from.plane == self.near.plane
                && (from.x - self.near.x).abs() <= WRONG_OBJECT_REACH
                && (from.y - self.near.y).abs() <= WRONG_OBJECT_REACH
        })
    }
}

const GUARDS: &[Guard] = &[Guard {
    menu: "Talk-to Haris 7985",
    quest: "Dragon Slayer I",
    steps_in: &[
        (plain(2481, 2875), plain(2481, 2876)),
        (plain(2482, 2875), plain(2482, 2876)),
    ],
}];

fn add_guards(rows: &mut Vec<Transport>) {
    for guard in GUARDS {
        rows.retain(|row| row.menu != guard.menu);
        rows.extend(
            guard
                .steps_in
                .iter()
                .map(|&(origin, destination)| Transport {
                    kind: "transports".into(),
                    origin: Some(origin),
                    destination: Some(destination),
                    name: String::new(),
                    duration: 0,
                    wilderness: None,
                    skills: Vec::new(),
                    quests: vec![guard.quest.into()],
                    varbits: Vec::new(),
                    varps: Vec::new(),
                    items: String::new(),
                    consumable: false,
                    menu: guard.menu.into(),
                    note: String::new(),
                }),
        );
    }
}

fn light_groups() -> [ItemName; 2] {
    let group = |name: &str, ids: Vec<u32>| ItemName {
        name: name.to_owned(),
        ids,
        staves: Vec::new(),
        offhands: WORN_LIGHTS.to_vec(),
    };
    [
        group(LIGHT_SOURCE, [LIT_NAKED_FLAMES, LIT_LANTERNS].concat()),
        group(SAFE_LIGHT, LIT_LANTERNS.to_vec()),
    ]
}

fn add_light_groups(names: &mut Vec<ItemName>) {
    let groups = light_groups();
    names.retain(|name| groups.iter().all(|group| group.name != name.name));
    names.extend(groups);
}

fn also_needing(items: &str, group: &str) -> String {
    let need = format!("{group}=1");
    if items.trim().is_empty() {
        return need;
    }
    items
        .split('|')
        .filter(|alternative| !alternative.trim().is_empty())
        .map(|alternative| format!("{alternative}&{need}"))
        .collect::<Vec<_>>()
        .join("|")
}

fn equals(varbits: &[(u32, i64)]) -> impl Iterator<Item = Clause> + '_ {
    varbits
        .iter()
        .map(|&(id, value)| Clause { id, op: '=', value })
}

fn correct(file: &File, rows: &mut Vec<Transport>) {
    let mut copies = Vec::new();
    for fix in CORRECTIONS.iter().filter(|fix| fix.file == file.name) {
        for row in rows.iter_mut().filter(|row| row.name == fix.name) {
            if let Some(copy) = &fix.copy {
                let mut extra = row.clone();
                extra.name = copy.name.to_owned();
                extra.varbits.extend(equals(copy.varbits));
                copies.push(extra);
            }
            if let Some(destination) = fix.destination {
                row.destination = Some(destination);
            }
            row.varbits.extend(equals(fix.varbits));
        }
    }
    rows.extend(copies);
    for fix in MISPLACED.iter().filter(|fix| fix.file == file.name) {
        for row in rows.iter_mut().filter(|row| row.menu.trim() == fix.menu) {
            for end in [&mut row.origin, &mut row.destination] {
                if *end == Some(fix.wrong) {
                    *end = Some(fix.right);
                }
            }
        }
    }
    for fix in WRONG_OBJECTS.iter().filter(|fix| fix.file == file.name) {
        for row in rows
            .iter_mut()
            .filter(|row| row.menu.trim() == fix.wrong && fix.starts(row))
        {
            row.menu = fix.right.to_owned();
        }
    }
    if file.name == "transports" {
        add_guards(rows);
    }
    for entrance in DARK_ENTRANCES.iter().filter(|e| e.file == file.name) {
        for row in rows
            .iter_mut()
            .filter(|row| row.menu.trim() == entrance.menu)
        {
            row.items = also_needing(&row.items, entrance.light);
        }
    }
}

macro_rules! transports_file {
    ($name:literal) => {
        transports_file!($name, None, None)
    };
    ($name:literal, $keep:expr, $climbs:expr) => {
        File {
            name: $name,
            path: concat!("transports/", $name, ".tsv"),
            kind: Kind::Transports,
            keep: $keep,
            climbs: $climbs,
        }
    };
}

const FILES: &[File] = &[
    transports_file!("teleportation_spells"),
    transports_file!("teleportation_items"),
    transports_file!("teleportation_spells_home"),
    transports_file!("teleportation_minigames"),
    transports_file!("charter_ships"),
    transports_file!("magic_mushtrees"),
    transports_file!("quetzals"),
    transports_file!("quetzal_whistle"),
    transports_file!("spirit_trees"),
    transports_file!("gnome_gliders"),
    transports_file!("hot_air_balloons"),
    transports_file!("fairy_rings"),
    transports_file!("boats"),
    transports_file!("ships"),
    transports_file!("minecarts"),
    transports_file!("magic_carpets"),
    transports_file!("canoes"),
    transports_file!("teleportation_portals"),
    transports_file!("wilderness_obelisks"),
    transports_file!("teleportation_portals_poh"),
    transports_file!("teleportation_boxes"),
    transports_file!("teleportation_levers"),
    File {
        name: "item-variations",
        path: "item-variations.tsv",
        kind: Kind::ItemNames,
        keep: None,
        climbs: None,
    },
    transports_file!("transports", Some(is_trip), Some(transports::is_climb)),
    transports_file!(
        "agility_shortcuts",
        Some(transports::is_item_on),
        Some(transports::is_shortcut)
    ),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Version {
    commit: String,
    date: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Versions {
    kept: Vec<Version>,
    checked_at: u64,
    skip: Option<String>,
}

fn is_commit(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let fresh = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&fresh, bytes).map_err(|e| e.to_string())?;
    fs::rename(&fresh, path).map_err(|e| e.to_string())
}

fn unix_secs() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

fn read_versions(root: &Path) -> Versions {
    let mut versions: Versions = std::fs::read_to_string(root.join("versions.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    versions.kept.retain(|version| is_commit(&version.commit));
    versions
}

fn read_local(path: &Path) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE as u64 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn bundled_only(file: &File) -> bool {
    BUNDLED_ONLY.contains(&file.name)
}

pub fn file_names() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|file| file.name)
}

pub fn save_bundled(root: &Path, name: &str, text: &str) -> Result<(), String> {
    let path = root.join(BUNDLED).join(format!("{name}.tsv"));
    if read_local(&path).as_deref() == Some(text) {
        return Ok(());
    }
    write_atomic(&path, text.as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

fn write_versions(root: &Path, versions: &Versions) -> Result<(), String> {
    let text = serde_json::to_string_pretty(versions).map_err(|e| e.to_string())?;
    write_atomic(&root.join("versions.json"), text.as_bytes())
}

fn parse_latest(body: &str) -> Result<Version, String> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let newest = value.get(0).ok_or("no commits in the answer")?;
    let commit = newest["sha"].as_str().unwrap_or_default();
    if !is_commit(commit) {
        return Err(format!("not a commit: {commit:?}"));
    }
    Ok(Version {
        commit: commit.to_owned(),
        date: newest["commit"]["committer"]["date"]
            .as_str()
            .and_then(|d| d.get(..10))
            .unwrap_or_default()
            .to_owned(),
    })
}

fn latest() -> Result<Version, String> {
    let url = format!(
        "https://api.github.com/repos/{REPO}/commits?sha=master&path=src/main/resources&per_page=1"
    );
    parse_latest(&web::get(&url, MAX_FILE)?)
}

fn download(commit: &str, file: &File) -> Result<String, String> {
    let url = format!(
        "https://raw.githubusercontent.com/{REPO}/{commit}/src/main/resources/{}",
        file.path
    );
    web::get(&url, MAX_FILE)
}

enum Parsed {
    Transports(Vec<Transport>, Vec<Transport>),
    ItemNames(Vec<ItemName>),
}

fn validate(file: &File, text: &str) -> Result<Parsed, String> {
    match file.kind {
        Kind::Transports => {
            let (mut rows, skipped) = transports::parse_file(file.name, text)?;
            for why in skipped {
                eprintln!("transports: skipped {why}");
            }
            correct(file, &mut rows);
            let climbs: Vec<Transport> = match file.climbs {
                Some(accept) => rows.iter().filter(|t| accept(t)).cloned().collect(),
                None => Vec::new(),
            };
            if let Some(keep) = file.keep {
                rows.retain(keep);
            }
            if file.climbs.is_some() && climbs.is_empty() {
                return Err(format!("{}: no climbs", file.name));
            }
            if rows.is_empty() && climbs.is_empty() {
                return Err(format!("{}: no rows", file.name));
            }
            rows.extend(
                climbs
                    .iter()
                    .filter(|t| transports::gated(t))
                    .map(|t| Transport {
                        kind: transports::gated_kind(t).into(),
                        ..t.clone()
                    }),
            );
            Ok(Parsed::Transports(rows, climbs))
        }
        Kind::ItemNames => {
            let mut names = transports::parse_item_variations(text)?;
            if names.is_empty() {
                return Err(format!("{}: no items", file.name));
            }
            add_light_groups(&mut names);
            Ok(Parsed::ItemNames(names))
        }
    }
}

fn read_file(dir: &Path, file: &File) -> Option<Parsed> {
    let text = read_local(&dir.join(format!("{}.tsv", file.name)))?;
    validate(file, &text).ok()
}

pub fn current(root: Option<&Path>) -> Data {
    let mut data = Data::default();
    let Some(root) = root else {
        return data;
    };
    let versions = read_versions(root);
    let version = versions.kept.first();
    let mut whole = true;
    for file in FILES {
        let updated = version.filter(|_| !bundled_only(file));
        let kept = updated.and_then(|version| read_file(&root.join(&version.commit), file));
        if kept.is_none() && updated.is_some() {
            eprintln!("transports: {}: using the bundled copy", file.name);
            whole = false;
        }
        match kept.or_else(|| read_file(&root.join(BUNDLED), file)) {
            Some(Parsed::Transports(rows, climbs)) => {
                data.transports.extend(rows);
                data.climbs.extend(climbs);
            }
            Some(Parsed::ItemNames(names)) => data.items = names,
            None => eprintln!("transports: {}: missing, open the loader", file.name),
        }
    }
    data.source = match version {
        Some(version) if whole => short(&version.commit).to_owned(),
        Some(version) => format!("{}, part bundled", short(&version.commit)),
        None => BUNDLED.to_owned(),
    };
    data
}

fn prune(root: &Path, versions: &Versions) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_commit(&name)
            && !versions.kept.iter().any(|v| v.commit == name)
            && let Err(e) = std::fs::remove_dir_all(entry.path())
        {
            eprintln!("transports: couldn't remove the version {name}: {e}");
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Checked {
    UpToDate,
    Skipped,
    New(Version),
}

fn update(
    root: &Path,
    by_hand: bool,
    now: u64,
    newest: impl Fn() -> Result<Version, String>,
    fetch: impl Fn(&str, &File) -> Result<String, String>,
) -> Result<Checked, String> {
    let mut versions = read_versions(root);
    let new = newest()?;
    versions.checked_at = now;
    if versions
        .kept
        .first()
        .is_some_and(|v| v.commit == new.commit)
    {
        write_versions(root, &versions)?;
        return Ok(Checked::UpToDate);
    }
    if !by_hand && versions.skip.as_deref() == Some(&new.commit) {
        write_versions(root, &versions)?;
        return Ok(Checked::Skipped);
    }
    let mut texts = Vec::new();
    for file in FILES.iter().filter(|f| !bundled_only(f)) {
        let text = fetch(&new.commit, file).map_err(|e| format!("{}: {e}", file.name))?;
        validate(file, &text)?;
        texts.push((file.name, text));
    }
    let dir = root.join(&new.commit);
    for (name, text) in &texts {
        write_atomic(&dir.join(format!("{name}.tsv")), text.as_bytes())?;
    }
    versions.kept.retain(|v| v.commit != new.commit);
    versions.kept.insert(0, new.clone());
    versions.kept.truncate(KEPT_VERSIONS);
    versions.skip = None;
    write_versions(root, &versions)?;
    prune(root, &versions);
    Ok(Checked::New(new))
}

fn roll_back(root: &Path) -> Result<String, String> {
    let mut versions = read_versions(root);
    if versions.kept.is_empty() {
        return Err("already on the bundled data".to_owned());
    }
    let dropped = versions.kept.remove(0);
    versions.skip = Some(dropped.commit);
    write_versions(root, &versions)?;
    prune(root, &versions);
    Ok(versions.kept.first().map_or_else(
        || "the bundled data".to_owned(),
        |v| short(&v.commit).to_owned(),
    ))
}

static MESSAGE: Mutex<String> = Mutex::new(String::new());
static BUSY: AtomicBool = AtomicBool::new(false);
static REVISION: AtomicU64 = AtomicU64::new(0);

fn say(message: String) {
    *MESSAGE.lock().unwrap_or_else(PoisonError::into_inner) = message;
}

fn check(root: &Path, by_hand: bool) -> String {
    match update(root, by_hand, unix_secs(), latest, download) {
        Ok(Checked::New(version)) => format!(
            "Updated to {}. Scripts started from now on use it.",
            short(&version.commit)
        ),
        Ok(Checked::UpToDate) => "Already up to date.".to_owned(),
        Ok(Checked::Skipped) => "The newest version is the one rolled back from.".to_owned(),
        Err(why) => format!("Update failed, nothing changed: {why}"),
    }
}

fn alone<T>(root: &Path, job: impl FnOnce() -> T) -> Result<T, String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let lock = DiskFile::create(root.join(LOCK_FILE)).map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|_| "another client is changing it".to_owned())?;
    Ok(job())
}

fn run(root: &Path, job: impl FnOnce(&Path) -> String) {
    say(alone(root, || job(root)).unwrap_or_else(|why| format!("Nothing changed: {why}.")));
}

fn spawn_job(root: PathBuf, job: impl FnOnce(&Path) -> String + Send + 'static) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        run(&root, job);
        BUSY.store(false, Ordering::SeqCst);
        REVISION.fetch_add(1, Ordering::SeqCst);
    });
}

fn is_due(root: &Path) -> bool {
    unix_secs().saturating_sub(read_versions(root).checked_at) >= CHECK_EVERY.as_secs()
}

pub fn keep_updated(root: PathBuf) {
    std::thread::spawn(move || {
        loop {
            if is_due(&root) {
                spawn_job(root.clone(), |root| {
                    if is_due(root) {
                        check(root, false)
                    } else {
                        String::new()
                    }
                });
            }
            std::thread::sleep(LOOK_EVERY);
        }
    });
}

pub fn update_now(root: PathBuf) {
    spawn_job(root, |root| check(root, true));
}

pub fn roll_back_now(root: PathBuf) {
    spawn_job(root, |root| match roll_back(root) {
        Ok(now) => format!("Rolled back to {now}. Scripts started from now on use it."),
        Err(why) => format!("Couldn't roll back: {why}"),
    });
}

pub fn revision() -> u64 {
    REVISION.load(Ordering::SeqCst)
}

pub fn status(root: Option<&Path>) -> Travel {
    let versions = root.map(read_versions).unwrap_or_default();
    Travel {
        version: versions.kept.first().map_or_else(
            || BUNDLED.to_owned(),
            |v| format!("{} ({})", short(&v.commit), v.date),
        ),
        message: MESSAGE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone(),
        busy: BUSY.load(Ordering::SeqCst),
        can_roll_back: !versions.kept.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "4fd7d4a220c06781145dd7ba21e9a1e46ed0fc27";

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("volcren-transports-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for file in FILES {
            save_bundled(&dir, file.name, &bundled(file)).unwrap();
        }
        dir
    }

    fn bundled(file: &File) -> String {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../loader/data");
        fs::read_to_string(data.join(file.path)).unwrap()
    }

    fn good(file: &File) -> String {
        match file.kind {
            Kind::Transports if file.keep.is_some() => {
                "Origin\tDestination\tmenuOption menuTarget objectID\n1 2 0\t3 4 0\tPay-toll(2-Ecto) Energy Barrier 16105\n1 2 0\t3 4 0\tOpen Door 9398\n1 2 0\t1 2 1\tClimb-up Ladder 1\n".to_owned()
            }
            Kind::Transports => format!("Destination\tDisplay info\n1 2 0\t{} spell\n", file.name),
            Kind::ItemNames => "#name\tids\nCOINS\t995\n".to_owned(),
        }
    }

    #[test]
    fn two_clients_never_change_the_data_at_once() {
        let root = temp("lock");
        let inner = alone(&root, || alone(&root, || ()));
        assert!(inner.unwrap().is_err());
        assert_eq!(alone(&root, || 7), Ok(7));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_bundled_files_parse() {
        for file in FILES {
            assert!(validate(file, &bundled(file)).is_ok(), "{}", file.name);
            if file.kind == Kind::Transports {
                let (_, skipped) = transports::parse_file(file.name, &bundled(file)).unwrap();
                assert!(skipped.is_empty(), "{}: {skipped:?}", file.name);
            }
        }
    }

    #[test]
    fn misplaced_tiles_are_moved_at_both_ends() {
        for fix in MISPLACED {
            let file = FILES.iter().find(|f| f.name == fix.file).unwrap();
            let Ok(Parsed::Transports(_, climbs)) = validate(file, &bundled(file)) else {
                panic!("parses");
            };
            let ends = |tile: Tile| {
                climbs
                    .iter()
                    .filter(|row| row.menu.trim() == fix.menu)
                    .flat_map(|row| [row.origin, row.destination])
                    .filter(|end| *end == Some(tile))
                    .count()
            };
            assert_eq!(ends(fix.wrong), 0);
            assert_eq!(ends(fix.right), 2);
        }
    }

    #[test]
    fn shortcuts_use_the_object_at_their_own_end() {
        let file = FILES
            .iter()
            .find(|file| file.name == "agility_shortcuts")
            .unwrap();
        let fixed_upstream = "Origin\tDestination\tmenuOption menuTarget objectID\n3713 3830 0\t3715 3815 0\tClimb through Hole 31482\n3715 3815 0\t3713 3830 0\tClimb through Hole 31481\n";
        for text in [&bundled(file), fixed_upstream] {
            let Ok(Parsed::Transports(_, climbs)) = validate(file, text) else {
                panic!("parses");
            };
            for fix in WRONG_OBJECTS {
                let menus: Vec<&str> = climbs
                    .iter()
                    .filter(|row| fix.starts(row))
                    .map(|row| row.menu.trim())
                    .filter(|menu| [fix.wrong, fix.right].contains(menu))
                    .collect();
                assert!(!menus.is_empty());
                assert!(menus.iter().all(|menu| *menu == fix.right), "{menus:?}");
            }
        }
    }

    #[test]
    fn corrections_apply_to_every_copy() {
        let file = FILES
            .iter()
            .find(|file| file.name == "teleportation_spells")
            .unwrap();
        let upstream = "Destination\tDisplay info\n2546 3112 0\tWatchtower Teleport\n2584 3097 0\tWatchtower Teleport: Yanille\n";
        for text in [&bundled(file), upstream] {
            let Ok(Parsed::Transports(rows, _)) = validate(file, text) else {
                panic!("parses");
            };
            let landing = |name: &str| {
                rows.iter()
                    .find(|row| row.name == name)
                    .unwrap()
                    .destination
            };
            assert_eq!(
                landing("Watchtower Teleport"),
                Some(Tile {
                    x: 2932,
                    y: 4712,
                    plane: 2
                })
            );
            assert_eq!(
                landing("Watchtower Teleport: Yanille"),
                Some(Tile {
                    x: 2584,
                    y: 3097,
                    plane: 0
                })
            );
        }
    }

    #[test]
    fn dark_entrances_need_a_light_in_every_copy() {
        let file = FILES.iter().find(|file| file.name == "transports").unwrap();
        let upstream = "Origin\tDestination\tmenuOption menuTarget objectID\tItems\n3169 3171 0\t3169 9571 0\tClimb-down Dark hole 5947\t\n2562 3024 0\t2523 3070 0\tEnter Cave entrance 2805\tSKAVID_MAP=1|7=1\n3169 9571 0\t3169 3171 0\tClimb Climbing rope 5946\t\n";
        for text in [&bundled(file), upstream] {
            let Ok(Parsed::Transports(rows, climbs)) = validate(file, text) else {
                panic!("parses");
            };
            let items = |menu: &str| {
                rows.iter()
                    .chain(&climbs)
                    .find(|row| row.menu == menu)
                    .unwrap()
                    .items
                    .clone()
            };
            assert_eq!(items("Climb-down Dark hole 5947"), "SAFE_LIGHT=1");
            assert_eq!(
                items("Enter Cave entrance 2805"),
                if text == upstream {
                    "SKAVID_MAP=1&LIGHT_SOURCE=1|7=1&LIGHT_SOURCE=1"
                } else {
                    "SKAVID_MAP=0&LIGHT_SOURCE=1"
                }
            );
            assert_eq!(items("Climb Climbing rope 5946"), "");
        }
    }

    #[test]
    fn guards_are_gates_in_every_copy() {
        let file = FILES.iter().find(|file| file.name == "transports").unwrap();
        let upstream = "Origin\tDestination\tmenuOption menuTarget objectID\n3169 3171 0\t3169 9571 0\tClimb-down Dark hole 5947\n";
        for text in [&bundled(file), upstream] {
            let Ok(Parsed::Transports(rows, climbs)) = validate(file, text) else {
                panic!("parses");
            };
            let guards: Vec<&Transport> = climbs
                .iter()
                .filter(|t| t.menu == "Talk-to Haris 7985")
                .collect();
            assert_eq!(guards.len(), 2);
            assert!(guards.iter().all(|t| transports::is_guard(t)));
            assert_eq!(
                rows.iter()
                    .filter(|t| t.menu == "Talk-to Haris 7985"
                        && t.kind == transports::LINK_GATED_KIND
                        && t.quests == ["Dragon Slayer I"])
                    .count(),
                2,
                "scripts get them to allow"
            );
        }
    }

    #[test]
    fn the_light_groups_are_in_every_copy() {
        let file = FILES
            .iter()
            .find(|file| file.name == "item-variations")
            .unwrap();
        let upstream = "#name\tids\nCOINS\t995\nLIGHT_SOURCE\t1\n";
        for text in [&bundled(file), upstream] {
            let Ok(Parsed::ItemNames(names)) = validate(file, text) else {
                panic!("parses");
            };
            let group = |name: &str| names.iter().filter(|n| n.name == name).collect::<Vec<_>>();
            assert_eq!(group(LIGHT_SOURCE).len(), 1);
            assert!(group(LIGHT_SOURCE)[0].ids.contains(&594));
            assert!(!group(SAFE_LIGHT)[0].ids.contains(&594));
            assert!(group(SAFE_LIGHT)[0].offhands.contains(&13137));
        }
    }

    #[test]
    fn the_varrock_tablet_follows_the_teleport_default() {
        let file = FILES
            .iter()
            .find(|file| file.name == "teleportation_items")
            .unwrap();
        let Ok(Parsed::Transports(rows, _)) = validate(file, &bundled(file)) else {
            panic!("parses");
        };
        let default = |name: &str| {
            let row = rows.iter().find(|row| row.name == name).unwrap();
            let clause = row
                .varbits
                .iter()
                .find(|clause| clause.id == VARROCK_DEFAULT_VARBIT)
                .unwrap();
            (row.destination, clause.op, clause.value)
        };
        let varrock = Some(Tile {
            x: 3213,
            y: 3424,
            plane: 0,
        });
        assert_eq!(default("Varrock tablet"), (varrock, '=', 0));
        assert_eq!(default("Varrock tablet: Varrock"), (varrock, '=', 1));
    }

    fn version(n: u8) -> Version {
        Version {
            commit: format!("{n:x}").repeat(40),
            date: format!("2026-11-0{n}"),
        }
    }

    fn take(root: &Path, n: u8) -> Result<Checked, String> {
        update(
            root,
            false,
            100,
            || Ok(version(n)),
            |_, file| Ok(good(file)),
        )
    }

    fn commits(root: &Path) -> Vec<String> {
        read_versions(root)
            .kept
            .into_iter()
            .map(|v| v.commit)
            .collect()
    }

    #[test]
    fn a_good_version_is_used_and_kept() {
        let root = temp("good");
        assert_eq!(take(&root, 1), Ok(Checked::New(version(1))));
        let data = current(Some(&root));
        assert_eq!(data.source, "1111111");
        let levers = |t: &&Transport| t.kind == "teleportation_levers";
        assert_eq!(
            data.transports.iter().filter(levers).count(),
            8,
            "always the bundled ones"
        );
        assert_eq!(data.items.len(), 1 + light_groups().len());
        assert!(
            root.join("1".repeat(40))
                .join("teleportation_spells.tsv")
                .exists()
        );
        assert_eq!(read_versions(&root).checked_at, 100);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn one_bad_file_keeps_the_version_in_use() {
        let root = temp("bad");
        take(&root, 1).unwrap();
        let result = update(
            &root,
            false,
            200,
            || Ok(version(2)),
            |_, file| {
                if file.name == "boats" {
                    Ok("<html>rate limited</html>".into())
                } else {
                    Ok(good(file))
                }
            },
        );
        assert_eq!(result, Err("boats: no Destination column".to_owned()));
        assert_eq!(commits(&root), [version(1).commit]);
        assert!(
            !root.join(version(2).commit).exists(),
            "nothing of it is written"
        );
        assert_eq!(
            read_versions(&root).checked_at,
            100,
            "and it is tried again soon"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn up_to_date_downloads_nothing() {
        let root = temp("same");
        take(&root, 1).unwrap();
        let checked = update(
            &root,
            false,
            300,
            || Ok(version(1)),
            |_, _| panic!("no download"),
        );
        assert_eq!(checked, Ok(Checked::UpToDate));
        assert_eq!(read_versions(&root).checked_at, 300);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn three_versions_are_kept_and_older_folders_go() {
        let root = temp("three");
        std::fs::create_dir_all(root.join(COMMIT)).unwrap();
        std::fs::create_dir_all(root.join("mine")).unwrap();
        for n in 1..=4 {
            take(&root, n).unwrap();
        }
        assert_eq!(
            commits(&root),
            [version(4).commit, version(3).commit, version(2).commit]
        );
        assert!(!root.join(version(1).commit).exists());
        assert!(!root.join(COMMIT).exists(), "the old layout's folder");
        assert!(
            root.join("mine").exists(),
            "not named like a commit, so not ours"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_version_taken_again_is_kept_once() {
        let root = temp("again");
        take(&root, 1).unwrap();
        take(&root, 2).unwrap();
        assert_eq!(take(&root, 1), Ok(Checked::New(version(1))));
        assert_eq!(commits(&root), [version(1).commit, version(2).commit]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rolling_back_goes_to_the_one_before_and_the_daily_check_leaves_it_alone() {
        let root = temp("back");
        take(&root, 1).unwrap();
        take(&root, 2).unwrap();
        assert_eq!(roll_back(&root), Ok("1111111".to_owned()));
        assert_eq!(current(Some(&root)).source, "1111111");
        assert_eq!(take(&root, 2), Ok(Checked::Skipped));
        assert_eq!(current(Some(&root)).source, "1111111");
        assert_eq!(
            take(&root, 3),
            Ok(Checked::New(version(3))),
            "a newer one is taken"
        );
        assert_eq!(roll_back(&root), Ok("1111111".to_owned()));
        let by_hand = update(&root, true, 1, || Ok(version(3)), |_, file| Ok(good(file)));
        assert_eq!(
            by_hand,
            Ok(Checked::New(version(3))),
            "the button takes it again"
        );
        assert_eq!(roll_back(&root), Ok("1111111".to_owned()));
        assert_eq!(roll_back(&root), Ok("the bundled data".to_owned()));
        assert_eq!(current(Some(&root)).source, "bundled");
        assert!(roll_back(&root).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_damaged_file_falls_back_to_the_bundled_copy() {
        let root = temp("damaged");
        take(&root, 1).unwrap();
        std::fs::write(root.join(version(1).commit).join("boats.tsv"), "junk").unwrap();
        let data = current(Some(&root));
        assert_eq!(data.source, "1111111, part bundled");
        assert!(data.transports.iter().any(|t| t.kind == "boats"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_answer_from_upstream_is_not_trusted() {
        let good = r#"[{"sha":"4fd7d4a220c06781145dd7ba21e9a1e46ed0fc27","commit":{"committer":{"date":"2026-11-03T07:19:00Z"}}}]"#;
        assert_eq!(
            parse_latest(good),
            Ok(Version {
                commit: COMMIT.to_owned(),
                date: "2026-11-03".to_owned()
            })
        );
        assert!(parse_latest(r#"[{"sha":"../../../etc"}]"#).is_err());
        assert!(parse_latest("[]").is_err());
        assert!(parse_latest("<html>").is_err());
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "reaches upstream"]
    fn takes_the_real_newest_version() {
        let root = temp("real");
        let checked = update(&root, true, 1, latest, download);
        println!("{checked:?}");
        let data = current(Some(&root));
        println!(
            "{} rows, {} climbs, {} items ({})",
            data.transports.len(),
            data.climbs.len(),
            data.items.len(),
            data.source
        );
        assert!(matches!(checked, Ok(Checked::New(_))), "{checked:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn with_no_version_everything_is_bundled() {
        let root = temp("bundled");
        let data = current(Some(&root));
        fs::remove_dir_all(root).unwrap();
        assert_eq!(data.source, "bundled");
        assert!(data.transports.iter().any(|t| t.name == "Varrock Teleport"));
        assert!(data.transports.iter().any(|t| t.kind == "charter_ships"));
        let trips = |kind: &str| {
            data.transports
                .iter()
                .filter(|t| t.kind == kind && t.origin.is_some() && t.destination.is_some())
                .count()
        };
        assert!(trips("boats") > 100 && trips("ships") > 30 && trips("minecarts") > 10);
        assert_eq!(trips("magic_carpets"), 13);
        assert_eq!(trips("canoes"), 45);
        assert_eq!(trips("teleportation_portals"), 145);
        assert_eq!(trips("teleportation_boxes"), 40);
        assert_eq!(
            data.transports
                .iter()
                .filter(|t| t.kind == "teleportation_minigames")
                .count(),
            253
        );
        let whistle: Vec<_> = data
            .transports
            .iter()
            .filter(|t| t.kind == "quetzal_whistle")
            .collect();
        assert_eq!(whistle.len(), 14);
        assert!(
            whistle
                .iter()
                .all(|t| t.origin.is_none() && t.destination.is_some() && t.consumable)
        );
        for kind in [
            "quetzals",
            "spirit_trees",
            "gnome_gliders",
            "hot_air_balloons",
            "fairy_rings",
            "magic_mushtrees",
        ] {
            let starts = data
                .transports
                .iter()
                .filter(|t| t.kind == kind && t.origin.is_some() && t.destination.is_none())
                .count();
            let ends = data
                .transports
                .iter()
                .filter(|t| t.kind == kind && t.origin.is_none() && t.destination.is_some())
                .count();
            assert!(
                starts > 5 && ends > 3,
                "{kind}: {starts} starts, {ends} ends"
            );
        }
        let trips: Vec<_> = data
            .transports
            .iter()
            .filter(|t| t.kind == "transports")
            .collect();
        let barriers = trips
            .iter()
            .filter(|t| t.menu.starts_with("Pay-toll"))
            .count();
        assert!(barriers >= 12, "the barriers are kept");
        assert!(
            trips.iter().any(|t| t.menu == "Board Travel cart 2230"),
            "and the far hops"
        );
        assert!(
            trips.iter().all(|t| t.menu.starts_with("Pay-toll")
                || transports::is_far_hop(t)
                || transports::is_item_on(t)),
            "and nothing else of that file"
        );
        assert!(data.climbs.len() > 3000, "{} climbs", data.climbs.len());
        let plain = |t: &&Transport| t.kind != transports::SHORTCUT_KIND;
        assert!(data.climbs.iter().filter(plain).all(transports::is_climb));
        let door = data
            .climbs
            .iter()
            .find(|t| {
                t.menu == "Open Tree Door 1968"
                    && t.origin.is_some_and(|o| (o.x, o.y) == (2466, 3491))
            })
            .expect("the Tree Door");
        assert!(transports::is_link(door) && !transports::gated(door));
        assert!(data.climbs.iter().all(|t| !t.menu.starts_with("Pay-toll")));
        let rope = data
            .climbs
            .iter()
            .find(|t| t.menu == "Climb-up Rope 51647")
            .expect("the rope up");
        assert_eq!(
            (
                rope.origin.map(|t| t.plane),
                rope.destination.map(|t| t.plane)
            ),
            (Some(0), Some(2))
        );
        assert!(
            data.climbs
                .iter()
                .any(|t| t.origin.is_some_and(|o| o.y < 6400)
                    && t.destination.is_some_and(|d| d.y >= 6400)),
            "into the underground"
        );
        let gated = data
            .transports
            .iter()
            .filter(|t| t.kind == transports::GATED_KIND || t.kind == transports::LINK_GATED_KIND)
            .count();
        assert_eq!(
            gated,
            data.climbs
                .iter()
                .filter(plain)
                .filter(|t| transports::gated(t))
                .count()
        );
        let shortcuts: Vec<_> = data
            .climbs
            .iter()
            .filter(|t| t.kind == transports::SHORTCUT_KIND)
            .collect();
        assert!(shortcuts.len() > 500, "{} shortcuts", shortcuts.len());
        assert!(shortcuts.iter().all(|t| transports::is_shortcut(t)));
        let pipe = shortcuts
            .iter()
            .find(|t| {
                t.menu == "Squeeze-through Obstacle pipe 16511"
                    && t.origin
                        .is_some_and(|o| (o.x, o.y, o.plane) == (3149, 9906, 0))
            })
            .expect("the Varrock sewer pipe, west to east");
        assert!(
            pipe.destination
                .is_some_and(|d| (d.x, d.y, d.plane) == (3155, 9906, 0))
        );
        assert!(
            pipe.skills
                .iter()
                .any(|s| s.name == "Agility" && s.level == 51)
        );
        let sent = data
            .transports
            .iter()
            .filter(|t| t.kind == transports::SHORTCUT_GATED_KIND)
            .count();
        assert_eq!(
            sent,
            shortcuts.iter().filter(|t| transports::gated(t)).count()
        );
        assert!(
            data.transports
                .iter()
                .all(|t| t.kind != transports::SHORTCUT_KIND || transports::is_item_on(t)),
            "scripts get only the gated copies, and the items used on an object"
        );
        assert!(gated > 0 && gated < 1000, "{gated} gated climbs");
        assert!(
            data.transports
                .iter()
                .filter(|t| t.kind == transports::LINK_GATED_KIND)
                .all(|t| transports::is_link(t) || transports::is_gate(t)),
            "the links and doors the script checks"
        );
        assert!(
            data.items
                .iter()
                .any(|i| i.name == "COINS" && i.ids == [995])
        );
    }
}
