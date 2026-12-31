use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use crypto_box::{PublicKey, SecretKey, aead::OsRng};
use decode::account::{Change, Field, Group, Page, Pick, Toggle, WorldRow};
use serde::{Deserialize, Serialize};

use crate::{
    account::Settings,
    bank_pin::parse_pin,
    house::{Altar, BOX, BoxTier, PIECES},
    transports::{FAIRY_RING_WAYS, TYPES, fairy_ring_way},
};

const KEY_FILE: &str = "pin.key";
const HASH_LENGTH: usize = 64;
const MOST_BYTES: u64 = 1 << 16;
const NONE: (&str, &str) = ("", "None");
const DEFAULT_LAMP_SKILL: &str = "Herblore";
const LAMP_SKILLS: [&str; 24] = [
    "Agility",
    "Attack",
    "Construction",
    "Cooking",
    "Crafting",
    "Defence",
    "Farming",
    "Firemaking",
    "Fishing",
    "Fletching",
    "Herblore",
    "Hitpoints",
    "Hunter",
    "Magic",
    "Mining",
    "Prayer",
    "Ranged",
    "Runecraft",
    "Sailing",
    "Slayer",
    "Smithing",
    "Strength",
    "Thieving",
    "Woodcutting",
];

pub type Key = [u8; 32];

pub fn new_secret() -> Key {
    SecretKey::generate(&mut OsRng).to_bytes()
}

