use std::path::PathBuf;

use injector::accounts::{Folder, Key, new_secret, public_key};
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use serde::Deserialize;

use crate::session::{hex_decode, hex_encode};

const KEYRING_SERVICE: &str = "volcren-loader";
const SEALING_KEY: &str = "accounts-key";
const PIN_SECRET: &str = "pin-key";
const OLD_FILE: &str = "accounts.bin";
const AAD: &[u8] = b"volcren-accounts-v1";

#[derive(Deserialize)]
struct OldEntry {
    hash: String,
    pin: String,
    #[serde(default)]
    lamp_skill: String,
    #[serde(default)]
    transports_off: Vec<String>,
    #[serde(default)]
    house: Vec<String>,
    #[serde(default)]
    fairy_ring: String,
}

pub(crate) fn seal(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, String> {
    seal_with(key, AAD, plain)
}

pub(crate) fn seal_with(key: &[u8; 32], aad: &[u8], plain: &[u8]) -> Result<Vec<u8>, String> {
    let sealing = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(|e| e.to_string())?);
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|e| e.to_string())?;
    let mut data = plain.to_vec();
    sealing
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(aad),
            &mut data,
        )
        .map_err(|e| e.to_string())?;
    let mut out = nonce.to_vec();
    out.extend(data);
    Ok(out)
}

pub(crate) fn open(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    open_with(key, AAD, sealed)
}

pub(crate) fn open_with(key: &[u8], aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, rest) = sealed.split_at_checked(NONCE_LEN)?;
    let opening = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?);
    let mut data = rest.to_vec();
    let plain_len = opening
        .open_in_place(
            Nonce::try_assume_unique_for_key(nonce).ok()?,
            Aad::from(aad),
            &mut data,
        )
        .ok()?
        .len();
    data.truncate(plain_len);
    Some(data)
}

fn stored(user: &str) -> Result<(keyring::Entry, Option<Key>), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, user).map_err(|e| e.to_string())?;
    let key = match entry.get_password() {
        Ok(text) => Some(
            hex_decode(&text)
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or("the stored encryption key is malformed")?,
        ),
        Err(keyring::Error::NoEntry) => None,
        Err(e) => return Err(format!("the system keyring isn't available ({e})")),
    };
    Ok((entry, key))
}

fn stored_or(user: &str, fresh: impl FnOnce() -> Result<Key, String>) -> Result<Key, String> {
    let (entry, key) = stored(user)?;
    if let Some(key) = key {
        return Ok(key);
    }
    entry
        .set_password(&hex_encode(&fresh()?))
        .map_err(|e| e.to_string())?;
    stored(user)?
        .1
        .ok_or_else(|| "the system keyring didn't keep the encryption key".to_owned())
}

pub(crate) fn existing_key() -> Result<Option<Key>, String> {
    Ok(stored(SEALING_KEY)?.1)
}

pub(crate) fn create_key() -> Result<Key, String> {
    stored_or(SEALING_KEY, || {
        let mut fresh = [0u8; 32];
        SystemRandom::new()
            .fill(&mut fresh)
            .map_err(|e| e.to_string())?;
        Ok(fresh)
    })
}

fn pin_secret() -> Result<Option<Key>, String> {
    Ok(stored(PIN_SECRET)?.1)
}

fn old_path() -> Option<PathBuf> {
    crate::paths::project_dirs().map(|dirs| dirs.data_dir().join(OLD_FILE))
}

fn old_entries() -> Result<Vec<OldEntry>, String> {
    let path = old_path().ok_or("no data folder on this system")?;
    let sealed = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let key = existing_key()?.ok_or("the encryption key is missing from the system keyring")?;
    let plain = open(&key, &sealed)
        .ok_or("the file can't be decrypted with this machine's key (changed or corrupt)")?;
    serde_json::from_slice(&plain).map_err(|e| e.to_string())
}

fn import(folder: &Folder, key: &Key, old: Vec<OldEntry>) -> Result<(), String> {
    for old in old {
        if folder.load(&old.hash)?.is_some() {
            continue;
        }
        let mut entry = injector::accounts::Entry {
            lamp_skill: old.lamp_skill,
            transports_off: old.transports_off,
            house: old.house,
            fairy_ring: old.fairy_ring,
            ..Default::default()
        };
        if !old.pin.is_empty() && !entry.set_pin(key, &old.hash, &old.pin) {
            return Err("a saved PIN couldn't be locked".into());
        }
        folder.save(&old.hash, &entry)?;
    }
    Ok(())
}

