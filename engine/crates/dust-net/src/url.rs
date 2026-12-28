//! Addresses, after the URL standard as far as pages need it.

use std::fmt;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Url {
    /// In lower case, without the colon.
    pub scheme: String,
    /// In lower case, and in ASCII ("xn--…") for other scripts. Empty for `file:` and the like.
    pub host: String,
    /// Only when it is not the usual one of the scheme.
    pub port: Option<u16>,
    /// With its slash. For `data:` and `about:`, everything after the colon.
    pub path: String,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

fn usual_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    }
}

/// Escapes what may not stand in an address as it is; what is escaped already stays so.
fn escape(text: &str, also: &[u8]) -> String {
    let mut out = String::with_capacity(text.len());
    for &b in text.as_bytes() {
        if b <= b' ' || b >= 0x7f || matches!(b, b'"' | b'<' | b'>') || also.contains(&b) {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(b as char);
        }
    }
    out
}

pub(crate) fn unescape(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |i: usize| bytes.get(i).and_then(|b| (*b as char).to_digit(16));
        if bytes[at] == b'%'
            && let (Some(a), Some(b)) = (hex(at + 1), hex(at + 2))
        {
            out.push((a * 16 + b) as u8);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    out
}

/// Works out "." and "..", and escapes the rest.
fn clean_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let pieces: Vec<&str> = path.strip_prefix('/').unwrap_or(path).split('/').collect();
    for (i, piece) in pieces.iter().enumerate() {
        let last = i + 1 == pieces.len();
        match piece.to_ascii_lowercase().as_str() {
            "." | "%2e" => {
                if last {
                    parts.push("");
                }
            }
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                parts.pop();
                if last {
                    parts.push("");
                }
            }
            _ => parts.push(piece),
        }
    }
    format!("/{}", escape(&parts.join("/"), b"`{}^"))
}

fn clean_host(host: &str) -> Option<String> {
    let host = String::from_utf8(unescape(host)).ok()?;
    let host = if host.is_ascii() { host.to_ascii_lowercase() } else { to_ascii(&host)? };
    let ipv6 = host.starts_with('[') && host.ends_with(']') && host[1..host.len() - 1].parse::<std::net::Ipv6Addr>().is_ok();
    let plain = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    (ipv6 || plain).then_some(host)
}

/// "münchen.de" as "xn--mnchen-3ya.de".
fn to_ascii(host: &str) -> Option<String> {
    use windows::Win32::Globalization::IdnToAscii;
    let wide: Vec<u16> = host.to_lowercase().encode_utf16().collect();
    let mut out = [0u16; 256];
    let count = unsafe { IdnToAscii(0, &wide, Some(&mut out)) };
    (count > 0).then(|| String::from_utf16_lossy(&out[..count as usize]).to_ascii_lowercase())
}

/// The scheme at the start of an address, if there is one.
fn split_scheme(text: &str) -> Option<(String, &str)> {
    let (scheme, rest) = text.split_once(':')?;
    let ok = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
    ok.then(|| (scheme.to_ascii_lowercase(), rest))
}

impl Url {
    /// Reads a whole address. Relative ones are for [`Url::join`].
    pub fn parse(text: &str) -> Option<Self> {
        // Line breaks inside of an address are allowed in HTML, and mean nothing.
        let text: String = text.trim_matches(|c: char| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
        let (scheme, rest) = split_scheme(&text)?;
        let (rest, fragment) = match rest.split_once('#') {
            Some((rest, fragment)) => (rest, Some(escape(fragment, b"`"))),
            None => (rest, None),
        };
        let mut url = Url { scheme, host: String::new(), port: None, path: String::new(), query: None, fragment };
        match url.scheme.as_str() {
            "http" | "https" | "file" => {}
            _ => {
                url.path = rest.to_string();
                return Some(url);
            }
        }
        let (rest, query) = match rest.split_once('?') {
            Some((rest, query)) => (rest, Some(escape(query, b"'"))),
            None => (rest, None),
        };
        url.query = query;
        let rest = rest.replace('\\', "/");
        if url.scheme == "file" {
            let path = rest.strip_prefix("//").unwrap_or(&rest);
            let (host, path) = match path.find('/') {
                // "file://C:/x" is not right, but it is clear what it means.
                Some(at) if !path[..at].contains(':') => path.split_at(at),
                _ => ("", path),
            };
            url.host = if host.eq_ignore_ascii_case("localhost") { String::new() } else { host.to_ascii_lowercase() };
            url.path = clean_path(path);
            return Some(url);
        }
        let rest = rest.trim_start_matches('/');
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        // A name and password in front of the host are dropped: they are only used to deceive.
        let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !port.contains(']') => (host, port),
            _ => (authority, ""),
        };
        url.host = clean_host(host)?;
        if !port.is_empty() {
            let port = port.parse().ok()?;
            url.port = Some(port).filter(|p| Some(*p) != usual_port(&url.scheme));
        }
        url.path = clean_path(path);
        Some(url)
    }

