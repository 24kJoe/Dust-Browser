//! Loads addresses of all kinds, on threads of its own.

use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use crate::download::{Download, Keep, Source, is_file};
use crate::url::{Url, unescape};

/// More than this is not loaded, whether it is a page or an image.
pub const MAX_SIZE: usize = 64 << 20;

const THREADS: usize = 16;
/// So many of them never load what can wait, such as pictures.
const KEPT_FREE: usize = 6;

#[derive(Clone, Debug)]
pub struct Request {
    pub url: Url,
    /// Set this to end the request early; the answer is then [`Error::Cancelled`].
    pub cancel: Arc<AtomicBool>,
    /// In capitals.
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// The page that asks. Without one, someone typed the address.
    pub from: Option<Url>,
    /// The page in the window, if the one that asks is inside of it.
    pub within: Option<Url>,
    /// Someone goes there, so that a new page takes the place of the old one.
    pub visit: bool,
    /// A script wants to read the answer, which the server has to allow for pages of others.
    pub script: bool,
    /// Whether other things should come first.
    pub can_wait: bool,
    /// The server is to be asked even if an answer from before is still good.
    pub fresh: bool,
    /// What comes may become a file. The answer is then [`Error::Download`].
    pub keep: Keep,
}

impl Request {
    pub fn new(url: Url) -> Self {
        Self { url, cancel: Arc::default(), method: "GET".into(), headers: Vec::new(), body: None, from: None, within: None, visit: false, script: false, can_wait: false, fresh: false, keep: Keep::Never }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug)]
pub struct Response {
    /// Where it came from in the end, after redirects.
    pub url: Url,
    /// 200 for what does not come over HTTP.
    pub status: u16,
    pub content_type: String,
    /// All of them, with their names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A kind of address that is not loaded here, such as `mailto:`.
    Unsupported(String),
    File(String),
    TooLarge,
    Cancelled,
    Network(String),
    /// The server does not let scripts of other sites read this.
    Forbidden,
    /// It is not a page but a file, which can be saved.
    Download(Download),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Unsupported(scheme) => write!(f, "Addresses that begin with \"{scheme}:\" can't be opened here."),
            Error::File(why) => write!(f, "The file could not be opened: {why}"),
            Error::TooLarge => write!(f, "This is too large to be shown."),
            Error::Cancelled => write!(f, "Loading was stopped."),
            Error::Network(why) => write!(f, "{why}"),
            Error::Download(file) => write!(f, "This is a file to be saved: {}", file.name()),
            Error::Forbidden => write!(f, "The server does not allow this page to read the answer."),
        }
    }
}

impl std::error::Error for Error {}

/// Whether a page at `from` may use or link to `to`. Pages from the web can't reach files.
pub fn may_load(from: &Url, to: &Url) -> bool {
    match to.scheme.as_str() {
        "http" | "https" | "data" => true,
        "about" => to.path == "blank",
        "file" => from.scheme == "file",
        _ => false,
    }
}

/// Loads an address and waits for it.
pub fn fetch(request: &Request) -> Result<Response, Error> {
    if request.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let url = &request.url;
    let done = |content_type: &str, body: Vec<u8>| {
        if is_file(&request.keep, 200, content_type, "") && url.scheme == "data" {
            let size = Some(body.len() as u64);
            return Err(Error::Download(Download::new(url.clone(), &request.keep, content_type, "", size, Source::Here(body))));
        }
        Ok(Response { url: url.clone(), status: 200, content_type: content_type.into(), headers: Vec::new(), body })
    };
    match url.scheme.as_str() {
        "http" | "https" => crate::http::fetch(request),
        "about" => done("text/html", Vec::new()),
        "data" => {
            let (kind, body) = data(&url.path).ok_or_else(|| Error::File("the data in the address is damaged".into()))?;
            done(&kind, body)
        }
        "file" => {
            let path = url.to_path().ok_or_else(|| Error::File("only files on this computer can be opened".into()))?;
            let size = std::fs::metadata(&path).map_err(|e| Error::File(e.to_string()))?.len();
            if size > MAX_SIZE as u64 {
                return Err(Error::TooLarge);
            }
            let body = std::fs::read(&path).map_err(|e| Error::File(e.to_string()))?;
            let kind = match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                "html" | "htm" | "xhtml" => "text/html",
                "css" => "text/css",
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "webp" => "image/webp",
                "bmp" => "image/bmp",
                "ico" => "image/x-icon",
                "svg" => "image/svg+xml",
                _ => "text/plain",
            };
            done(kind, body)
        }
        other => Err(Error::Unsupported(other.into())),
    }
}

/// Reads what follows `data:`, such as `image/png;base64,iVBO…`.
fn data(text: &str) -> Option<(String, Vec<u8>)> {
    let (kind, body) = text.split_once(',')?;
    let body = unescape(body);
    let (kind, body) = match kind.strip_suffix(";base64") {
        Some(kind) => (kind, base64(&body)?),
        None => (kind, body),
    };
    Some((if kind.is_empty() { "text/plain" } else { kind }.to_string(), body))
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0);
    for &b in text {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        bits = bits << 6 | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

type Done = Box<dyn FnOnce(Result<Response, Error>) + Send>;

struct Job {
    request: Request,
    done: Done,
}

#[derive(Default)]
struct Queue {
    soon: VecDeque<Job>,
    later: VecDeque<Job>,
    /// How many of the threads load what could have waited.
    busy_later: usize,
    closed: bool,
}

/// Loads several things at once. The threads end when the loader is dropped and their work done.
pub struct Loader {
    queue: Arc<(Mutex<Queue>, Condvar)>,
}

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}

impl Loader {
    pub fn new() -> Self {
        let queue: Arc<(Mutex<Queue>, Condvar)> = Arc::default();
        for _ in 0..THREADS {
            let queue = queue.clone();
            std::thread::spawn(move || {
                while let Some((job, later)) = next(&queue) {
                    let _busy = Busy(&queue, later);
                    (job.done)(fetch(&job.request));
                }
            });
        }
        Self { queue }
    }

    /// Loads in the background. `done` is called on another thread.
    pub fn load(&self, request: Request, done: impl FnOnce(Result<Response, Error>) + Send + 'static) {
        let mut queue = lock(&self.queue.0);
        let list = if request.can_wait { &mut queue.later } else { &mut queue.soon };
        list.push_back(Job { request, done: Box::new(done) });
        self.queue.1.notify_one();
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        lock(&self.queue.0).closed = true;
        self.queue.1.notify_all();
    }
}

/// Nothing panics while it holds the lock, so what is behind it is always in order.
fn lock(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits for something to do, and says whether it is of the kind that can wait. None when there
/// will be no more.
fn next((queue, change): &(Mutex<Queue>, Condvar)) -> Option<(Job, bool)> {
    let mut queue = lock(queue);
    loop {
        if let Some(job) = queue.soon.pop_front() {
            return Some((job, false));
        }
        if queue.busy_later < THREADS - KEPT_FREE
            && let Some(job) = queue.later.pop_front()
        {
            queue.busy_later += 1;
            return Some((job, true));
        }
        if queue.closed && queue.later.is_empty() {
            return None;
        }
        queue = change.wait(queue).unwrap_or_else(PoisonError::into_inner);
    }
}

/// While this lives, a thread is busy, also when what it does panics.
struct Busy<'a>(&'a (Mutex<Queue>, Condvar), bool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        if self.1 {
            lock(&self.0.0).busy_later -= 1;
            // One that found all places taken may go on now, or may end.
            self.0.1.notify_all();
        }
    }
}
