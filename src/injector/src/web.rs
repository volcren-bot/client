#[cfg(windows)]
pub use system::get;

#[cfg(not(windows))]
pub fn get(_url: &str, _most: usize) -> Result<String, String> {
    Err("only the Windows injector downloads".into())
}

#[cfg(windows)]
mod system {
    use std::{ffi::c_void, io, ptr};

    use windows_sys::Win32::Networking::WinHttp::*;

    const USER_AGENT: &str = "volcren-injector";
    const TIMEOUT_MS: i32 = 10_000;
    const HTTPS: u16 = 443;
    const CHUNK: usize = 64 * 1024;

    struct Handle(*mut c_void);

    impl Handle {
        fn new(raw: *mut c_void) -> Result<Self, String> {
            if raw.is_null() {
                return Err(last_error());
            }
            Ok(Self(raw))
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    fn last_error() -> String {
        let code = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        match code as u32 {
            ERROR_WINHTTP_TIMEOUT => "the server took too long".into(),
            ERROR_WINHTTP_NAME_NOT_RESOLVED | ERROR_WINHTTP_CANNOT_CONNECT => {
                "couldn't reach the server".into()
            }
            ERROR_WINHTTP_SECURE_FAILURE => "the server's certificate isn't trusted".into(),
            _ => format!("the download failed (error {code})"),
        }
    }

    fn done(result: i32) -> Result<(), String> {
        (result != 0).then_some(()).ok_or_else(last_error)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn get(url: &str, most: usize) -> Result<String, String> {
        let (host, path) = url
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .ok_or("not an https address")?;
        let (agent, host, path) = (wide(USER_AGENT), wide(host), wide(&format!("/{path}")));
        let session = Handle::new(unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        })?;
        done(unsafe {
            WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)
        })?;
        let connection =
            Handle::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), HTTPS, 0) })?;
        let request = Handle::new(unsafe {
            WinHttpOpenRequest(
                connection.0,
                ptr::null(),
                path.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        })?;
        done(unsafe { WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) })?;
        done(unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) })?;
        match status(&request)? {
            200 => read(&request, most),
            other => Err(format!("the server answered {other}")),
        }
    }

    fn status(request: &Handle) -> Result<u32, String> {
        let mut code = 0u32;
        let mut size = size_of::<u32>() as u32;
        done(unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                ptr::from_mut(&mut code).cast(),
                &mut size,
                ptr::null_mut(),
            )
        })?;
        Ok(code)
    }

    fn read(request: &Handle, most: usize) -> Result<String, String> {
        let mut body = Vec::new();
        let mut chunk = vec![0u8; CHUNK];
        loop {
            let mut got = 0u32;
            done(unsafe {
                WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut got,
                )
            })?;
            if got == 0 {
                return String::from_utf8(body).map_err(|_| "the answer isn't text".into());
            }
            body.extend_from_slice(&chunk[..got as usize]);
            if body.len() > most {
                return Err("the answer is too large".into());
            }
        }
    }
}
