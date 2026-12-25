use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use decode::plugins::clean;
use ipc::plugins::MAX_PLUGINS;
use serde::Deserialize;
use serde_json::Value;

use super::{consent::Consent, icon};
use crate::form;

pub const MANIFEST: &str = "manifest.json";
const MAIN: &str = "main.luau";
const ICON: &str = "icon.png";
const MAX_FILE: u64 = 2 << 20;
const MAX_FILES: usize = 200;
const MAX_DEPTH: usize = 4;
const MAX_NAME: usize = 24;
const MAX_CONSENT: usize = 400;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    order: Option<u32>,
    #[serde(default)]
    settings: Option<Value>,
    #[serde(default)]
    consent: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub order: Option<u32>,
    pub icon: Vec<u8>,
    pub dir: PathBuf,
    pub main: String,
    pub modules: HashMap<String, String>,
    pub settings: Vec<Value>,
    pub data: PathBuf,
    pub consent: Option<Consent>,
}

fn whole(field: &Value, key: &str) -> bool {
    field
        .get(key)
        .and_then(Value::as_i64)
        .is_some_and(|value| i32::try_from(value).is_ok())
}

fn settings(spec: Option<Value>) -> Result<Vec<Value>, String> {
    let Some(spec) = spec else {
        return Ok(Vec::new());
    };
    form::validate(&spec)?;
    let mut fields = form::fields(&spec).to_vec();
    for field in &mut fields {
        let kind = form::kind(field);
        let id = form::id(field).unwrap_or(kind).to_owned();
        match kind {
            "label" | "check" | "choice" => {}
            "number" if whole(field, "min") && whole(field, "max") => {}
            "number" => return Err(format!("{id}: a number needs a whole min and max")),
            _ => {
                return Err(format!(
                    "{id}: a plugin's setting is a label, check, choice or number"
                ));
            }
        }
        if let Some(default) = form::default_value(field) {
            field["default"] = default;
        }
    }
    Ok(fields)
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(io::Error::other("it is larger than 2 MB"));
    }
    Ok(bytes)
}

fn read_text(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|_| io::Error::other("it isn't UTF-8 text"))
}

fn problem(file: &str) -> impl Fn(io::Error) -> String + '_ {
    move |error| match error.kind() {
        io::ErrorKind::NotFound => format!("{file} is missing"),
        _ => format!("{file} can't be read: {error}"),
    }
}

fn collect(
    dir: &Path,
    prefix: &str,
    depth: usize,
    modules: &mut HashMap<String, String>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(problem(prefix))? {
        let entry = entry.map_err(problem(prefix))?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type().map_err(problem(&name))?;
        if kind.is_dir() && depth < MAX_DEPTH {
            collect(&entry.path(), &format!("{name}/"), depth + 1, modules)?;
        } else if kind.is_file() && name.ends_with(".luau") {
            if modules.len() == MAX_FILES {
                return Err(format!("it has more than {MAX_FILES} Luau files"));
            }
            let text = read_text(&entry.path()).map_err(problem(&name))?;
            modules.insert(name, text);
        }
    }
    Ok(())
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|error| format!("{MANIFEST}: {error}"))
    }
}

pub fn manifest_in(dir: &Path) -> Result<Manifest, String> {
    Manifest::parse(&read(&dir.join(MANIFEST)).map_err(problem(MANIFEST))?)
}

fn load(dir: &Path, id: &str, data: &Path) -> Result<Package, String> {
    let manifest = manifest_in(dir)?;
    let name = manifest.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(format!(
            "{MANIFEST}: name must have 1 to {MAX_NAME} characters"
        ));
    }
    if manifest.version.trim().is_empty() {
        return Err(format!("{MANIFEST}: version is empty"));
    }
    let settings =
        settings(manifest.settings).map_err(|error| format!("{MANIFEST}: settings: {error}"))?;
    let consent = manifest.consent.map(|text| text.trim().to_owned());
    if consent
        .as_ref()
        .is_some_and(|text| text.is_empty() || text.chars().count() > MAX_CONSENT)
    {
        return Err(format!(
            "{MANIFEST}: consent must have 1 to {MAX_CONSENT} characters"
        ));
    }
    let icon = read(&dir.join(ICON)).map_err(problem(ICON))?;
    let icon = icon::from_png(&icon).map_err(|error| format!("{ICON}: {error}"))?;
    let mut modules = HashMap::new();
    collect(dir, "", 0, &mut modules)?;
    let main = modules
        .get(MAIN)
        .cloned()
        .ok_or_else(|| format!("{MAIN} is missing"))?;
    Ok(Package {
        id: id.to_owned(),
        name: clean(name),
        order: manifest.order,
        icon,
        dir: dir.to_path_buf(),
        main,
        modules,
        settings,
        data: data.join(id),
        consent: consent.map(|text| Consent::new(text, data, id)),
    })
}

