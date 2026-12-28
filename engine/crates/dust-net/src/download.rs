//! Files that are kept instead of shown.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::http::Rest;
use crate::url::{Url, unescape};

/// Whether an answer may become a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Keep {
    #[default]
    Never,
    /// If the server says so, or it is nothing that could be shown.
    Files,
    /// Always. With a name for it, unless the server has one.
    Always(String),
}

/// How far a download is.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    /// So many bytes are there.
    Running(u64),
    Done(u64),
    Failed(String),
    Cancelled,
}

/// How often to tell about it.
const PACE: Duration = Duration::from_millis(200);
const LONGEST_NAME: usize = 150;

/// What is still to be read.
pub(crate) enum Source {
    Network(Rest),
    Here(Vec<u8>),
}

struct Inner {
    id: u64,
    url: Url,
    name: String,
    content_type: String,
    size: Option<u64>,
    cancel: AtomicBool,
    source: Mutex<Option<Source>>,
}

/// A file that a server has begun to send. Nothing more is read, and nothing written, until
/// [`Download::save`]; the connection is closed when all copies are gone.
#[derive(Clone)]
pub struct Download(Arc<Inner>);

impl PartialEq for Download {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl std::fmt::Debug for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Download").field("id", &self.0.id).field("name", &self.0.name).field("size", &self.0.size).finish()
    }
}

impl Download {
    pub(crate) fn new(url: Url, keep: &Keep, content_type: &str, disposition: &str, size: Option<u64>, source: Source) -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let wish = if let Keep::Always(name) = keep { name.as_str() } else { "" };
        let last = url.path.rsplit('/').next().unwrap_or("").to_string();
        let last = if url.scheme == "data" { String::new() } else { String::from_utf8_lossy(&unescape(&last)).into_owned() };
        let kind = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        let name = [file_name(disposition).unwrap_or_default(), wish.to_string(), last].iter().map(|n| clean(n)).find(|n| !n.is_empty()).unwrap_or("download".into());
        let name = match ending(&kind) {
            Some(ending) if !name.contains('.') => format!("{name}.{ending}"),
            _ => name,
        };
        let id = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        Self(Arc::new(Inner { id, url, name, content_type: kind, size, cancel: AtomicBool::new(false), source: Mutex::new(Some(source)) }))
    }

    /// A number that no other download of this program has.
    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub fn url(&self) -> &Url {
        &self.0.url
    }

    /// A name for the file that is fine for Windows and has no folders in it.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Such as `application/zip`; empty if the server did not say.
    pub fn content_type(&self) -> &str {
        &self.0.content_type
    }

    /// In bytes, if the server said so.
    pub fn size(&self) -> Option<u64> {
        self.0.size
    }

    /// A path in `folder` where nothing is yet: `name (1).zip` if there is a `name.zip`.
    pub fn free_path(&self, folder: &Path) -> PathBuf {
        let name = Path::new(&self.0.name);
        let (stem, ending) = (name.file_stem().unwrap_or_default().to_string_lossy(), name.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())));
        let mut path = folder.join(name);
        for i in 1.. {
            if !path.exists() && !part_path(&path).exists() {
                break;
            }
            path = folder.join(format!("{stem} ({i}){ending}"));
        }
        path
    }

    /// Ends it, whether it was begun or not. What was written so far is deleted.
    pub fn cancel(&self) {
        self.0.cancel.store(true, Ordering::Relaxed);
        self.0.source.lock().unwrap_or_else(PoisonError::into_inner).take();
    }

    /// Writes the file on a thread of its own. Another file at `path` is replaced, but only once
    /// everything is there; until then, the name ends in `.part`. `tell` is called on that
    /// thread now and then, and at last with something else than [`Progress::Running`].
    pub fn save(&self, path: &Path, mut tell: impl FnMut(Progress) + Send + 'static) {
        let source = self.0.source.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some(source) = source else {
            let gone = self.0.cancel.load(Ordering::Relaxed);
            return tell(if gone { Progress::Cancelled } else { Progress::Failed("This was saved already.".into()) });
        };
        let part = part_path(path);
        // Made at once, so that nobody else takes the name.
        let file = match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(file) => file,
            Err(e) => return tell(Progress::Failed(format!("The file could not be written: {e}"))),
        };
        let (this, path) = (self.clone(), path.to_path_buf());
        std::thread::spawn(move || {
            let result = this.write(source, file, &mut tell).and_then(|size| {
                if matches!(this.0.url.scheme.as_str(), "http" | "https" | "data") {
                    // Windows warns of programs that come from elsewhere. Not every disk can note that.
                    let mut note = part.clone().into_os_string();
                    note.push(":Zone.Identifier");
                    let _ = std::fs::write(note, "[ZoneTransfer]\r\nZoneId=3\r\n");
                }
                std::fs::rename(&part, &path).map_err(|e| Progress::Failed(format!("The file could not be written: {e}")))?;
                Ok(size)
            });
            tell(match result {
                Ok(size) => Progress::Done(size),
                Err(why) => {
                    let _ = std::fs::remove_file(&part);
                    why
                }
            });
        });
    }

    fn write(&self, mut source: Source, mut file: File, tell: &mut impl FnMut(Progress)) -> Result<u64, Progress> {
        let unwritten = |e: io::Error| Progress::Failed(format!("The file could not be written: {e}"));
        let (mut size, mut told) = (0u64, Instant::now());
        let mut buffer = vec![0u8; 256 << 10];
        loop {
            if self.0.cancel.load(Ordering::Relaxed) {
                return Err(Progress::Cancelled);
            }
            let read = match &mut source {
                Source::Here(all) => {
                    file.write_all(all).map_err(unwritten)?;
                    size = all.len() as u64;
                    0
                }
                Source::Network(rest) => rest.read(&mut buffer).map_err(|e| Progress::Failed(e.to_string()))?,
            };
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read]).map_err(unwritten)?;
            size += read as u64;
            if told.elapsed() >= PACE {
                told = Instant::now();
                tell(Progress::Running(size));
            }
        }
        if self.0.size.is_some_and(|s| s > size) {
            return Err(Progress::Failed("The connection ended before everything was there.".into()));
        }
        file.flush().map_err(unwritten)?;
        Ok(size)
    }
}

fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

/// Whether pages of this kind can be shown.
fn is_shown(kind: &str) -> bool {
    let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    // Nothing is known about it, and it may be a page after all.
    let page = kind.is_empty() || kind == "application/xhtml+xml";
    page || ["text/", "image/", "video/", "audio/"].iter().any(|k| kind.starts_with(k)) || ["json", "xml", "javascript"].iter().any(|k| kind.ends_with(k))
}

/// Whether an answer becomes a file.
pub(crate) fn is_file(keep: &Keep, status: u16, content_type: &str, disposition: &str) -> bool {
    match keep {
        _ if !(200..300).contains(&status) || matches!(status, 204 | 205) => false,
        Keep::Never => false,
        Keep::Files => is_attachment(disposition) || !is_shown(content_type),
        Keep::Always(_) => true,
    }
}

/// Whether a `Content-Disposition` says that something is not to be shown.
pub fn is_attachment(disposition: &str) -> bool {
    let kind = disposition.split(';').next().unwrap_or("").trim();
    !kind.is_empty() && !kind.eq_ignore_ascii_case("inline") && !kind.contains('=')
}

/// The name in a `Content-Disposition`.
fn file_name(disposition: &str) -> Option<String> {
    let mut plain = None;
    let mut rest = disposition;
    while !rest.is_empty() {
        // Up to the next semicolon that is not in quotes.
        let (mut quoted, mut escaped, mut end) = (false, false, rest.len());
        for (i, c) in rest.char_indices() {
            match c {
                _ if escaped => escaped = false,
                '\\' if quoted => escaped = true,
                '"' => quoted = !quoted,
                ';' if !quoted => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        let part = &rest[..end];
        rest = rest.get(end + 1..).unwrap_or("");
        let Some((name, value)) = part.split_once('=') else { continue };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            // `UTF-8''%e2%82%ac.txt`; this one counts for more.
            "filename*" => {
                let mut parts = value.trim_matches('"').splitn(3, '\'');
                if let (Some(set), Some(_), Some(text)) = (parts.next(), parts.next(), parts.next()) {
                    let bytes = unescape(text);
                    let wide = set.eq_ignore_ascii_case("utf-8");
                    return Some(if wide { String::from_utf8_lossy(&bytes).into_owned() } else { bytes.iter().map(|&b| b as char).collect() });
                }
            }
            "filename" => {
                let text = value.strip_prefix('"').map_or(value.to_string(), |v| {
                    let mut out = String::new();
                    let mut chars = v.chars();
                    while let Some(c) = chars.next().filter(|&c| c != '"') {
                        out.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
                    }
                    out
                });
                // Many servers write it like an address.
                let decoded = String::from_utf8(unescape(&text)).ok().filter(|_| text.contains('%'));
                plain = Some(decoded.unwrap_or(text));
            }
            _ => {}
        }
    }
    plain
}

/// Makes a name out of what others say, which can't lead anywhere else.
fn clean(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("");
    // Some characters turn the ones after them around, so that "exe.txt" may be a program.
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}');
    let name: String = name.chars().filter(|&c| !hidden(c)).map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c }).collect();
    let mut name = name.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    let count = name.chars().count();
    if count > LONGEST_NAME {
        let ending: String = name.rfind('.').map(|i| name[i..].to_string()).filter(|e| e.chars().count() <= 20).unwrap_or_default();
        name = name.chars().take(LONGEST_NAME - ending.chars().count()).collect::<String>().trim_end().to_string() + &ending;
    }
    // Windows has devices with such names, whatever comes after the dot.
    let stem = name.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let numbered = |s: &str| stem.strip_prefix(s).is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT") {
        name.insert(0, '_');
    }
    name
}

