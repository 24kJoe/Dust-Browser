//! Answers that servers allow to be used again, so that pages come back quickly.
//!
//! They are in memory, and with a profile also in its folder, encrypted like all else there. Each
//! site has its own: otherwise one could find out from how long something takes to load where
//! someone has been before.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::cookies::{date, home};
use crate::loader::{Error, Request, Response};
use crate::profile::{join, protect, split};
use crate::url::Url;

/// All in memory, all in the folder, and a single one of them.
const MOST_MEMORY: usize = 64 << 20;
const MOST_FOLDER: u64 = 256 << 20;
const MOST_EACH: usize = 8 << 20;
/// How long something is used for if the server only says when it was last changed.
const MOST_GUESSED: u64 = 86_400;

struct Entry {
    /// The site, the address and what of the request the answer depends on.
    key: String,
    varies: Vec<(String, String)>,
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    /// In seconds since 1970.
    until: u64,
}

#[derive(Default)]
struct Cache {
    /// With when it was last used, as a number that goes up.
    entries: HashMap<String, (Arc<Entry>, u64)>,
    size: usize,
    clock: u64,
    /// Goes up when everything is forgotten.
    round: u64,
}

fn cache() -> MutexGuard<'static, Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner())
}

impl Cache {
    fn remove(&mut self, key: &str) {
        if let Some((entry, _)) = self.entries.remove(key) {
            self.size -= entry.body.len();
        }
    }

    fn put(&mut self, entry: Arc<Entry>) {
        self.remove(&entry.key);
        self.size += entry.body.len();
        self.clock += 1;
        self.entries.insert(entry.key.clone(), (entry, self.clock));
        while self.size > MOST_MEMORY {
            let oldest = self.entries.iter().min_by_key(|(_, (_, used))| *used).map(|(k, _)| k.clone());
            self.remove(&oldest.expect("something takes the room"));
        }
    }

    fn get(&mut self, key: &str) -> Option<Arc<Entry>> {
        self.clock += 1;
        let (entry, used) = self.entries.get_mut(key)?;
        *used = self.clock;
        Some(entry.clone())
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// What a `Cache-Control` says, in small letters: `Some("")` for a word without a value.
fn rule<'a>(control: &'a str, name: &str) -> Option<&'a str> {
    control.split(',').map(|p| p.split_once('=').unwrap_or((p, ""))).find(|(n, _)| n.trim() == name).map(|(_, v)| v.trim().trim_matches('"'))
}

/// Until when an answer may be used without asking again. None if it may not be kept at all.
fn until(headers: &[(String, String)], now: u64) -> Option<u64> {
    let all: Vec<&str> = headers.iter().filter(|(n, _)| n == "cache-control").map(|(_, v)| v.as_str()).collect();
    let control = all.join(",").to_ascii_lowercase();
    if rule(&control, "no-store").is_some() {
        return None;
    }
    let seconds = |name: &str| Some(date(header(headers, name)?)?.duration_since(UNIX_EPOCH).ok()?.as_secs());
    let sent = seconds("date").unwrap_or(now);
    let lasts = if rule(&control, "no-cache").is_some() || header(headers, "pragma").is_some_and(|p| control.is_empty() && p.eq_ignore_ascii_case("no-cache")) {
        0
    } else if let Some(age) = rule(&control, "max-age") {
        age.parse().unwrap_or(0)
    } else if header(headers, "expires").is_some() {
        seconds("expires").map_or(0, |e| e.saturating_sub(sent))
    } else {
        seconds("last-modified").map_or(0, |m| (sent.saturating_sub(m) / 10).min(MOST_GUESSED))
    };
    let age = header(headers, "age").and_then(|a| a.parse().ok()).unwrap_or(0);
    Some(now.saturating_add(lasts.saturating_sub(age)))
}

fn key(request: &Request) -> String {
    let url = Url { fragment: None, ..request.url.clone() };
    let site = request.within.as_ref().or(request.from.as_ref()).filter(|_| !request.visit).map_or_else(|| home(&url), home);
    // What came with someone's cookies must not get into the hands of scripts of others.
    let foreign = request.script && request.from.as_ref().is_some_and(|f| f.origin() != url.origin());
    format!("{site}{} {url}", if foreign { " foreign" } else { "" })
}

/// Whether the cache has anything to do with a request. Whoever asks for a part of something, or
/// has conditions of their own, talks to the server.
fn concerns(request: &Request) -> bool {
    let own = ["range", "authorization", "cache-control", "pragma", "if-none-match", "if-modified-since", "if-match", "if-range", "if-unmodified-since"];
    request.method == "GET" && request.body.is_none() && !request.headers.iter().any(|(n, _)| own.iter().any(|o| n.eq_ignore_ascii_case(o)))
}

/// What a request says about the things that the answer depends on.
fn varies(names: &str, heading: &str) -> Vec<(String, String)> {
    let said = |name: &str| heading.lines().filter_map(|l| l.split_once(": ")).find(|(n, _)| n.eq_ignore_ascii_case(name)).map_or(String::new(), |(_, v)| v.into());
    let names = names.split(',').map(|n| n.trim().to_ascii_lowercase()).filter(|n| !n.is_empty() && n != "accept-encoding");
    names.map(|n| { let v = said(&n); (n, v) }).collect()
}

