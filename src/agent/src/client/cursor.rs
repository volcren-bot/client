use std::{
    io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

pub const SIZES: RangeInclusive<u8> = 4..=64;
const SETTLED: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Off,
    Cross,
    Dot,
    X,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::Off, Self::Cross, Self::X, Self::Dot];

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Cross => "Cross",
            Self::Dot => "Dot",
            Self::X => "X",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub style: Style,
    pub color: i32,
    pub size: u8,
}

const DEFAULT: Cursor = Cursor {
    style: Style::Cross,
    color: 0xff_0000,
    size: 20,
};

impl Cursor {
    fn to_text(self) -> String {
        format!("{} {:06X} {}\n", self.style.name(), self.color, self.size)
    }

    fn from_text(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let (style, color, size) = (words.next()?, words.next()?, words.next()?);
        if words.next().is_some() || color.len() != 6 {
            return None;
        }
        Some(Self {
            style: Style::ALL.into_iter().find(|s| s.name() == style)?,
            color: u32::from_str_radix(color, 16).ok()? as i32,
            size: size.parse().ok().filter(|size| SIZES.contains(size))?,
        })
    }
}

struct Current {
    cursor: Cursor,
    changed: Option<Instant>,
}

static CURRENT: Mutex<Current> = Mutex::new(Current {
    cursor: DEFAULT,
    changed: None,
});

fn current() -> MutexGuard<'static, Current> {
    CURRENT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn get() -> Cursor {
    current().cursor
}

pub fn change(change: impl FnOnce(&mut Cursor)) {
    let mut current = current();
    let before = current.cursor;
    change(&mut current.cursor);
    if current.cursor != before {
        current.changed = Some(Instant::now());
    }
}

fn path() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|dir| Path::new(&dir).join("agent").join("cursor.txt"))
        .ok_or_else(|| io::Error::other("LOCALAPPDATA isn't set"))
}

fn write(path: &Path, cursor: Cursor) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&partial, cursor.to_text())?;
    std::fs::rename(&partial, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })
}

fn read(path: &Path) -> io::Result<Option<Cursor>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Cursor::from_text(&text)
            .map(Some)
            .ok_or_else(|| io::Error::other("the file isn't a saved cursor")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn load() {
    match path().and_then(|path| read(&path)) {
        Ok(saved) => current().cursor = saved.unwrap_or(DEFAULT),
        Err(error) => agent_log!("Cannot load the saved cursor: {error}."),
    }
}

fn save_after(quiet: Duration) {
    let cursor = {
        let mut current = current();
        if current.changed.is_none_or(|at| at.elapsed() < quiet) {
            return;
        }
        current.changed = None;
        current.cursor
    };
    if let Err(error) = path().and_then(|path| write(&path, cursor)) {
        agent_log!("Cannot save the cursor: {error}.");
    }
}

pub fn save_when_settled() {
    save_after(SETTLED);
}

pub fn save() {
    save_after(Duration::ZERO);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_survives_a_save() {
        let dir = std::env::temp_dir().join(format!("cursor-test-{}", std::process::id()));
        let path = dir.join("new").join("cursor.txt");
        assert_eq!(read(&path).unwrap(), None);
        for style in Style::ALL {
            let cursor = Cursor {
                style,
                color: 0x00_12ef,
                size: 64,
            };
            write(&path, cursor).unwrap();
            assert_eq!(read(&path).unwrap(), Some(cursor));
        }
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            1
        );
        std::fs::write(&path, "broken").unwrap();
        assert!(read(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_cursor_is_refused() {
        for text in [
            "",
            "Cross",
            "Cross FF0000",
            "Ring FF0000 20",
            "Cross FF00 20",
            "Cross GG0000 20",
            "Cross FF0000 3",
            "Cross FF0000 65",
            "Cross FF0000 20 1",
        ] {
            assert_eq!(Cursor::from_text(text), None, "{text}");
        }
    }
}
