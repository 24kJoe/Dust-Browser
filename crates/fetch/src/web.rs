//! Loads small files from the web without the engine. Nothing is sent but the address: no cookies, and no name of the person or the profile.

use std::ffi::c_void;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self> {
        if handle.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

pub enum Problem {
    Offline(windows::core::Error),
    /// The site answered, but not with the file.
    Refused,
    TooLarge,
}

impl From<windows::core::Error> for Problem {
    fn from(e: windows::core::Error) -> Self {
        Self::Offline(e)
    }
}

pub struct Place<'a> {
    pub host: &'a str,
    pub port: u16,
    pub secure: bool,
}

/// Connections stay open for the next question as long as this lives.
pub struct Web(Handle);

impl Web {
    /// Gives up when a site takes longer than this for one step.
    pub fn new(patience_ms: i32) -> Result<Self> {
        unsafe {
            let session = Handle::new(WinHttpOpen(w!("Dust"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
            WinHttpSetTimeouts(session.0, patience_ms / 2, patience_ms / 2, patience_ms, patience_ms)?;
            Ok(Self(session))
        }
    }

    /// Windows' own way of loading a file. It follows redirects, but never from https to http, and refuses bad certificates.
    pub fn get(&self, place: &Place, path: &str, largest: usize) -> std::result::Result<Vec<u8>, Problem> {
        self.get_with(place, path, largest, "")
    }

    /// The same with more lines about the question.
    pub fn get_with(&self, place: &Place, path: &str, largest: usize, headers: &str) -> std::result::Result<Vec<u8>, Problem> {
        self.ask(place, path, largest, headers, None)
    }

    /// The same for a large file. `hears` is told how much is there already, and says whether to go on.
    pub fn load(&self, place: &Place, path: &str, largest: usize, hears: impl FnMut(usize) -> bool) -> std::result::Result<Vec<u8>, Problem> {
        let (_connection, request, status) = self.send("GET", place, path, "", None, WINHTTP_DISABLE_COOKIES)?;
        if status == 200 { read(&request, largest, hears) } else { Err(Problem::Refused) }
    }

    /// Sends a few words, as in a form.
    pub fn post(&self, place: &Place, path: &str, headers: &str, body: &[u8]) -> std::result::Result<Vec<u8>, Problem> {
        self.ask(place, path, 100_000, headers, Some(body))
    }

    /// Any other question, with the status and the words of the answer whatever it is. It never follows to another place either.
    pub fn say(&self, method: &str, place: &Place, path: &str, headers: &str, body: Option<&[u8]>, largest: usize) -> std::result::Result<(u32, Vec<u8>), Problem> {
        let (_connection, request, status) = self.send(method, place, path, headers, body, WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS)?;
        Ok((status, read(&request, largest, |_| true)?))
    }

    /// Asks for an answer that comes little by little. `hears` gets every part and says whether to go on. The answer is the status;
    /// nothing is heard with any but 200. It never follows to another place, as the lines may hold a key.
    pub fn stream(&self, place: &Place, path: &str, headers: &str, body: &[u8], mut hears: impl FnMut(&[u8]) -> bool) -> Result<u32> {
        let (_connection, request, status) = self.send("POST", place, path, headers, Some(body), WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS)?;
        let mut part = vec![0u8; 16 * 1024];
        while status == 200 {
            let (mut there, mut read) = (0, 0);
            unsafe {
                WinHttpQueryDataAvailable(request.0, &mut there)?;
                if there == 0 {
                    break;
                }
                WinHttpReadData(request.0, part.as_mut_ptr().cast(), there.min(part.len() as u32), &mut read)?;
            }
            if read == 0 || !hears(&part[..read as usize]) {
                break;
            }
        }
        Ok(status)
    }

    /// The answer has begun when this is done. The connection has to live as long as the request.
    fn send(&self, method: &str, place: &Place, path: &str, headers: &str, body: Option<&[u8]>, without: u32) -> Result<(Handle, Handle, u32)> {
        unsafe {
            let connection = Handle::new(WinHttpConnect(self.0.0, &HSTRING::from(place.host), place.port, 0))?;
            let flags = if place.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let request = Handle::new(WinHttpOpenRequest(connection.0, &HSTRING::from(method), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&without.to_ne_bytes()))?;
            let headers: Vec<u16> = headers.encode_utf16().collect();
            WinHttpSendRequest(request.0, Some(&headers).filter(|h| !h.is_empty()).map(Vec::as_slice), body.map(|b| b.as_ptr().cast()), body.map_or(0, |b| b.len() as u32), body.map_or(0, |b| b.len() as u32), 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            let (mut status, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut status).cast()), &mut size, std::ptr::null_mut())?;
            Ok((connection, request, status))
        }
    }

    fn ask(&self, place: &Place, path: &str, largest: usize, headers: &str, body: Option<&[u8]>) -> std::result::Result<Vec<u8>, Problem> {
        let (_connection, request, status) = self.send(if body.is_some() { "POST" } else { "GET" }, place, path, headers, body, WINHTTP_DISABLE_COOKIES)?;
        if status == 200 { read(&request, largest, |_| true) } else { Err(Problem::Refused) }
    }
}

fn read(request: &Handle, largest: usize, mut hears: impl FnMut(usize) -> bool) -> std::result::Result<Vec<u8>, Problem> {
    let (mut file, mut part) = (Vec::new(), vec![0u8; largest.min(256 * 1024)]);
    loop {
        let mut read = 0;
        unsafe {
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read)?;
        }
        if read == 0 {
            return Ok(file);
        }
        file.extend_from_slice(&part[..read as usize]);
        if file.len() > largest {
            return Err(Problem::TooLarge);
        }
        if !hears(file.len()) {
            return Err(Problem::Refused);
        }
    }
}