/// What names of files of a kind end in.
fn ending(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "application/pdf" => "pdf",
        "application/zip" | "application/x-zip-compressed" => "zip",
        "application/json" => "json",
        "application/gzip" | "application/x-gzip" => "gz",
        "text/html" => "html",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "text/css" => "css",
        "text/javascript" | "application/javascript" => "js",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        "audio/mpeg" => "mp3",
        "audio/wav" | "audio/x-wav" => "wav",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let read = |d: &str| file_name(d);
        assert_eq!(read("attachment; filename=a.zip").as_deref(), Some("a.zip"));
        assert_eq!(read(r#"attachment; filename="a; \"b\".zip"; size=1"#).as_deref(), Some(r#"a; "b".zip"#));
        assert_eq!(read("attachment; filename=\"x.txt\"; filename*=UTF-8''%e2%82%ac%20rates.txt").as_deref(), Some("€ rates.txt"));
        assert_eq!(read("attachment; FileName*=iso-8859-1'en'%A3.txt").as_deref(), Some("£.txt"));
        assert_eq!(read("attachment; filename=a%20b.txt").as_deref(), Some("a b.txt"));
        assert_eq!(read("attachment"), None);
        for (bad, good) in [
            (r"..\..\Windows\x.dll", "x.dll"), ("/etc/passwd", "passwd"), ("..", ""), (" .hidden. ", "hidden"), ("a:b.txt", "a_b.txt"), ("con.txt", "_con.txt"),
            ("LPT1", "_LPT1"), ("computer.txt", "computer.txt"), ("com10", "com10"), ("evil\u{202E}txt.exe", "eviltxt.exe"), ("a\0b\n.txt", "ab.txt"), ("x.txt:stream", "x.txt_stream"),
        ] {
            assert_eq!(clean(bad), good, "{bad:?}");
        }
        let long = clean(&format!("{}.tar", "ä".repeat(400)));
        assert!(long.chars().count() == LONGEST_NAME && long.ends_with("ä.tar"));
    }

    #[test]
    fn which_are_files() {
        let file = |kind: &str, disposition: &str| is_file(&Keep::Files, 200, kind, disposition);
        assert!(file("application/zip", "") && file("application/octet-stream", "inline") && file("text/html", "attachment") && file("image/png", "Attachment; filename=x"));
        assert!(!file("text/html; charset=utf-8", "") && !file("", "") && !file("application/ld+json", "inline") && !file("text/html", "filename=x"));
        assert!(!is_file(&Keep::Files, 404, "application/zip", "attachment") && !is_file(&Keep::Never, 200, "application/zip", "attachment"));
        assert!(is_file(&Keep::Always(String::new()), 200, "text/html", ""));
    }
}