fn answer(entry: &Entry, request: &Request) -> Response {
    let content_type = header(&entry.headers, "content-type").unwrap_or("").into();
    Response { url: request.url.clone(), status: entry.status, content_type, headers: entry.headers.clone(), body: entry.body.clone() }
}

/// Answers a request from what is here, or has `send` ask the server. `heading` is what the
/// request says about itself.
pub(crate) fn through(request: &Request, heading: impl Fn(&Request) -> String, send: impl Fn(&Request) -> Result<Response, Error>) -> Result<Response, Error> {
    if !matches!(request.method.as_str(), "GET" | "HEAD" | "OPTIONS") {
        // It has probably changed something there.
        forget_one(&key(request));
    }
    if !concerns(request) {
        return send(request);
    }
    let (key, says) = (key(request), heading(request));
    let known = if request.fresh { None } else { find(&key) };
    let known = known.filter(|e| e.varies.iter().all(|(n, v)| varies(n, &says)[0].1 == *v));
    if let Some(entry) = known.as_ref().filter(|e| e.until > now()) {
        return Ok(answer(entry, request));
    }
    let round = cache().round;
    let mut asked = request.clone();
    if let Some(entry) = &known {
        let mut ask = |name: &str, from: &str| asked.headers.extend(header(&entry.headers, from).map(|v| (name.to_string(), v.to_string())));
        ask("If-None-Match", "etag");
        ask("If-Modified-Since", "last-modified");
    }
    let mut response = send(&asked)?;
    if let Some(entry) = known.filter(|_| response.status == 304) {
        // The same as before; only what is said about it may be new.
        let mut headers = entry.headers.clone();
        headers.retain(|(n, _)| !response.headers.iter().any(|(m, _)| m == n) || matches!(n.as_str(), "content-type" | "content-length" | "content-encoding"));
        headers.extend(response.headers.into_iter().filter(|(n, _)| !matches!(n.as_str(), "content-type" | "content-length" | "content-encoding")));
        response = Response { headers, status: entry.status, ..answer(&entry, request) };
    }
    let vary: Vec<&str> = response.headers.iter().filter(|(n, _)| n == "vary").map(|(_, v)| v.as_str()).collect();
    let vary = vary.join(",");
    let keeps = matches!(response.status, 200 | 301 | 308) && response.body.len() <= MOST_EACH && !vary.contains('*');
    match until(&response.headers, now()).filter(|_| keeps) {
        // Without either of these it could never be used.
        Some(until) if until > now() || ["etag", "last-modified"].iter().any(|n| header(&response.headers, n).is_some()) => {
            let headers = response.headers.iter().filter(|(n, _)| n != "set-cookie").cloned().collect();
            let entry = Arc::new(Entry { key, varies: varies(&vary, &says), status: response.status, headers, body: response.body.clone(), until });
            let mut cache = cache();
            // Not if someone has cleared everything in the meantime.
            if cache.round == round {
                cache.put(entry.clone());
                drop(cache);
                if folder().is_some() {
                    write(Task::Keep(entry, round));
                }
            }
        }
        _ if response.status < 500 => forget_one(&key),
        _ => {}
    }
    Ok(response)
}

fn find(key: &str) -> Option<Arc<Entry>> {
    if let Some(entry) = cache().get(key) {
        return Some(entry);
    }
    let round = cache().round;
    let path = folder()?.join(file(key));
    let entry = Arc::new(unpack(&protect(&fs::read(&path).ok()?, true)?).filter(|e| e.key == key)?);
    let mut cache = cache();
    if cache.round != round {
        return None;
    }
    cache.put(entry.clone());
    Some(entry)
}

fn forget_one(key: &str) {
    cache().remove(key);
    if folder().is_some() {
        write(Task::Forget(key.into()));
    }
}

/// Forgets everything, also in the folder.
pub fn clear_cache() {
    {
        let mut cache = cache();
        *cache = Cache { round: cache.round + 1, ..Cache::default() };
    }
    if folder().is_some() {
        let (done, wait) = channel();
        write(Task::Clear(done));
        let _ = wait.recv_timeout(Duration::from_secs(10));
    }
}

// In the folder

fn folder() -> Option<PathBuf> {
    crate::profile::folder().map(|f| f.join("cache"))
}

