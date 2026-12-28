//! One request over WinHTTP.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, w};

use crate::cookies::{Situation, is_same_site, jar};
use crate::download::{Download, Keep, Source, is_file};
use crate::loader::{Error, MAX_SIZE, Request, Response};
use crate::url::Url;

struct Handle(*mut c_void);

// WinHTTP handles can be used from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// What a server still has to send.
pub(crate) struct Rest {
    // In this order, the request is closed before its connection.
    open: Handle,
    _connection: Handle,
}

impl Rest {
    /// Waits for the next bytes, and says how many came. There are none at the end.
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        let mut read = 0;
        unsafe { WinHttpReadData(self.open.0, buffer.as_mut_ptr() as _, buffer.len() as u32, &mut read) }.map_err(failure)?;
        Ok(read as usize)
    }
}

/// How much is handed over at once of what is sent.
const PIECE: usize = 1 << 20;

fn handle(raw: *mut c_void) -> Result<Handle, Error> {
    if raw.is_null() { Err(failure(windows::core::Error::from_thread())) } else { Ok(Handle(raw)) }
}

/// What went wrong, in words for whoever reads the error page.
fn failure(error: windows::core::Error) -> Error {
    Error::Network(match error.code().0 as u32 & 0xffff {
        12002 => "The server took too long to answer.".into(),
        12007 => "The server could not be found. Check the address and the connection.".into(),
        12029 => "The server does not accept connections.".into(),
        12030 | 12152 => "The server ended the connection without a proper answer.".into(),
        12037 | 12038 | 12045 | 12057 | 12157 | 12169 | 12170 | 12175 | 12179 => {
            "The connection is not secure: the certificate of the server could not be verified.".into()
        }
        12156 => "The page redirects too often.".into(),
        _ => format!("The page could not be loaded: {}", error.message().trim()),
    })
}

/// Connections are shared by everything that is loaded.
fn session() -> Result<&'static Handle, Error> {
    static SESSION: OnceLock<Option<Handle>> = OnceLock::new();
    SESSION
        .get_or_init(|| unsafe {
            let agent = w!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) DustView/0.1");
            let session = handle(WinHttpOpen(agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0)).ok()?;
            let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 20_000);
            let set = |option: u32, value: u32| {
                let _ = WinHttpSetOption(Some(session.0), option, Some(&value.to_ne_bytes()));
            };
            set(WINHTTP_OPTION_DECOMPRESSION, WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE);
            set(WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2);
            Some(session)
        })
        .as_ref()
        .ok_or_else(|| Error::Network("Windows has no network functions available.".into()))
}

/// Whether servers can be reached over HTTP/3, for those that said so. Where packets get lost, all
/// that comes over one connection of the older kind has to wait for them.
static NEWER: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());
/// How long to try, in milliseconds. Some networks let nothing of the kind through.
const NEWER_PATIENCE: u32 = 1500;

fn newer() -> MutexGuard<'static, BTreeMap<String, bool>> {
    NEWER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether an `Alt-Svc` offers HTTP/3 at the same place.
fn offers_newer(offer: &str, port: u16) -> bool {
    offer.split(',').filter_map(|o| o.split(';').next()?.trim().split_once('=')).any(|(kind, place)| kind == "h3" && place.trim_matches('"') == format!(":{port}"))
}

const MAX_REDIRECTS: usize = 20;