pub fn public_key(secret: &Key) -> Key {
    *SecretKey::from(*secret).public_key().as_bytes()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPin {
    key: Key,
    sealed: Vec<u8>,
}

impl SealedPin {
    fn new(key: &Key, hash: &str, pin: &str) -> Option<Self> {
        let sealed = PublicKey::from(*key).seal(&mut OsRng, format!("{hash}{pin}").as_bytes());
        Some(Self {
            key: *key,
            sealed: sealed.ok()?,
        })
    }

    pub fn open(&self, secret: &Key, hash: &str) -> Option<String> {
        let plain = SecretKey::from(*secret).unseal(&self.sealed).ok()?;
        let plain = String::from_utf8(plain).ok()?;
        let pin = plain.strip_prefix(hash)?;
        parse_pin(pin)?;
        Some(pin.to_owned())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub pin: Option<SealedPin>,
    pub lamp_skill: String,
    pub transports_off: Vec<String>,
    pub house: Vec<String>,
    pub fairy_ring: String,
    pub worlds: BTreeMap<i32, bool>,
}

impl Entry {
    pub fn lamp_skill(&self) -> &'static str {
        LAMP_SKILLS
            .into_iter()
            .find(|skill| *skill == self.lamp_skill)
            .unwrap_or(DEFAULT_LAMP_SKILL)
    }

    pub fn settings(&self) -> Settings {
        Settings {
            off: self.transports_off.clone(),
            house: self.house.clone(),
            fairy_ring: fairy_ring_way(&self.fairy_ring).0.to_owned(),
        }
    }

    pub fn pin_for(&self, key: &Key) -> Option<&SealedPin> {
        self.pin.as_ref().filter(|pin| pin.key == *key)
    }

    pub fn set_pin(&mut self, key: &Key, hash: &str, pin: &str) -> bool {
        self.change(hash, Some(key), &Change::Pin(pin.to_owned()))
    }

    pub fn change(&mut self, hash: &str, key: Option<&Key>, change: &Change) -> bool {
        edit_for(hash, key, change).map(|edit| edit(self)).is_some()
    }

    pub fn set_worlds(&mut self, known: &[WorldRow], ids: &[i32], on: bool) {
        for world in known.iter().filter(|world| ids.contains(&world.id)) {
            if world.on == on {
                self.worlds.remove(&world.id);
            } else {
                self.worlds.insert(world.id, on);
            }
        }
    }

    pub fn worlds(&self, known: &[WorldRow]) -> Vec<WorldRow> {
        let mut worlds = known.to_vec();
        crate::worlds::choose(&mut worlds, &self.worlds);
        worlds
    }

    pub fn page(&self, hash: &str, key: Option<&Key>) -> Page {
        let toggles = |all: &mut dyn Iterator<Item = (&str, &str)>, on: &dyn Fn(&str) -> bool| {
            all.map(|(id, label)| Toggle {
                id: id.to_owned(),
                label: label.to_owned(),
                on: on(id),
            })
            .collect()
        };
        Page {
            hash: hash.to_owned(),
            pin_ready: key.is_some(),
            pin_saved: key.is_some_and(|key| self.pin_for(key).is_some()),
            lamp_skill: Pick::new(LAMP_SKILLS.map(|skill| (skill, skill)), self.lamp_skill()),
            jewellery_box: Pick::new(
                std::iter::once(NONE).chain(BoxTier::ALL.map(|tier| (tier.label(), tier.label()))),
                BoxTier::saved(&self.house).map_or("", BoxTier::label),
            ),
            altar: Pick::new(
                std::iter::once(NONE).chain(Altar::ALL.map(|altar| (altar.label(), altar.label()))),
                Altar::saved(&self.house).map_or("", Altar::label),
            ),
            house: toggles(&mut single_pieces(), &|kind| {
                self.house.iter().any(|built| built == kind)
            }),
            fairy_ring: Pick::new(
                FAIRY_RING_WAYS.iter().copied(),
                fairy_ring_way(&self.fairy_ring).0,
            ),
            transports: toggles(&mut TYPES.iter().copied(), &|name| {
                !self.transports_off.iter().any(|off| off == name)
            }),
            ..Page::default()
        }
    }
}

fn is_hash(text: &str) -> bool {
    text.len() == HASH_LENGTH && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::metadata(path) {
        Ok(found) if found.len() > MOST_BYTES => Err(format!("{} is too large", path.display())),
        Ok(_) => fs::read(path)
            .map(Some)
            .map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

#[derive(Clone, Debug)]
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    fn file(&self, hash: &str) -> Result<PathBuf, String> {
        is_hash(hash)
            .then(|| self.0.join(format!("{hash}.json")))
            .ok_or_else(|| "that isn't an account's hash".to_owned())
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let fresh = path.with_extension(format!("{}.new", std::process::id()));
        fs::create_dir_all(&self.0)
            .and_then(|()| fs::write(&fresh, bytes))
            .and_then(|()| fs::rename(&fresh, path))
            .map_err(|error| {
                let _ = fs::remove_file(&fresh);
                format!("{}: {error}", path.display())
            })
    }

    pub fn load(&self, hash: &str) -> Result<Option<Entry>, String> {
        let path = self.file(hash)?;
        read(&path)?
            .map(|bytes| {
                serde_json::from_slice(&bytes)
                    .map_err(|error| format!("{}: {error}", path.display()))
            })
            .transpose()
    }

    pub fn save(&self, hash: &str, entry: &Entry) -> Result<(), String> {
        let bytes = serde_json::to_vec(entry).map_err(|error| error.to_string())?;
        self.write(&self.file(hash)?, &bytes)
    }

    pub fn hashes(&self) -> Vec<String> {
        let files = fs::read_dir(&self.0).into_iter().flatten().flatten();
        files
            .filter_map(|file| {
                let name = file.file_name().into_string().ok()?;
                let hash = name.strip_suffix(".json")?;
                is_hash(hash).then(|| hash.to_owned())
            })
            .collect()
    }

    pub fn key(&self) -> Result<Option<Key>, String> {
        Ok(read(&self.0.join(KEY_FILE))?.and_then(|bytes| bytes.try_into().ok()))
    }

    pub fn save_key(&self, key: &Key) -> Result<(), String> {
        self.write(&self.0.join(KEY_FILE), key)
    }
}

fn single_pieces() -> impl Iterator<Item = (&'static str, &'static str)> {
    PIECES
        .iter()
        .filter(|(kind, _, _)| *kind != BOX && Altar::of_piece(kind).is_none())
        .map(|&(kind, label, _)| (kind, label))
}

type Edit = Box<dyn FnOnce(&mut Entry)>;

fn edit_for(hash: &str, key: Option<&Key>, change: &Change) -> Option<Edit> {
    Some(match change {
        Change::Pin(pin) if pin.is_empty() => Box::new(|entry| entry.pin = None),
        Change::Pin(pin) => {
            parse_pin(pin)?;
            let sealed = SealedPin::new(key?, hash, pin)?;
            Box::new(move |entry| entry.pin = Some(sealed))
        }
        Change::Pick(Field::LampSkill, id) => {
            let skill = LAMP_SKILLS.into_iter().find(|skill| skill == id)?;
            Box::new(move |entry| entry.lamp_skill = skill.to_owned())
        }
        Change::Pick(Field::FairyRing, id) => {
            let (way, _) = *FAIRY_RING_WAYS.iter().find(|(way, _)| way == id)?;
            Box::new(move |entry| entry.fairy_ring = way.to_owned())
        }
        Change::Pick(Field::JewelleryBox, id) => {
            let tier = picked(&BoxTier::ALL, id, BoxTier::label)?;
            Box::new(move |entry| BoxTier::save(&mut entry.house, tier))
        }
        Change::Pick(Field::Altar, id) => {
            let altar = picked(&Altar::ALL, id, Altar::label)?;
            Box::new(move |entry| Altar::save(&mut entry.house, altar))
        }
        Change::Toggle(Group::House, id, on) => {
            let (kind, _) = single_pieces().find(|(kind, _)| kind == id)?;
            let on = *on;
            Box::new(move |entry| toggle(&mut entry.house, kind, on))
        }
        Change::Toggle(Group::Transports, id, on) => {
            let (name, _) = *TYPES.iter().find(|(name, _)| name == id)?;
            let off = !*on;
            Box::new(move |entry| toggle(&mut entry.transports_off, name, off))
        }
        Change::ReadHouse | Change::Worlds(..) | Change::Travel(_) => return None,
    })
}

fn picked<T: Copy>(all: &[T], id: &str, label: fn(T) -> &'static str) -> Option<Option<T>> {
    if id.is_empty() {
        return Some(None);
    }
    all.iter().copied().find(|&one| label(one) == id).map(Some)
}

fn toggle(list: &mut Vec<String>, name: &str, present: bool) {
    if present {
        if !list.iter().any(|item| item == name) {
            list.push(name.to_owned());
        }
    } else {
        list.retain(|item| item != name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank_pin::hash_name;

    fn temporary(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("accounts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Folder::new(path)
    }

    #[test]
    fn a_locked_pin_opens_only_with_the_secret_and_for_its_own_account() {
        let secret = new_secret();
        let key = public_key(&secret);
        let (hash, other) = (hash_name("a"), hash_name("b"));
        let mut entry = Entry::default();
        assert!(entry.set_pin(&key, &hash, "1234"));
        let pin = entry.pin_for(&key).unwrap();
        assert_eq!(pin.open(&secret, &hash).as_deref(), Some("1234"));
        assert_eq!(pin.open(&secret, &other), None);
        assert_eq!(pin.open(&key, &hash), None);
        assert_eq!(pin.open(&new_secret(), &hash), None);
        let mut tampered = pin.clone();
        *tampered.sealed.last_mut().unwrap() ^= 1;
        assert_eq!(tampered.open(&secret, &hash), None);
        let new_key = public_key(&new_secret());
        assert!(entry.page(&hash, Some(&key)).pin_saved);
        assert!(!entry.page(&hash, Some(&new_key)).pin_saved);
        assert!(entry.pin_for(&new_key).is_none());
    }

    #[test]
    fn a_folder_keeps_accounts_apart_and_never_the_pin_itself() {
        let folder = temporary("apart");
        let key = public_key(&new_secret());
        let (one, two) = (hash_name("one"), hash_name("two"));
        assert_eq!(folder.key(), Ok(None));
        assert_eq!(folder.load(&one), Ok(None));
        folder.save_key(&key).unwrap();
        assert_eq!(folder.key(), Ok(Some(key)));
        let mut entry = Entry::default();
        assert!(entry.set_pin(&key, &one, "9876"));
        folder.save(&one, &entry).unwrap();
        folder.save(&two, &Entry::default()).unwrap();
        assert_eq!(folder.load(&one), Ok(Some(entry)));
        assert_eq!(folder.load(&two), Ok(Some(Entry::default())));
        let saved = fs::read_to_string(folder.file(&one).unwrap()).unwrap();
        assert!(!saved.contains("9876"));
        assert_eq!(folder.hashes().len(), 2);
        fs::write(folder.file(&two).unwrap(), "{").unwrap();
        assert!(folder.load(&two).is_err());
        for name in ["", "../pin", &"A".repeat(64), &"0".repeat(63)] {
            assert!(folder.load(name).is_err(), "{name}");
        }
        fs::remove_dir_all(&folder.0).unwrap();
    }

    #[test]
    fn only_worlds_changed_from_their_default_are_saved() {
        let world = |id, on| WorldRow {
            id,
            region: 0,
            star: 1131,
            members: true,
            kind: decode::account::WorldKind::Normal,
            activity: String::new(),
            total_level: 0,
            on,
            barred: false,
        };
        let known = [world(301, true), world(302, true), world(577, false)];
        let on = |entry: &Entry| -> Vec<i32> {
            let worlds = entry.worlds(&known).into_iter();
            worlds.filter(|w| w.on).map(|w| w.id).collect()
        };
        let mut entry = Entry::default();
        assert_eq!(on(&entry), [301, 302]);
        entry.set_worlds(&known, &[302, 577, 9999], false);
        assert_eq!(entry.worlds, BTreeMap::from([(302, false)]));
        entry.set_worlds(&known, &[301, 302, 577], true);
        assert_eq!(entry.worlds, BTreeMap::from([(577, true)]));
        assert_eq!(on(&entry), [301, 302, 577]);
    }

    #[test]
    fn only_values_the_panel_offers_are_saved() {
        let hash = hash_name("a");
        let key = public_key(&new_secret());
        let mut entry = Entry::default();
        for pin in ["123", "12a4", "12345"] {
            assert!(!entry.set_pin(&key, &hash, pin));
        }
        assert!(!entry.change(&hash, None, &Change::Pin("1234".into())));
        assert!(entry.set_pin(&key, &hash, "1234"));
        assert!(entry.change(&hash, None, &Change::Pin(String::new())));
        for field in [
            Field::LampSkill,
            Field::FairyRing,
            Field::JewelleryBox,
            Field::Altar,
        ] {
            assert!(!entry.change(&hash, None, &Change::Pick(field, "Unknown".into())));
        }
        for group in [Group::House, Group::Transports] {
            let unknown = Change::Toggle(group, "unknown".into(), true);
            assert!(!entry.change(&hash, None, &unknown));
        }
        assert_eq!(entry, Entry::default());
    }

    #[test]
    fn the_page_and_scripts_get_what_was_changed_and_defaults_otherwise() {
        let hash = hash_name("a");
        let mut entry = Entry::default();
        let fresh = entry.page(&hash, None);
        assert!(!fresh.pin_ready && !fresh.pin_saved);
        assert!(fresh.transports.iter().all(|toggle| toggle.on));
        assert!(fresh.house.iter().all(|toggle| !toggle.on));
        assert_eq!(entry.lamp_skill(), "Herblore");
        assert_eq!(entry.settings().fairy_ring, "ardougne_cloak");
        let pick = |field, id: &str| Change::Pick(field, id.into());
        for change in [
            pick(Field::LampSkill, "Slayer"),
            pick(Field::FairyRing, "house"),
            pick(Field::JewelleryBox, "Fancy"),
            pick(Field::Altar, "Occult"),
            Change::Toggle(Group::House, "pool".into(), true),
            Change::Toggle(Group::Transports, "items".into(), false),
        ] {
            assert!(entry.change(&hash, None, &change));
        }
        let page = entry.page(&hash, None);
        let shown = |pick: &Pick| pick.options[pick.picked].id.clone();
        assert_eq!(shown(&page.lamp_skill), "Slayer");
        assert_eq!(shown(&page.fairy_ring), "house");
        assert_eq!(shown(&page.jewellery_box), "Fancy");
        assert_eq!(shown(&page.altar), "Occult");
        let flipped = |toggles: &[Toggle], on: bool| -> Vec<String> {
            let toggles = toggles.iter().filter(|toggle| toggle.on == on);
            toggles.map(|toggle| toggle.id.clone()).collect()
        };
        assert_eq!(flipped(&page.house, true), ["pool"]);
        assert_eq!(flipped(&page.transports, false), ["items"]);
        assert_eq!(entry.settings().off, ["items"]);
        assert_eq!(entry.settings().fairy_ring, "house");
    }
}