    /// The address that `text` means on a page at this address.
    pub fn join(&self, text: &str) -> Option<Self> {
        let text = text.trim_matches(|c: char| c <= ' ');
        if let Some((scheme, rest)) = split_scheme(text) {
            // "http:page.html" was once a way to write a relative address.
            let relative = scheme == self.scheme && matches!(scheme.as_str(), "http" | "https") && !rest.starts_with(['/', '\\']);
            return if relative { self.join(rest) } else { Self::parse(text) };
        }
        if let Some(fragment) = text.strip_prefix('#') {
            return Some(Self { fragment: Some(escape(fragment, b"`")), ..self.clone() });
        }
        if !matches!(self.scheme.as_str(), "http" | "https" | "file") {
            // Scripts make addresses such as "x:/", to join them with others.
            if !self.path.starts_with('/') || self.path.starts_with("//") || text.starts_with("//") {
                return None;
            }
            let web = Self { scheme: "http".into(), host: "x".into(), ..self.clone() };
            // Elsewhere than on the web, the query is not told apart from the path.
            let (path, query) = self.path.split_once('?').map_or((self.path.as_str(), None), |(p, q)| (p, Some(q.to_string())));
            let new = Self { path: path.into(), query, ..web }.join(text)?;
            let path = new.path + &new.query.map(|q| format!("?{q}")).unwrap_or_default();
            return Some(Self { scheme: self.scheme.clone(), host: String::new(), path, query: None, ..new });
        }
        if text.is_empty() {
            return Some(Self { fragment: None, ..self.clone() });
        }
        let end = text.find(['?', '#']).unwrap_or(text.len());
        let (path, rest) = (text[..end].replace('\\', "/"), &text[end..]);
        if path.starts_with("//") {
            return Self::parse(&format!("{}:{path}{rest}", self.scheme));
        }
        let path = if path.is_empty() {
            let query = if rest.starts_with('?') { "" } else { self.query.as_deref().unwrap_or("") };
            let query = if query.is_empty() { String::new() } else { format!("?{query}") };
            format!("{}{query}", self.path)
        } else if path.starts_with('/') {
            path
        } else {
            format!("{}{path}", &self.path[..self.path.rfind('/').map_or(0, |at| at + 1)])
        };
        Self::parse(&format!("{}{path}{rest}", self.origin()))
    }

    /// Scheme, host and port, such as `https://example.com`.
    pub fn origin(&self) -> String {
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        format!("{}://{}{port}", self.scheme, self.host)
    }

    pub fn port_or_usual(&self) -> u16 {
        self.port.or(usual_port(&self.scheme)).unwrap_or(0)
    }

    /// Path and query, as a request asks for them.
    pub fn target(&self) -> String {
        match &self.query {
            Some(query) => format!("{}?{query}", self.path),
            None => self.path.clone(),
        }
    }

    /// Whether the two only differ in their fragment, and so are the same page.
    pub fn same_page(&self, other: &Url) -> bool {
        Self { fragment: None, ..self.clone() } == Self { fragment: None, ..other.clone() }
    }

    /// The fragment as an element's id would have it.
    pub fn anchor(&self) -> Option<String> {
        self.fragment.as_ref().map(|f| String::from_utf8_lossy(&unescape(f)).into_owned())
    }

    /// The address of a file on this computer.
    pub fn from_path(path: &std::path::Path) -> Option<Self> {
        let path = std::path::absolute(path).ok()?;
        let path = path.to_str()?.replace('\\', "/").replace('%', "%25").replace('#', "%23").replace('?', "%3F");
        Self::parse(&format!("file:///{path}"))
    }

    /// The file a `file:` address means. Nothing for other computers: asking them for a file
    /// would hand them the name and a hash of the password of whoever is signed in.
    pub fn to_path(&self) -> Option<std::path::PathBuf> {
        if self.scheme != "file" || !self.host.is_empty() {
            return None;
        }
        let path = String::from_utf8(unescape(&self.path)).ok()?;
        let path = path.strip_prefix('/')?;
        let drive = path.as_bytes().first()?.is_ascii_alphabetic() && path[1..].starts_with(":/");
        drive.then(|| std::path::PathBuf::from(path.replace('/', "\\")))
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if matches!(self.scheme.as_str(), "http" | "https" | "file") {
            write!(f, "{}{}", self.origin(), self.target())?;
        } else {
            write!(f, "{}:{}", self.scheme, self.path)?;
        }
        match &self.fragment {
            Some(fragment) => write!(f, "#{fragment}"),
            None => Ok(()),
        }
    }
}
