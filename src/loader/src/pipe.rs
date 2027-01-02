use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
};

use crate::log_view::{Log, View};

pub struct Pipe {
    path: PathBuf,
    file: File,
    pub next: u64,
}

impl Pipe {
    pub fn open(path: PathBuf, next: u64) -> Result<Self, String> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("Cannot pipe to {}: {e}", path.display()))?;
        Ok(Self { path, file, next })
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    fn append(&mut self, lines: impl IntoIterator<Item = impl AsRef<str>>) -> std::io::Result<()> {
        let mut text = String::new();
        for line in lines {
            text.push_str(line.as_ref());
            text.push('\n');
        }
        if text.is_empty() {
            return Ok(());
        }
        self.file.write_all(text.as_bytes())
    }
}

pub trait Rows {
    type Row;
    type Key;

    fn log(&self) -> &Log<Self::Row>;
    fn visible(&self) -> View<'_, Self::Row, Self::Key>;
    fn line(&self, row: &Self::Row) -> String;
    fn pipe(&mut self) -> &mut Option<Pipe>;

    fn finished(&self, rows: &[(u64, &Self::Row)]) -> usize {
        rows.len()
    }

    fn kept(&self) -> usize {
        self.log().len()
    }

    fn shown_text(&self) -> String {
        let visible = self.visible();
        (0..visible.len())
            .map(|index| self.line(&visible[index]))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn write_pipe(&mut self) -> Result<(), String> {
        let Some(next) = self.pipe().as_ref().map(|pipe| pipe.next) else {
            return Ok(());
        };
        let rows: Vec<_> = self.log().since(next).collect();
        let finished = self.finished(&rows);
        let next = rows
            .get(finished)
            .map_or(self.log().end(), |&(number, _)| number);
        let lines: Vec<String> = rows[..finished]
            .iter()
            .map(|(_, row)| self.line(row))
            .collect();
        let pipe = self.pipe();
        if let Some(pipe) = pipe {
            pipe.next = next;
        }
        write(pipe, lines)
    }
}

pub fn write(
    pipe: &mut Option<Pipe>,
    lines: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<(), String> {
    let Some(open) = pipe else {
        return Ok(());
    };
    let result = open
        .append(lines)
        .map_err(|e| format!("Stopped piping to {}: {e}", open.path.display()));
    if result.is_err() {
        *pipe = None;
    }
    result
}

pub fn stop(pipe: &mut Option<Pipe>) -> Option<String> {
    pipe.take()
        .map(|open| format!("Stopped piping to {}.", open.path.display()))
}

pub fn start(pipe: &mut Option<Pipe>, path: PathBuf, next: u64) -> Result<String, String> {
    let open = Pipe::open(path, next)?;
    let message = format!("Piping new lines to {}.", open.path.display());
    *pipe = Some(open);
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("volcren-pipe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn creates_the_file_and_appends_lines_to_what_it_holds() {
        let path = temp_file("appends.txt");
        let mut pipe = Some(Pipe::open(path.clone(), 0).unwrap());
        write(&mut pipe, ["one", "two"]).unwrap();
        write(&mut pipe, Vec::<String>::new()).unwrap();
        drop(pipe);
        let mut again = Some(Pipe::open(path.clone(), 0).unwrap());
        write(&mut again, ["three\nfour"]).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "one\ntwo\nthree\nfour\n"
        );
    }

    #[test]
    fn writing_to_no_pipe_does_nothing() {
        let mut pipe = None;
        assert_eq!(write(&mut pipe, ["line"]), Ok(()));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_failed_write_stops_the_pipe() {
        let mut pipe = Some(Pipe::open(PathBuf::from("/dev/full"), 0).unwrap());
        assert!(
            write(&mut pipe, ["line"])
                .unwrap_err()
                .starts_with("Stopped piping to /dev/full")
        );
        assert!(pipe.is_none());
    }
}