/// Loads an address, going wherever redirects lead.
pub(crate) fn fetch(request: &Request) -> Result<Response, Error> {
    let mut request = request.clone();
    let origin = request.from.as_ref().map(Url::origin);
    if request.script && !is_simple(&request) && origin.as_ref().is_some_and(|o| *o != request.url.origin()) {
        ask_first(&request)?;
    }
    for _ in 0..=MAX_REDIRECTS {
        let response = crate::cache::through(&request, heading, send)?;
        let place = match response.status {
            301 | 302 | 303 | 307 | 308 => header(&response, "location").and_then(|l| request.url.join(l)),
            _ => None,
        };
        let Some(mut next) = place else {
            let own = origin.as_ref().is_none_or(|o| *o == request.url.origin());
            if request.script && !own && !allows(&response, &request.from.as_ref().map(named).unwrap_or_default()) {
                return Err(Error::Forbidden);
            }
            let disposition = header(&response, "content-disposition").unwrap_or("").to_string();
            if is_file(&request.keep, response.status, &response.content_type, &disposition) {
                // It was still there from before.
                let size = Some(response.body.len() as u64);
                return Err(Error::Download(Download::new(response.url, &request.keep, &response.content_type, &disposition, size, Source::Here(response.body))));
            }
            return Ok(response);
        };
        let safe = next.scheme == "https" || next.scheme == "http" && (request.visit || request.url.scheme == "http");
        if !safe {
            return Err(Error::Network("The server sends on to an address that can't be opened from here.".into()));
        }
        if response.status == 303 && request.method != "HEAD" || matches!(response.status, 301 | 302) && request.method == "POST" {
            request.method = "GET".into();
            request.body = None;
            request.headers.retain(|(n, _)| !n.eq_ignore_ascii_case("content-type"));
        }
        if next.origin() != request.url.origin() {
            // What was meant for one server is no business of another.
            request.headers.retain(|(n, _)| !n.eq_ignore_ascii_case("authorization"));
        }
        next.fragment = next.fragment.or(request.url.fragment.take());
        request.url = next;
    }
    Err(Error::Network("The page redirects too often.".into()))
}

fn header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    response.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

fn allows(response: &Response, origin: &str) -> bool {
    header(response, "access-control-allow-origin").is_some_and(|o| o == "*" || o == origin)
}

/// Whether a page could always send this to other sites, with nothing more than a form.
fn is_simple(request: &Request) -> bool {
    matches!(request.method.as_str(), "GET" | "HEAD" | "POST") && custom(request).next().is_none()
}

/// The headers that servers have to agree to.
fn custom(request: &Request) -> impl Iterator<Item = String> + '_ {
    let usual = |(name, value): &&(String, String)| match name.to_ascii_lowercase().as_str() {
        "accept" | "accept-language" | "content-language" => true,
        "content-type" => matches!(value.split(';').next().unwrap_or("").trim().to_ascii_lowercase().as_str(), "application/x-www-form-urlencoded" | "multipart/form-data" | "text/plain"),
        _ => false,
    };
    request.headers.iter().filter(move |h| !usual(h)).map(|(n, _)| n.to_ascii_lowercase())
}

/// Asks a server whether it wants an unusual request from a page of another site.
fn ask_first(request: &Request) -> Result<(), Error> {
    let names: Vec<String> = custom(request).collect();
    let mut headers = vec![("Access-Control-Request-Method".to_string(), request.method.clone())];
    if !names.is_empty() {
        headers.push(("Access-Control-Request-Headers".into(), names.join(",")));
    }
    let question = Request { method: "OPTIONS".into(), headers, body: None, ..request.clone() };
    let answer = send(&question)?;
    let list = |name: &str| header(&answer, name).unwrap_or("").to_ascii_lowercase();
    let has = |list: &str, one: &str| list.split(',').any(|m| m.trim() == "*" && one != "authorization" || m.trim() == one);
    let (methods, allowed) = (list("access-control-allow-methods"), list("access-control-allow-headers"));
    let origin = request.from.as_ref().map(named).unwrap_or_default();
    let fine = (200..300).contains(&answer.status)
        && allows(&answer, &origin)
        && (matches!(request.method.as_str(), "GET" | "HEAD" | "POST") || has(&methods, &request.method.to_ascii_lowercase()))
        && names.iter().all(|n| has(&allowed, n));
    if fine { Ok(()) } else { Err(Error::Forbidden) }
}

