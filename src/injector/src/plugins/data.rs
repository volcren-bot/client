use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::Value;

const MAX_BYTES: usize = 1 << 20;
const MAX_NAME: usize = 64;
const MAX_FILES: usize = 100;

fn file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let fits = (1..=MAX_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|letter| matches!(letter, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'));
    fits.then(|| dir.join(format!("{name}.json")))
        .ok_or_else(|| {
            format!("\"{name}\": saved data is named with up to {MAX_NAME} of a-z, 0-9, _ and -")
        })
}

pub fn load(dir: &Path, name: &str) -> Result<Option<Value>, String> {
    let path = file(dir, name)?;
    match fs::read(&path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{name} can't be read: {error}")),
    }
}

pub fn save(dir: &Path, name: &str, value: &Value) -> Result<(), String> {
    let path = file(dir, name)?;
    let bytes = value.to_string().into_bytes();
    if bytes.len() > MAX_BYTES {
        return Err(format!("{name} is larger than {} KB", MAX_BYTES >> 10));
    }
    let failed = |error: io::Error| format!("{name} can't be saved: {error}");
    fs::create_dir_all(dir).map_err(failed)?;
    if !path.exists() && fs::read_dir(dir).map_err(failed)?.count() >= MAX_FILES {
        return Err(format!("{name}: a plugin saves at most {MAX_FILES} files"));
    }
    let fresh = dir.join(format!("{name}.{}.new", std::process::id()));
    fs::write(&fresh, bytes).map_err(failed)?;
    fs::rename(&fresh, &path).map_err(|error| {
        let _ = fs::remove_file(&fresh);
        failed(error)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_saved_comes_back_and_names_stay_in_the_folder() {
        let dir = std::env::temp_dir().join(format!("plugin-data-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(load(&dir, "bank"), Ok(None));
        for value in [json!([[995, 4]]), json!({ "on": true })] {
            save(&dir, "bank", &value).unwrap();
            assert_eq!(load(&dir, "bank"), Ok(Some(value)));
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        for name in ["", "../bank", "a/b", "Bank", "a.b", &"x".repeat(65)] {
            assert!(save(&dir, name, &json!(1)).is_err(), "{name}");
        }
        assert!(save(&dir, "big", &json!("x".repeat(MAX_BYTES))).is_err());
        fs::write(dir.join("broken.json"), "{").unwrap();
        assert_eq!(load(&dir, "broken"), Ok(None));
        fs::remove_dir_all(&dir).unwrap();
    }
}