fn keep_private(folder: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn prepare() -> Result<(), String> {
    let path = loader::backend::accounts_folder().ok_or("no data folder on this system")?;
    keep_private(&path)?;
    let folder = Folder::new(path);
    let key = public_key(&stored_or(PIN_SECRET, || Ok(new_secret()))?);
    let saved = folder.key()?;
    if saved == Some(key) {
        return Ok(());
    }
    let imported = if saved.is_none() {
        old_entries()
            .and_then(|old| import(&folder, &key, old))
            .map_err(|why| format!("the accounts saved before this version weren't moved: {why}"))
    } else {
        Ok(())
    };
    folder.save_key(&key)?;
    imported
}

#[derive(Clone)]
pub struct Accounts {
    folder: Option<Folder>,
    secret: fn() -> Result<Option<Key>, String>,
}

impl Accounts {
    pub fn saved() -> Self {
        Self {
            folder: loader::backend::accounts_folder().map(Folder::new),
            secret: pin_secret,
        }
    }

    fn entry(&self, hash: &str) -> Result<injector::accounts::Entry, String> {
        let folder = self
            .folder
            .as_ref()
            .ok_or("no data folder on this system")?;
        folder
            .load(hash)
            .map(Option::unwrap_or_default)
            .map_err(|why| format!("the account's settings can't be read: {why}"))
    }

    pub fn pin_for(&self, hash: &str) -> Result<Option<String>, String> {
        let entry = self.entry(hash)?;
        if entry.pin.is_none() {
            return Ok(None);
        }
        let Some(secret) = (self.secret)()? else {
            return Ok(None);
        };
        entry
            .pin_for(&public_key(&secret))
            .map(|pin| {
                pin.open(&secret, hash)
                    .ok_or_else(|| "the saved PIN is damaged, save it again".to_owned())
            })
            .transpose()
    }

    pub fn lamp_skill_for(&self, hash: &str) -> Result<String, String> {
        Ok(self.entry(hash)?.lamp_skill().to_owned())
    }

    fn all(&self) -> impl Iterator<Item = (String, injector::accounts::Entry)> {
        let hashes = self.folder.as_ref().map(Folder::hashes);
        hashes.into_iter().flatten().filter_map(|hash| {
            let entry = self.entry(&hash).ok()?;
            Some((hash, entry))
        })
    }

    pub fn settings_line(&self) -> String {
        let settings = self.all().map(|(hash, entry)| (hash, entry.settings()));
        injector::account::line(&settings.collect())
    }
}

#[cfg(test)]
pub mod tests {
    use injector::{accounts::Entry, bank_pin::hash_name};

    use super::*;

    fn secret() -> Result<Option<Key>, String> {
        Ok(Some([7; 32]))
    }

    pub fn accounts(name: &str, saved: Vec<(String, &str, Entry)>) -> Accounts {
        let path = std::env::temp_dir().join(format!("loader-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let folder = Folder::new(path);
        let key = public_key(&[7; 32]);
        for (hash, pin, mut entry) in saved {
            assert!(entry.set_pin(&key, &hash, pin));
            folder.save(&hash, &entry).unwrap();
        }
        Accounts {
            folder: Some(folder),
            secret,
        }
    }

    #[test]
    fn a_sealed_file_opens_only_with_its_key_and_unchanged() {
        let sealed = seal(&[7; 32], b"1234").unwrap();
        assert!(!sealed.windows(4).any(|w| w == b"1234"));
        assert_eq!(open(&[7; 32], &sealed).unwrap(), b"1234");
        assert!(open(&[8; 32], &sealed).is_none());
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(open(&[7; 32], &tampered).is_none());
        assert!(open(&[7; 32], &[1, 2, 3]).is_none());
    }

    #[test]
    fn accounts_saved_before_are_moved_once_with_their_pins() {
        let accounts = accounts("import", Vec::new());
        let folder = accounts.folder.clone().unwrap();
        let (one, two) = (hash_name("one"), hash_name("two"));
        let old = || -> Vec<OldEntry> {
            serde_json::from_str(&format!(
                r#"[{{"name":"main","hash":"{one}","pin":"1234","transports_off":["items"]}},
                    {{"name":"","hash":"{two}","pin":"","lamp_skill":"Slayer"}}]"#
            ))
            .unwrap()
        };
        let key = public_key(&[7; 32]);
        import(&folder, &key, old()).unwrap();
        assert_eq!(accounts.pin_for(&one), Ok(Some("1234".into())));
        assert_eq!(accounts.pin_for(&two), Ok(None));
        assert_eq!(accounts.lamp_skill_for(&one), Ok("Herblore".into()));
        assert_eq!(accounts.lamp_skill_for(&two), Ok("Slayer".into()));
        let mut changed = folder.load(&one).unwrap().unwrap();
        assert!(changed.set_pin(&key, &one, "9999"));
        folder.save(&one, &changed).unwrap();
        import(&folder, &key, old()).unwrap();
        assert_eq!(accounts.pin_for(&one), Ok(Some("9999".into())));
    }

    #[test]
    fn a_pin_locked_with_another_key_counts_as_none_saved() {
        let hash = hash_name("a");
        let entry = (hash.clone(), "1234", Entry::default());
        let mut accounts = accounts("other-key", vec![entry]);
        assert_eq!(accounts.pin_for(&hash), Ok(Some("1234".into())));
        accounts.secret = || Ok(Some([8; 32]));
        assert_eq!(accounts.pin_for(&hash), Ok(None));
        accounts.secret = || Ok(None);
        assert_eq!(accounts.pin_for(&hash), Ok(None));
        accounts.secret = || Err("no keyring".into());
        assert!(accounts.pin_for(&hash).is_err());
        assert_eq!(accounts.pin_for(&hash_name("nobody")), Ok(None));
    }

    #[test]
    fn scripts_get_what_is_saved_by_hash() {
        let hash = hash_name("a");
        let entry = Entry {
            transports_off: vec!["items".into()],
            ..Entry::default()
        };
        let accounts = accounts("settings", vec![(hash.clone(), "1234", entry)]);
        let line = accounts.settings_line();
        let sent = line.strip_prefix(injector::account::PREFIX).unwrap();
        let sent: injector::account::Accounts = serde_json::from_str(sent).unwrap();
        assert_eq!(sent[&hash].off, ["items"]);
        assert!(!line.contains("1234"));
    }
}
