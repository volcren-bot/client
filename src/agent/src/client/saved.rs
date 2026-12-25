use std::{
    io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

const SETTLED: Duration = Duration::from_millis(500);

pub trait Stored: Copy + PartialEq {
    const FILE: &'static str;
    const DEFAULT: Self;

    fn to_text(self) -> String;
    fn from_text(text: &str) -> Option<Self>;
}

struct Current<T> {
    value: T,
    changed: Option<Instant>,
}

pub struct Saved<T>(Mutex<Current<T>>);

impl<T: Stored> Saved<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(Current {
            value: T::DEFAULT,
            changed: None,
        }))
    }

    fn current(&self) -> MutexGuard<'_, Current<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> T {
        self.current().value
    }

    pub fn change(&self, change: impl FnOnce(&mut T)) {
        let mut current = self.current();
        let before = current.value;
        change(&mut current.value);
        if current.value != before {
            current.changed = Some(Instant::now());
        }
    }

    pub fn load(&self) {
        match path(T::FILE).and_then(|path| read(&path)) {
            Ok(saved) => self.current().value = saved.unwrap_or(T::DEFAULT),
            Err(error) => agent_log!("Cannot load {}: {error}.", T::FILE),
        }
    }

    fn save_after(&self, quiet: Duration) {
        let value = {
            let mut current = self.current();
            if current.changed.is_none_or(|at| at.elapsed() < quiet) {
                return;
            }
            current.changed = None;
            current.value
        };
        if let Err(error) = path(T::FILE).and_then(|path| write(&path, value)) {
            agent_log!("Cannot save {}: {error}.", T::FILE);
        }
    }

    pub fn save_when_settled(&self) {
        self.save_after(SETTLED);
    }

    pub fn save(&self) {
        self.save_after(Duration::ZERO);
    }
}

fn path(file: &str) -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|dir| Path::new(&dir).join("agent").join(file))
        .ok_or_else(|| io::Error::other("LOCALAPPDATA isn't set"))
}

fn write(path: &Path, value: impl Stored) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&partial, value.to_text())?;
    std::fs::rename(&partial, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })
}

fn read<T: Stored>(path: &Path) -> io::Result<Option<T>> {
    match std::fs::read_to_string(path) {
        Ok(text) => T::from_text(&text)
            .map(Some)
            .ok_or_else(|| io::Error::other("its content isn't valid")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Stored for u8 {
        const FILE: &'static str = "number.txt";
        const DEFAULT: Self = 7;

        fn to_text(self) -> String {
            self.to_string()
        }

        fn from_text(text: &str) -> Option<Self> {
            text.parse().ok()
        }
    }

    #[test]
    fn a_value_is_written_whole_and_read_back() {
        let dir = std::env::temp_dir().join(format!("saved-test-{}", std::process::id()));
        let path = dir.join("new").join("number.txt");
        assert_eq!(read::<u8>(&path).unwrap(), None);
        for value in [3_u8, 250] {
            write(&path, value).unwrap();
            assert_eq!(read(&path).unwrap(), Some(value));
        }
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1
        );
        std::fs::write(&path, "broken").unwrap();
        assert!(read::<u8>(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
