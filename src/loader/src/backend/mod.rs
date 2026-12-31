use std::{
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use injector::{Client, Connection};
use serde::{Deserialize, Serialize};

#[cfg(windows)]
#[path = "native.rs"]
mod imp;
#[cfg(not(windows))]
#[path = "wine.rs"]
mod imp;
pub use imp::*;

pub fn data_folder() -> Option<PathBuf> {
    crate::paths::project_dirs().map(|dirs| dirs.data_dir().to_path_buf())
}

pub fn travel_folder() -> Option<PathBuf> {
    data_folder().map(|data| data.join("transports"))
}

pub fn accounts_folder() -> Option<PathBuf> {
    data_folder().map(|data| data.join("accounts"))
}

fn run_args(
    command: &mut std::process::Command,
    script: Option<impl AsRef<std::ffi::OsStr>>,
    sdk: Option<impl AsRef<std::ffi::OsStr>>,
) {
    command.arg("run");
    if let Some(script) = script {
        command.arg("--script").arg(script);
    }
    if let Some(sdk) = sdk {
        command.arg("--sdk").arg(sdk);
    }
}

fn plugin_args<'a>(verb: &'a str, ids: &'a [String]) -> Vec<&'a str> {
    std::iter::once(verb)
        .chain(ids.iter().map(String::as_str))
        .collect()
}

const AGENT_READY_TIMEOUT: Duration = Duration::from_secs(60);
const AGENT_READY_POLL: Duration = Duration::from_millis(500);

pub fn wait_for_agent(target: &Target, settings: &Settings) -> Result<(), String> {
    wait_until_scanned(AGENT_READY_TIMEOUT, AGENT_READY_POLL, || {
        agent_status(target, settings)
    })?
    .map(drop)
    .ok_or_else(|| "The client closed or its agent failed to start.".into())
}

pub fn wait_for_loaded_agent(
    target: &Target,
    settings: &Settings,
    version: &str,
) -> Result<Option<bool>, String> {
    wait_until_scanned(AGENT_READY_TIMEOUT, AGENT_READY_POLL, || {
        Ok(connection(target, settings)?.filter(|c| c.version == version))
    })
}

fn wait_until_scanned(
    timeout: Duration,
    poll: Duration,
    mut status: impl FnMut() -> Result<Option<Connection>, String>,
) -> Result<Option<bool>, String> {
    let start = Instant::now();
    loop {
        let Some(connection) = status()? else {
            return Ok(None);
        };
        if connection.offsets_found.is_some() {
            return Ok(connection.offsets_found);
        }
        if start.elapsed() >= timeout {
            return Err(format!(
                "The agent wasn't ready after {} seconds. Restart the client and try again.",
                timeout.as_secs()
            ));
        }
        thread::sleep(poll);
    }
}

pub const LOG_LINES: std::ops::RangeInclusive<usize> = 2000..=10_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub helper: String,
    pub sdk_dir: String,
    pub antiban: injector::antiban::Config,
    pub include_system_info: bool,
    pub log_lines: usize,
    pub log_timestamps: bool,
    #[serde(skip)]
    pub script_debugging: bool,
    #[serde(skip)]
    pub pinned: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        Self {
            helper: detect(&exe_dir, "injector.exe"),
            sdk_dir: String::new(),
            antiban: Default::default(),
            include_system_info: true,
            log_lines: *LOG_LINES.start(),
            log_timestamps: true,
            script_debugging: false,
            pinned: false,
        }
    }
}