pub fn scan(folder: &Path, data: &Path) -> (Vec<Package>, Vec<String>) {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Default::default(),
        Err(error) => {
            let problem = format!("The plugins folder can't be read: {error}");
            return (Vec::new(), vec![problem]);
        }
    };
    let mut dirs: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            let id = entry.file_name().to_string_lossy().into_owned();
            (id, entry.path())
        })
        .filter(|(id, _)| !id.starts_with('.'))
        .collect();
    dirs.sort();
    let (mut packages, mut problems) = (Vec::new(), Vec::new());
    for (id, dir) in dirs {
        match load(&dir, &id, data) {
            Ok(package) => packages.push(package),
            Err(error) => problems.push(format!("{id}: {error}")),
        }
    }
    packages.sort_by_key(|package| package.order.unwrap_or(u32::MAX));
    for package in packages.drain(packages.len().min(MAX_PLUGINS)..) {
        problems.push(format!("{}: only {MAX_PLUGINS} plugins fit", package.id));
    }
    (packages, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("plugins-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, file: &str, bytes: &[u8]) {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        fn plugin(&self, id: &str, manifest: &str) {
            self.write(&format!("{id}/{MANIFEST}"), manifest.as_bytes());
            self.write(&format!("{id}/{MAIN}"), b"return nil");
            let icon = icon::png(30, 30, |_, _| [255; 4]);
            self.write(&format!("{id}/{ICON}"), &icon);
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const GOOD: &str = r#"{ "name": "Good", "version": "1.0.0" }"#;

    #[test]
    fn a_bad_plugin_is_named_and_leaves_the_others() {
        let folder = Folder::new("bad");
        folder.plugin("b_good", GOOD);
        folder.write("b_good/data/list.luau", b"return {}");
        folder.write("b_good/notes.txt", b"ignored");
        folder.plugin(
            "a_wrong",
            r#"{ "name": "Wrong", "version": "1", "extra": 1 }"#,
        );
        folder.write("c_empty/readme.md", b"");
        folder.plugin(".hidden", GOOD);
        let (packages, problems) = scan(&folder.0, Path::new("data"));
        assert_eq!(packages.len(), 1);
        assert_eq!((&*packages[0].id, &*packages[0].name), ("b_good", "Good"));
        let mut files: Vec<_> = packages[0].modules.keys().cloned().collect();
        files.sort();
        assert_eq!(files, ["data/list.luau", "main.luau"]);
        assert!(problems[0].starts_with("a_wrong: manifest.json: unknown field `extra`"));
        assert_eq!(problems[1], "c_empty: manifest.json is missing");
    }

    #[test]
    fn settings_are_the_kinds_a_panel_can_show_with_their_defaults() {
        let given = |field: &str| {
            let spec = format!(r#"{{ "fields": [{field}] }}"#);
            settings(Some(serde_json::from_str(&spec).unwrap()))
        };
        let choice = given(r#"{ "id": "a", "kind": "choice", "options": ["x", "y"] }"#).unwrap();
        assert_eq!(choice[0]["default"], "x");
        let number = r#"{ "id": "n", "kind": "number", "min": 2, "max": 9 }"#;
        assert_eq!(given(number).unwrap()[0]["default"], 2);
        assert!(given(r#"{ "id": "n", "kind": "number", "min": 2 }"#).is_err());
        assert!(given(r#"{ "id": "t", "kind": "text" }"#).is_err());
        assert_eq!(settings(None), Ok(Vec::new()));
    }

    #[test]
    fn a_missing_folder_is_no_problem_and_the_strip_has_a_limit() {
        let folder = Folder::new("many");
        assert!(
            scan(&folder.0.join("absent"), Path::new("data"))
                .1
                .is_empty()
        );
        for index in 0..=MAX_PLUGINS {
            folder.plugin(&format!("p{index}"), GOOD);
        }
        let (packages, problems) = scan(&folder.0, Path::new("data"));
        assert_eq!((packages.len(), problems.len()), (MAX_PLUGINS, 1));
        folder.plugin("z", r#"{ "name": "Z", "version": "1", "order": 1 }"#);
        let (packages, _) = scan(&folder.0, Path::new("data"));
        assert_eq!([&*packages[0].id, &*packages[1].id], ["z", "p0"]);
    }
}