fn file(key: &str) -> String {
    let hash = |start: u64| key.bytes().fold(start, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{:016x}{:016x}", hash(0xcbf2_9ce4_8422_2325), hash(0x6c62_272e_07bb_0142))
}

fn pack(entry: &Entry) -> Vec<u8> {
    let (status, until, count) = (entry.status.to_string(), entry.until.to_string(), entry.varies.len().to_string());
    let pairs = entry.varies.iter().chain(&entry.headers).flat_map(|(n, v)| [n.as_str(), v.as_str()]);
    let head = join([entry.key.as_str(), &status, &until, &count].into_iter().chain(pairs));
    let mut out = (head.len() as u32).to_le_bytes().to_vec();
    out.extend(head);
    out.extend(&entry.body);
    out
}

fn unpack(data: &[u8]) -> Option<Entry> {
    let (length, rest) = data.split_first_chunk::<4>()?;
    let (head, body) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    let texts = split(head)?;
    let [key, status, until, count, pairs @ ..] = texts.as_slice() else { return None };
    let mut varies: Vec<(String, String)> = pairs.as_chunks::<2>().0.iter().map(|[n, v]| (n.clone(), v.clone())).collect();
    let headers = varies.split_off(count.parse::<usize>().ok().filter(|&c| c <= varies.len())?);
    Some(Entry { key: key.clone(), varies, status: status.parse().ok()?, headers, body: body.to_vec(), until: until.parse().ok()? })
}

enum Task {
    Keep(Arc<Entry>, u64),
    Forget(String),
    Clear(Sender<()>),
}

/// Has it done on a thread of its own, since nobody needs to wait for it.
fn write(task: Task) {
    static WRITER: OnceLock<Mutex<Sender<Task>>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let (sender, tasks) = channel();
        std::thread::spawn(move || {
            let mut size = None;
            for task in tasks {
                if let Some(folder) = folder() {
                    work(&folder, task, &mut size);
                }
            }
        });
        Mutex::new(sender)
    });
    let _ = writer.lock().unwrap_or_else(|e| e.into_inner()).send(task);
}

fn work(folder: &PathBuf, task: Task, size: &mut Option<u64>) {
    match task {
        Task::Keep(entry, round) => {
            if cache().round != round || fs::create_dir_all(folder).is_err() {
                return;
            }
            let Some(data) = protect(&pack(&entry), false) else { return };
            let (new, path) = (folder.join("new"), folder.join(file(&entry.key)));
            if fs::write(&new, &data).is_err() || fs::rename(&new, path).is_err() {
                let _ = fs::remove_file(new);
                return;
            }
            let total = size.map_or(u64::MAX, |s| s + data.len() as u64);
            *size = Some(if total > MOST_FOLDER { shrink(folder) } else { total });
        }
        Task::Forget(key) => _ = fs::remove_file(folder.join(file(&key))),
        Task::Clear(done) => {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let _ = fs::remove_file(entry.path());
            }
            *size = Some(0);
            let _ = done.send(());
        }
    }
}

/// Removes what was written first until there is some room, and says how much is left.
fn shrink(folder: &PathBuf) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files: Vec<_> = entries.filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total > MOST_FOLDER {
        files.sort();
        for (_, size, path) in files {
            if total <= MOST_FOLDER / 4 * 3 {
                break;
            }
            if fs::remove_file(path).is_ok() {
                total -= size;
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lasts(headers: &[(&str, &str)]) -> Option<u64> {
        let headers: Vec<_> = headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        until(&headers, 1_000_000_000).map(|u| u - 1_000_000_000)
    }

    #[test]
    fn how_long_things_last() {
        assert_eq!(lasts(&[("cache-control", "public, Max-Age=60")]), Some(60));
        assert_eq!(lasts(&[("cache-control", "max-age=60"), ("age", "50")]), Some(10));
        assert_eq!(lasts(&[("cache-control", "max-age=60"), ("cache-control", "no-store")]), None);
        assert_eq!(lasts(&[("cache-control", "max-age=60, no-cache")]), Some(0));
        let day = [("date", "Tue, 15 Nov 1994 08:12:31 GMT"), ("expires", "Tue, 15 Nov 1994 08:13:31 GMT")];
        assert_eq!(lasts(&day), Some(60));
        assert_eq!(lasts(&[("expires", "0")]), Some(0));
        assert_eq!(lasts(&[("date", "Tue, 15 Nov 1994 08:12:31 GMT"), ("last-modified", "Tue, 15 Nov 1994 08:02:31 GMT")]), Some(60));
        assert_eq!(lasts(&[]), Some(0));
    }

    #[test]
    fn packing() {
        let pair = |n: &str, v: &str| (n.to_string(), v.to_string());
        let entry = Entry { key: "a b".into(), varies: vec![pair("cookie", "x")], status: 301, headers: vec![pair("etag", "1"), pair("b", "")], body: vec![0, 255, 3], until: 5 };
        let data = pack(&entry);
        let back = unpack(&data).unwrap();
        assert_eq!((back.key, back.varies, back.status, back.headers, back.body, back.until), (entry.key, entry.varies, 301, entry.headers, entry.body, 5));
        (0..20).for_each(|n| assert!(unpack(&data[..n]).is_none()));
    }

    #[test]
    fn room_is_limited() {
        let mut cache = Cache::default();
        for i in 0..12 {
            cache.put(Arc::new(Entry { key: i.to_string(), varies: vec![], status: 200, headers: vec![], body: vec![0; MOST_EACH], until: 0 }));
            cache.get("0");
        }
        assert!(cache.size <= MOST_MEMORY && cache.entries.len() == 8);
        assert!(cache.get("0").is_some() && cache.get("1").is_none(), "what is used stays");
    }
}