fn detect(exe_dir: &Path, name: &str) -> String {
    let beside = exe_dir.join(name);
    let found = if beside.is_file() {
        Some(beside)
    } else {
        let cross = exe_dir.join("../x86_64-pc-windows-gnu");
        let profile = exe_dir.file_name().map(PathBuf::from).unwrap_or_default();
        [
            profile.as_path(),
            Path::new("fast"),
            Path::new("release"),
            Path::new("debug"),
        ]
        .iter()
        .map(|dir| cross.join(dir).join(name))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
    };
    found
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

impl Settings {
    pub fn with_helper(&self, helper: &Path) -> Self {
        let helper = helper.display().to_string();
        Self {
            pinned: self.pinned || helper != self.helper,
            helper,
            ..self.clone()
        }
    }

    pub fn fill_missing(&mut self) {
        self.resolve_paths(Self::default());
        self.log_lines = self.log_lines.clamp(*LOG_LINES.start(), *LOG_LINES.end());
    }

    fn resolve_paths(&mut self, detected: Self) {
        if !detected.helper.is_empty() {
            self.helper = detected.helper;
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub client: Client,
    pub location: Location,
}

impl Target {
    pub fn key(&self) -> String {
        format!(
            "{}:{}",
            self.location.label().unwrap_or_default(),
            self.client.pid
        )
    }
}

pub fn no_window(command: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    command
}

#[derive(Default)]
pub struct Scan {
    pub targets: Vec<Target>,
    pub errors: Vec<String>,
    pub agent_version: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detected_files_replace_saved_paths_which_stay_only_when_nothing_is_found() {
        let with = |helper: &str| Settings {
            helper: helper.into(),
            ..Default::default()
        };
        let mut saved = with("saved.exe");
        saved.resolve_paths(with("detected.exe"));
        assert_eq!(saved.helper, "detected.exe");
        let mut saved = with("saved.exe");
        saved.resolve_paths(with(""));
        assert_eq!(saved.helper, "saved.exe");
    }

    fn status(offsets_found: Option<bool>) -> Result<Option<Connection>, String> {
        Ok(Some(Connection {
            version: String::new(),
            protocol: 0,
            width: 0,
            height: 0,
            mouse_x: None,
            mouse_y: None,
            offsets_found,
        }))
    }

    #[test]
    fn a_wait_lasts_until_the_agent_finished_its_scan() {
        for done in [true, false] {
            let mut answers = [None, None, Some(done)].into_iter();
            let waited = wait_until_scanned(Duration::from_secs(60), Duration::ZERO, || {
                status(answers.next().expect("polled after the scan ended"))
            });
            assert_eq!(waited, Ok(Some(done)));
            assert_eq!(answers.next(), None);
        }
    }

    #[test]
    fn a_wait_gives_up_on_an_agent_that_is_gone_or_never_ready() {
        let wait = |answer: fn() -> Result<Option<Connection>, String>| {
            wait_until_scanned(Duration::ZERO, Duration::ZERO, answer)
        };
        assert!(wait(|| status(None)).unwrap_err().contains("wasn't ready"));
        assert_eq!(wait(|| Ok(None)), Ok(None));
        assert_eq!(wait(|| Err("no helper".into())), Err("no helper".into()));
    }

    #[test]
    fn a_local_build_uses_the_newest_cross_build_in_its_target_folder() {
        let root = std::env::temp_dir().join(format!("volcren-target-{}", std::process::id()));
        let exe_dir = root.join("debug");
        let cross = root.join("x86_64-pc-windows-gnu");
        for dir in [&exe_dir, &cross.join("release"), &cross.join("fast")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(cross.join("release/injector.exe"), b"").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(cross.join("fast/injector.exe"), b"").unwrap();
        assert!(detect(&exe_dir, "injector.exe").ends_with("fast/injector.exe"));
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(cross.join("release/injector.exe"), b"").unwrap();
        assert!(detect(&exe_dir, "injector.exe").ends_with("release/injector.exe"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_installed_release_finds_its_files_next_to_the_executable() {
        let dir = std::env::temp_dir().join(format!("volcren-detect-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("injector.exe"), b"").unwrap();
        assert!(detect(&dir, "injector.exe").ends_with("injector.exe"));
        assert_eq!(detect(&dir, "missing.exe"), "");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
