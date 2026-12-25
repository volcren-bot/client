use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::package::{MANIFEST, Manifest, manifest_in};

include!(concat!(env!("OUT_DIR"), "/bundled_plugins.rs"));

type Files = &'static [(&'static str, &'static [u8])];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Missing,
    Current,
    Outdated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub state: State,
}

fn manifest(id: &str, files: Files) -> Result<Manifest, String> {
    let (_, bytes) = files
        .iter()
        .find(|(name, _)| *name == MANIFEST)
        .ok_or_else(|| format!("{id}: {MANIFEST} is missing"))?;
    Manifest::parse(bytes).map_err(|error| format!("{id}: {error}"))
}

fn state(dir: &Path, version: &str) -> State {
    if !dir.exists() {
        return State::Missing;
    }
    match manifest_in(dir) {
        Ok(installed) if installed.version == version => State::Current,
        _ => State::Outdated,
    }
}

pub fn list(folder: &Path) -> Result<Vec<Plugin>, String> {
    BUNDLED
        .iter()
        .map(|(id, files)| {
            let manifest = manifest(id, files)?;
            Ok(Plugin {
                state: state(&folder.join(id), &manifest.version),
                id: (*id).to_owned(),
                name: manifest.name,
                version: manifest.version,
            })
        })
        .collect()
}

fn find(id: &str) -> Result<(&'static str, Files), String> {
    BUNDLED
        .iter()
        .find(|(known, _)| *known == id)
        .copied()
        .ok_or_else(|| format!("No plugin is called {id}"))
}

fn remove(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn set_aside(folder: &Path, id: &str) -> io::Result<PathBuf> {
    let old = folder.join(format!(".old-{id}"));
    remove(&old)?;
    match fs::rename(folder.join(id), &old) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(old),
    }
}

fn write(dir: &Path, files: Files) -> io::Result<()> {
    remove(dir)?;
    for (name, bytes) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, bytes)?;
    }
    Ok(())
}

pub fn install(folder: &Path, id: &str) -> Result<(), String> {
    let (id, files) = find(id)?;
    let new = folder.join(format!(".new-{id}"));
    write(&new, files)
        .and_then(|()| set_aside(folder, id))
        .and_then(|old| {
            fs::rename(&new, folder.join(id))?;
            remove(&old)
        })
        .map_err(|error| format!("Cannot install {id}: {error}"))
}

pub fn uninstall(folder: &Path, id: &str) -> Result<(), String> {
    let (id, _) = find(id)?;
    set_aside(folder, id)
        .and_then(|old| remove(&old))
        .map_err(|error| format!("Cannot uninstall {id}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::package::scan;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("bundled-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn state(&self, id: &str) -> State {
            let plugins = list(&self.0).unwrap();
            plugins.iter().find(|plugin| plugin.id == id).unwrap().state
        }

        fn names(&self) -> Vec<String> {
            fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn every_bundled_plugin_installs_and_loads() {
        let folder = Folder::new("all");
        for (id, _) in BUNDLED {
            install(&folder.0, id).unwrap();
            assert_eq!(folder.state(id), State::Current);
        }
        let (packages, problems) = scan(&folder.0, Path::new("data"));
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(packages.len(), BUNDLED.len());
    }

    #[test]
    fn installing_replaces_the_whole_folder_and_uninstalling_removes_it() {
        let folder = Folder::new("replace");
        let id = BUNDLED[0].0;
        let dir = folder.0.join(id);
        assert_eq!(folder.state(id), State::Missing);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("left_over.luau"), "").unwrap();
        assert_eq!(folder.state(id), State::Outdated);
        install(&folder.0, id).unwrap();
        assert_eq!(folder.state(id), State::Current);
        assert!(!dir.join("left_over.luau").exists());
        assert_eq!(folder.names(), [id]);
        uninstall(&folder.0, id).unwrap();
        uninstall(&folder.0, id).unwrap();
        assert!(folder.names().is_empty());
    }

    #[test]
    fn only_a_bundled_plugin_can_be_installed_or_uninstalled() {
        let folder = Folder::new("unknown");
        fs::create_dir_all(folder.0.join("mine")).unwrap();
        for id in ["mine", "..", ""] {
            assert!(install(&folder.0, id).is_err());
            assert!(uninstall(&folder.0, id).is_err());
        }
        assert_eq!(folder.names(), ["mine"]);
    }
}