/// All headers of a request, as text.
fn heading(request: &Request) -> String {
    let url = &request.url;
    let mut out = String::new();
    let mut add = |name: &str, value: &str| {
        // A line feed would begin a header of its own.
        let fine = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.!#$%&'*+^`|~".contains(&b)) && !value.chars().any(|c| c.is_control() && c != '\t');
        if fine {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
    };
    let given = |name: &str| request.headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(name));
    if !given("accept") {
        add("Accept", if request.script { "*/*" } else { "text/html,application/xhtml+xml,text/css,image/png,image/jpeg,image/gif,*/*;q=0.5" });
    }
    if !given("accept-language") {
        add("Accept-Language", "en,*;q=0.5");
    }
    let web = |u: &&Url| matches!(u.scheme.as_str(), "http" | "https");
    let from = request.from.as_ref();
    if let Some(page) = from.filter(web) {
        // Other sites learn where someone comes from, but not from which page.
        if page.origin() == url.origin() {
            add("Referer", &Url { fragment: None, ..page.clone() }.to_string());
        } else if page.scheme == "http" || url.scheme == "https" {
            add("Referer", &format!("{}/", page.origin()));
        }
    }
    let foreign = from.is_some_and(|p| p.origin() != url.origin());
    if from.is_some() && (!matches!(request.method.as_str(), "GET" | "HEAD") || request.script && foreign) {
        add("Origin", &from.map(named).unwrap_or_default());
    }
    // Scripts of other sites act on nobody's behalf.
    if !(request.script && foreign) {
        let situation = Situation { same_site: is_home(request), visit: request.visit && request.method == "GET" };
        let cookies = jar().header(url, situation, false);
        if !cookies.is_empty() {
            add("Cookie", &cookies);
        }
    }
    for (name, value) in &request.headers {
        if !matches!(name.to_ascii_lowercase().as_str(), "cookie" | "host" | "content-length" | "origin" | "referer" | "connection" | "transfer-encoding" | "accept-encoding") {
            add(name, value);
        }
    }
    out
}

/// Whether the request stays within one site.
fn is_home(request: &Request) -> bool {
    request.from.iter().chain(&request.within).all(|page| is_same_site(page, &request.url))
}

/// How servers hear of an origin. Only sites have one that means anything.
fn named(page: &Url) -> String {
    if matches!(page.scheme.as_str(), "http" | "https") { page.origin() } else { "null".into() }
}

