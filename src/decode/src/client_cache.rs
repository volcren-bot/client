use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::PathBuf,
    ptr::null_mut,
};

use windows_sys::{
    Wdk::System::SystemInformation::NtQuerySystemInformation,
    Win32::{
        Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, STATUS_INFO_LENGTH_MISMATCH},
        Storage::FileSystem::{FILE_TYPE_DISK, GetFileType, GetFinalPathNameByHandleW},
        System::Threading::{GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE},
    },
};

use crate::js5::{DATA_FILE, Store};

const SYSTEM_EXTENDED_HANDLE_INFORMATION: i32 = 64;
const FIRST_LIST_WORDS: usize = 1 << 17;
const MAX_LIST_WORDS: usize = 1 << 25;
const LIST_HEADER_WORDS: usize = 2;
const MAX_PATH_UNITS: usize = 1 << 15;

#[repr(C)]
#[derive(Clone, Copy)]
struct OpenHandle {
    object: usize,
    pid: usize,
    value: usize,
    access: u32,
    trace: u16,
    kind: u16,
    attributes: u32,
    reserved: u32,
}

pub fn open(pid: u32) -> Result<Store, String> {
    Store::open(&folder(pid)?)
}

fn folder(pid: u32) -> Result<PathBuf, String> {
    let process = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, pid) };
    if process.is_null() {
        return Err(format!(
            "couldn't open client {pid}: {}",
            io::Error::last_os_error()
        ));
    }
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let handles = handles_of(pid)?;
    let mut buffer = vec![0u16; MAX_PATH_UNITS];
    let mut files = 0;
    let mut unnamed = 0;
    let mut last_error = None;
    for &value in &handles {
        let Some(file) = duplicate(&process, value) else {
            continue;
        };
        if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
            continue;
        }
        files += 1;
        match path_of(&file, &mut buffer) {
            Ok(mut path) => {
                if path.file_name().is_some_and(|name| name == DATA_FILE) {
                    path.pop();
                    return Ok(path);
                }
            }
            Err(error) => {
                unnamed += 1;
                last_error = Some(error);
            }
        }
    }
    let unnamed = last_error.map_or_else(String::new, |error| {
        format!(", {unnamed} of them without a readable path, the last one because: {error}")
    });
    Err(format!(
        "client {pid} doesn't have {DATA_FILE} open ({} handles, {files} files{unnamed})",
        handles.len()
    ))
}

pub fn handles_of(pid: u32) -> Result<Vec<usize>, String> {
    let mut words = vec![0usize; FIRST_LIST_WORDS];
    loop {
        let mut needed = 0;
        let status = unsafe {
            NtQuerySystemInformation(
                SYSTEM_EXTENDED_HANDLE_INFORMATION,
                words.as_mut_ptr().cast(),
                size_of_val(words.as_slice()) as u32,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH && words.len() < MAX_LIST_WORDS {
            let wanted = words.len().max(needed as usize / size_of::<usize>()) * 2;
            words = vec![0; wanted.min(MAX_LIST_WORDS)];
            continue;
        }
        if status < 0 {
            return Err(format!(
                "Windows didn't list the open handles (status {status:#010x})"
            ));
        }
        let room = size_of_val(&words[LIST_HEADER_WORDS..]) / size_of::<OpenHandle>();
        let first = words[LIST_HEADER_WORDS..].as_ptr().cast::<OpenHandle>();
        let all = unsafe { std::slice::from_raw_parts(first, words[0].min(room)) };
        return Ok(all
            .iter()
            .filter(|handle| handle.pid == pid as usize)
            .map(|handle| handle.value)
            .collect());
    }
}

fn duplicate(process: &OwnedHandle, value: usize) -> Option<OwnedHandle> {
    let mut copy = null_mut();
    let copied = unsafe {
        DuplicateHandle(
            process.as_raw_handle(),
            value as _,
            GetCurrentProcess(),
            &mut copy,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    (copied != 0).then(|| unsafe { OwnedHandle::from_raw_handle(copy) })
}

fn path_of(file: &OwnedHandle, buffer: &mut [u16]) -> io::Result<PathBuf> {
    let len = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    match buffer.get(..len) {
        Some([]) => Err(io::Error::last_os_error()),
        Some(path) => Ok(PathBuf::from(String::from_utf16_lossy(path))),
        None => Err(io::ErrorKind::InvalidFilename.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    const OLD_SCAN_LIMIT: usize = 0x4000;

    #[test]
    fn finds_the_cache_behind_thousands_of_handles() {
        let dir = std::env::temp_dir().join(format!("client-cache-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let pid = std::process::id();
        let missing = open(pid).err().unwrap();
        assert!(missing.contains(DATA_FILE), "{missing}");

        let filler = dir.join("filler");
        fs::write(&filler, b"x").unwrap();
        let held: Vec<File> = (0..OLD_SCAN_LIMIT / 4 + 100)
            .map(|_| File::open(&filler).unwrap())
            .collect();
        fs::write(dir.join(DATA_FILE), b"cache").unwrap();
        let cache = File::open(dir.join(DATA_FILE)).unwrap();
        assert!(cache.as_raw_handle() as usize >= OLD_SCAN_LIMIT);

        let found = folder(pid);
        let opened = open(pid).map(drop);
        drop((cache, held));
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.unwrap().file_name(), dir.file_name());
        assert_eq!(opened, Ok(()));
    }
}
