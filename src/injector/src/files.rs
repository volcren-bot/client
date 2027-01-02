use std::{
    fs,
    path::Path,
    process,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let fresh = path.with_added_extension(format!("{}.tmp", process::id()));
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&fresh, bytes))
        .and_then(|()| fs::rename(&fresh, path))
        .map_err(|error| {
            let _ = fs::remove_file(&fresh);
            format!("{}: {error}", path.display())
        })
}

pub fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_into_new_folders_replaces_and_leaves_no_temporary_file() {
        let root = std::env::temp_dir().join(format!("files-{}", process::id()));
        let _ = fs::remove_dir_all(&root);
        let path = root.join("a/b.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");

        let taken = root.join("a/taken");
        fs::create_dir_all(taken.join("full")).unwrap();
        let error = write_atomic(&taken, b"three").unwrap_err();
        assert!(error.starts_with(&taken.display().to_string()), "{error}");

        let mut left: Vec<_> = fs::read_dir(root.join("a"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, ["b.json", "taken"]);
        fs::remove_dir_all(&root).unwrap();
    }
}