/// One request and its answer.
fn send(request: &Request) -> Result<Response, Error> {
    if request.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let url = &request.url;
    unsafe {
        let session = session()?;
        let connection = handle(WinHttpConnect(session.0, &HSTRING::from(&url.host), url.port_or_usual(), 0))?;
        let flags = if url.scheme == "https" { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let (method, target) = (HSTRING::from(&request.method), HSTRING::from(url.target()));
        let open = handle(WinHttpOpenRequest(connection.0, &method, &target, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        // Never sign in to a server with the Windows account without being asked.
        let _ = WinHttpSetOption(
            Some(open.0),
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            Some(&WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH.to_ne_bytes()),
        );
        let place = format!("{}:{}", url.host, url.port_or_usual());
        let try_newer = url.scheme == "https" && newer().get(&place) == Some(&true);
        if try_newer {
            let set = |option: u32, value: u32| WinHttpSetOption(Some(open.0), option, Some(&value.to_ne_bytes()));
            let _ = set(WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2 | WINHTTP_PROTOCOL_FLAG_HTTP3);
            let _ = set(WINHTTP_OPTION_HTTP3_HANDSHAKE_TIMEOUT, NEWER_PATIENCE);
        }
        // Both are done here.
        let own = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
        WinHttpSetOption(Some(open.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&own.to_ne_bytes())).map_err(failure)?;
        let headers: Vec<u16> = heading(request).encode_utf16().collect();
        let body = request.body.as_deref().unwrap_or(&[]);
        let whole = u32::try_from(body.len()).map_err(|_| Error::Network("This is too large to be sent.".into()))?;
        let (first, rest) = body.split_at(body.len().min(PIECE));
        let content = (!first.is_empty()).then_some(first.as_ptr() as *const c_void);
        WinHttpSendRequest(open.0, Some(&headers), content, first.len() as u32, whole, 0).map_err(failure)?;
        for mut piece in rest.chunks(PIECE) {
            while !piece.is_empty() {
                if request.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let mut written = 0;
                WinHttpWriteData(open.0, Some(piece.as_ptr() as _), piece.len() as u32, &mut written).map_err(failure)?;
                piece = &piece[written as usize..];
            }
        }
        WinHttpReceiveResponse(open.0, null_mut()).map_err(failure)?;

        let mut status = 0u32;
        let mut size = 4;
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        WinHttpQueryHeaders(open.0, what, PCWSTR::null(), Some(&raw mut status as _), &mut size, null_mut()).map_err(failure)?;
        let raw = text(|buffer, size| WinHttpQueryHeaders(open.0, WINHTTP_QUERY_RAW_HEADERS_CRLF, PCWSTR::null(), buffer, size, null_mut()));
        let headers: Vec<(String, String)> =
            raw.lines().skip(1).filter_map(|l| l.split_once(':')).map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
        if try_newer {
            let (mut used, mut size) = (0u32, 4);
            let known = WinHttpQueryOption(open.0, WINHTTP_OPTION_HTTP_PROTOCOL_USED, Some(&raw mut used as _), &mut size).is_ok();
            if known && used != WINHTTP_PROTOCOL_FLAG_HTTP3 {
                newer().insert(place, false);
            }
        } else if url.scheme == "https" && headers.iter().any(|(n, v)| n == "alt-svc" && offers_newer(v, url.port_or_usual())) {
            newer().entry(place).or_insert(true);
        }
        if !(request.script && request.from.as_ref().is_some_and(|p| p.origin() != url.origin())) {
            let same_site = is_home(request) || request.visit;
            let mut jar = jar();
            headers.iter().filter(|(n, _)| n == "set-cookie").for_each(|(_, v)| jar.set(url, v, false, same_site));
        }

        let one = |name: &str| headers.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v.as_str());
        let content_type = one("content-type").to_string();
        if is_file(&request.keep, status as u16, &content_type, one("content-disposition")) {
            // What is packed is unpacked on the way, and nobody knows how much that will be.
            let packed = !matches!(one("content-encoding"), "" | "identity");
            let size = one("content-length").parse().ok().filter(|_| !packed);
            let source = Source::Network(Rest { open, _connection: connection });
            return Err(Error::Download(Download::new(url.clone(), &request.keep, &content_type, one("content-disposition"), size, source)));
        }
        if matches!(request.keep, Keep::Always(_)) && !(300..400).contains(&status) {
            return Err(Error::Network(format!("The server has no such file (it answered with {status}).")));
        }

        let mut body = Vec::new();
        let mut part = vec![0u8; 64 * 1024];
        loop {
            if request.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let mut read = 0;
            WinHttpReadData(open.0, part.as_mut_ptr() as _, part.len() as u32, &mut read).map_err(failure)?;
            if read == 0 {
                break;
            }
            if body.len() + read as usize > MAX_SIZE {
                return Err(Error::TooLarge);
            }
            body.extend_from_slice(&part[..read as usize]);
        }
        Ok(Response { url: url.clone(), status: status as u16, content_type, headers, body })
    }
}

/// Text from a function that is asked twice: for the size in bytes, and for the text.
fn text(ask: impl Fn(Option<*mut c_void>, *mut u32) -> windows::core::Result<()>) -> String {
    let mut size = 0u32;
    let _ = ask(None, &mut size);
    if size == 0 || size > 1 << 20 {
        return String::new();
    }
    let mut buffer = vec![0u16; size as usize / 2 + 1];
    let mut size = buffer.len() as u32 * 2;
    if ask(Some(buffer.as_mut_ptr() as _), &mut size).is_err() {
        return String::new();
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_connections() {
        assert!(offers_newer(r#"h3=":443"; ma=2592000,h3-29=":443"; ma=2592000"#, 443));
        assert!(!offers_newer(r#"h3=":443"; ma=1"#, 8443));
        assert!(!offers_newer(r#"h3="other.test:443", h2=":443""#, 443));
        assert!(!offers_newer("clear", 443));
    }
}
