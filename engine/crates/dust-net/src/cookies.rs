//! Cookies, kept in memory for as long as the program runs. See `profile` for what is written down.
//!
//! Windows has a store of its own for them, but it does not know `SameSite`, which is what keeps
//! other sites from doing things in someone's name, nor could scripts be kept from `HttpOnly` ones.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::url::Url;

const MAX_COOKIES: usize = 3000;
const MAX_PER_DOMAIN: usize = 150;
const MAX_LENGTH: usize = 4096;

#[derive(Clone, Copy, PartialEq, Debug)]
enum SameSite {
    /// Only for requests that come from the site itself.
    Strict,
    /// Also when someone follows a link to it.
    Lax,
    None,
}

#[derive(Clone, Debug)]
struct Cookie {
    name: String,
    value: String,
    domain: String,
    /// Not for the hosts below the domain.
    host_only: bool,
    path: String,
    secure: bool,
    http_only: bool,
    same_site: SameSite,
    /// None: until the program ends.
    expires: Option<SystemTime>,
}

/// How a request came about.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Situation {
    pub same_site: bool,
    /// Someone goes to a page, without sending anything there.
    pub visit: bool,
}

#[derive(Default)]
pub(crate) struct Jar {
    cookies: Vec<Cookie>,
    /// Another one after each change.
    version: u64,
}

static JAR: Mutex<Jar> = Mutex::new(Jar { cookies: Vec::new(), version: 0 });

pub(crate) fn jar() -> MutexGuard<'static, Jar> {
    JAR.lock().unwrap_or_else(|e| e.into_inner())
}

/// The cookies that a script on a page sees.
pub fn script_cookies(page: &Url, within: Option<&Url>) -> String {
    let same_site = within.is_none_or(|w| is_same_site(w, page));
    jar().header(page, Situation { same_site, visit: same_site }, true)
}

/// A script sets a cookie.
pub fn set_script_cookie(page: &Url, within: Option<&Url>, text: &str) {
    if matches!(page.scheme.as_str(), "http" | "https") {
        jar().set(page, text, true, within.is_none_or(|w| is_same_site(w, page)));
    }
}

fn is_address(host: &str) -> bool {
    host.starts_with('[') || host.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Endings under which everybody can have a name. The whole list has thousands; without it, these
/// are the common patterns and the largest hosts.
fn is_public(domain: &str) -> bool {
    const SHARED: &[&str] = &[
        "github.io", "gitlab.io", "pages.dev", "workers.dev", "web.app", "firebaseapp.com", "herokuapp.com", "vercel.app", "netlify.app",
        "blogspot.com", "azurewebsites.net", "cloudfront.net", "amazonaws.com", "s3.amazonaws.com", "appspot.com", "fly.dev", "onrender.com",
        "glitch.me", "neocities.org", "ngrok.io", "ngrok-free.app", "trycloudflare.com", "surge.sh", "deno.dev", "wordpress.com", "myshopify.com",
    ];
    let labels: Vec<&str> = domain.split('.').collect();
    let common = match labels.as_slice() {
        [_] => true,
        [second, top] if top.len() == 2 => matches!(*second, "co" | "com" | "org" | "net" | "gov" | "edu" | "ac" | "ne" | "or" | "go" | "gob" | "mil" | "sch" | "me"),
        _ => false,
    };
    common || SHARED.contains(&domain)
}

/// The part of a host that belongs to one owner, such as `example.co.uk`.
fn site(host: &str) -> &str {
    if is_address(host) {
        return host;
    }
    let mut site = host;
    let mut rest = host;
    while !is_public(rest) {
        site = rest;
        match rest.split_once('.') {
            Some((_, after)) => rest = after,
            None => break,
        }
    }
    site
}

/// The site that an address belongs to, as text.
pub(crate) fn home(url: &Url) -> String {
    format!("{}://{}", url.scheme, site(&url.host))
}

pub fn is_same_site(a: &Url, b: &Url) -> bool {
    a.scheme == b.scheme && site(&a.host) == site(&b.host)
}

fn within(host: &str, domain: &str) -> bool {
    host == domain || !is_address(host) && host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
}

/// Reads dates like `Wed, 09 Jun 2027 10:18:14 GMT`, in all their variations.
pub(crate) fn date(text: &str) -> Option<SystemTime> {
    let (mut day, mut month, mut year, mut time) = (None, None, None, None);
    for part in text.split(|c: char| c == ' ' || c == ',' || c == '-').filter(|p| !p.is_empty()) {
        if time.is_none() && part.contains(':') {
            let mut numbers = part.split(':').map(|n| n.parse::<u64>().ok());
            time = Some((numbers.next()??, numbers.next()??, numbers.next().unwrap_or(Some(0))?));
        } else if let Ok(number) = part.parse::<i64>() {
            if day.is_none() { day = Some(number) } else if year.is_none() { year = Some(number) }
        } else if month.is_none() && part.is_char_boundary(3) && part.len() >= 3 {
            let names = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
            month = names.iter().position(|n| part[..3].eq_ignore_ascii_case(n)).map(|m| m as i64 + 1);
        }
    }
    let ((hour, minute, second), day, month, mut year) = (time?, day?, month?, year?);
    if year < 100 {
        year += if year < 70 { 2000 } else { 1900 };
    }
    if !(1..=31).contains(&day) || !(1..=9999).contains(&year) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // Days since 1970, counting years from March so that leap days come last.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    let seconds = (days * 86_400).max(0) as u64 + hour * 3600 + minute * 60 + second;
    Some(UNIX_EPOCH + Duration::from_secs(seconds))
}

impl Jar {
    /// Takes in a `Set-Cookie` header, or what a script says.
    pub fn set(&mut self, url: &Url, text: &str, script: bool, same_site: bool) {
        let mut parts = text.split(';');
        let first = parts.next().unwrap_or("");
        let (name, value) = first.split_once('=').unwrap_or(("", first));
        let (name, value) = (name.trim().to_string(), value.trim().to_string());
        let hidden = |s: &str| s.chars().any(|c| c.is_control());
        if name.is_empty() && value.is_empty() || name.len() + value.len() > MAX_LENGTH || hidden(&name) || hidden(&value) {
            return;
        }
        let folder = &url.path[..url.path.rfind('/').unwrap_or(0).max(1).min(url.path.len())];
        let folder = if folder.starts_with('/') { folder.to_string() } else { "/".to_string() };
        let mut new = Cookie {
            name,
            value,
            domain: url.host.clone(),
            host_only: true,
            path: folder,
            secure: false,
            http_only: false,
            same_site: SameSite::Lax,
            expires: None,
        };
        let mut age = None;
        let mut with_path = false;
        for part in parts {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "domain" if !value.is_empty() => {
                    let domain = value.trim_start_matches('.').to_ascii_lowercase();
                    // Nobody sets cookies for others, or for a whole country.
                    if !within(&url.host, &domain) || is_public(&domain) && domain != url.host {
                        return;
                    }
                    new.host_only = is_public(&domain) || is_address(&domain);
                    new.domain = domain;
                }
                "path" if value.starts_with('/') => (new.path, with_path) = (value.to_string(), true),
                "secure" => new.secure = true,
                "httponly" => new.http_only = true,
                "samesite" => {
                    new.same_site = match value.to_ascii_lowercase().as_str() {
                        "strict" => SameSite::Strict,
                        "none" => SameSite::None,
                        _ => SameSite::Lax,
                    }
                }
                "expires" => new.expires = date(value),
                "max-age" => age = value.parse::<i64>().ok(),
                _ => {}
            }
        }
        let now = SystemTime::now();
        if let Some(age) = age {
            new.expires = Some(if age <= 0 { UNIX_EPOCH } else { now + Duration::from_secs(age.min(400 * 86_400) as u64) });
        }
        let trusted = url.scheme == "https" || url.host == "localhost" || url.host.starts_with("127.");
        let prefixed = if new.name.starts_with("__Host-") { new.secure && new.host_only && with_path && new.path == "/" } else { !new.name.starts_with("__Secure-") || new.secure };
        if new.secure && !trusted
            || new.http_only && script
            || new.same_site == SameSite::None && !new.secure
            || new.same_site != SameSite::None && !same_site
            || !prefixed
        {
            return;
        }
        let same = |c: &Cookie| c.name == new.name && c.domain == new.domain && c.path == new.path && c.host_only == new.host_only;
        // Neither scripts nor unprotected connections can put their own in the place of better ones.
        if self.cookies.iter().any(|c| same(c) && (c.http_only && script || c.secure && !trusted)) {
            return;
        }
        let old = self.cookies.iter().position(same);
        let gone = new.expires.is_some_and(|e| e <= now);
        self.version += 1;
        match (old, gone) {
            (Some(at), true) => drop(self.cookies.remove(at)),
            (Some(at), false) => self.cookies[at] = new,
            (None, true) => {}
            (None, false) => {
                self.cookies.retain(|c| c.expires.is_none_or(|e| e > now));
                if self.cookies.iter().filter(|c| c.domain == new.domain).count() >= MAX_PER_DOMAIN {
                    let at = self.cookies.iter().position(|c| c.domain == new.domain).unwrap();
                    self.cookies.remove(at);
                } else if self.cookies.len() >= MAX_COOKIES {
                    self.cookies.remove(0);
                }
                self.cookies.push(new);
            }
        }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn clear(&mut self) {
        self.cookies.clear();
        self.version += 1;
    }

    /// Those that are to outlive the program, with a line of what they are, their name, value,
    /// domain and path for each.
    pub fn lasting(&self) -> Vec<String> {
        let now = SystemTime::now();
        let mut out = Vec::new();
        for c in &self.cookies {
            let Some(expires) = c.expires.filter(|&e| e > now) else { continue };
            let until = expires.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
            let site = match c.same_site {
                SameSite::Strict => 's',
                SameSite::Lax => 'l',
                SameSite::None => 'n',
            };
            let flag = |is: bool, letter| if is { letter } else { '-' };
            out.push(format!("{until} {site}{}{}{}", flag(c.host_only, 'h'), flag(c.secure, 'e'), flag(c.http_only, 'o')));
            out.extend([&c.name, &c.value, &c.domain, &c.path].map(|s| s.clone()));
        }
        out
    }

    /// Takes in what [`Jar::lasting`] gave.
    pub fn restore(&mut self, texts: &[String]) {
        let now = SystemTime::now();
        for [what, name, value, domain, path] in texts.as_chunks::<5>().0 {
            let Some((until, flags)) = what.split_once(' ') else { continue };
            let Some(expires) = until.parse().ok().and_then(|s| UNIX_EPOCH.checked_add(Duration::from_secs(s))) else { continue };
            if expires <= now || self.cookies.len() >= MAX_COOKIES {
                continue;
            }
            self.cookies.push(Cookie {
                name: name.clone(),
                value: value.clone(),
                domain: domain.clone(),
                host_only: flags.contains('h'),
                path: path.clone(),
                secure: flags.contains('e'),
                http_only: flags.contains('o'),
                same_site: match flags.as_bytes().first() {
                    Some(b'n') => SameSite::None,
                    Some(b'l') => SameSite::Lax,
                    _ => SameSite::Strict,
                },
                expires: Some(expires),
            });
        }
        self.version += 1;
    }

    /// What a request to an address says, or what a script there sees.
    pub fn header(&self, url: &Url, situation: Situation, script: bool) -> String {
        let now = SystemTime::now();
        let trusted = url.scheme == "https" || url.host == "localhost" || url.host.starts_with("127.");
        let path = if url.path.starts_with('/') { url.path.as_str() } else { "/" };
        let mut found: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| if c.host_only { url.host == c.domain } else { within(&url.host, &c.domain) })
            .filter(|c| path.strip_prefix(c.path.as_str()).is_some_and(|rest| c.path.ends_with('/') || rest.is_empty() || rest.starts_with('/')))
            .filter(|c| c.expires.is_none_or(|e| e > now) && (!c.secure || trusted) && !(c.http_only && script))
            .filter(|c| situation.same_site || c.same_site == SameSite::None || c.same_site == SameSite::Lax && situation.visit)
            .collect();
        // The longest path first.
        found.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        let each = |c: &&Cookie| if c.name.is_empty() { c.value.clone() } else { format!("{}={}", c.name, c.value) };
        found.iter().map(each).collect::<Vec<_>>().join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Situation = Situation { same_site: true, visit: false };
    const LINK: Situation = Situation { same_site: false, visit: true };
    const FOREIGN: Situation = Situation { same_site: false, visit: false };

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn jar(from: &str, cookies: &[&str]) -> Jar {
        let mut jar = Jar::default();
        cookies.iter().for_each(|c| jar.set(&url(from), c, false, true));
        jar
    }

    #[test]
    fn who_gets_what() {
        let jar = jar(
            "https://www.a.com/x/y",
            &["own=1; Path=/", "all=2; Domain=.a.com; Path=/", "deep=3", "other=4; Domain=b.com", "wide=5; Domain=com", "safe=6; Secure; Path=/", "bad=7; SameSite=None"],
        );
        let get = |to: &str| jar.header(&url(to), HOME, false);
        assert_eq!(get("https://www.a.com/x/z"), "deep=3; own=1; all=2; safe=6");
        assert_eq!(get("https://www.a.com/xy"), "own=1; all=2; safe=6");
        assert_eq!(get("http://www.a.com/"), "own=1; all=2");
        assert_eq!((get("https://a.com/").as_str(), get("https://b.a.com/").as_str(), get("https://ba.com/").as_str()), ("all=2", "all=2", ""));
    }

    #[test]
    fn other_sites_get_little() {
        let jar = jar("https://a.com/", &["lax=1", "strict=2; SameSite=Strict", "none=3; SameSite=None; Secure"]);
        let get = |s| jar.header(&url("https://a.com/"), s, false);
        assert_eq!((get(HOME), get(LINK), get(FOREIGN)), ("lax=1; strict=2; none=3".into(), "lax=1; none=3".into(), "none=3".into()));
    }

    #[test]
    fn scripts_see_no_secrets() {
        let mut jar = jar("https://a.com/", &["key=1; HttpOnly", "open=2"]);
        let at = url("https://a.com/");
        jar.set(&at, "key=stolen", true, true);
        jar.set(&at, "mine=3; HttpOnly", true, true);
        assert_eq!((jar.header(&at, HOME, true), jar.header(&at, HOME, false)), ("open=2".into(), "key=1; open=2".into()));
    }

    #[test]
    fn they_end() {
        let mut jar = jar("https://a.com/", &["a=1; Max-Age=100", "b=2; Expires=Wed, 09 Jun 2021 10:18:14 GMT", "c=3; Expires=Sat, 09-Jun-68 10:18:14 GMT", "d=4"]);
        let at = url("https://a.com/");
        assert_eq!(jar.header(&at, HOME, false), "a=1; c=3; d=4");
        jar.set(&at, "a=; Max-Age=0", false, true);
        jar.set(&at, "d=5", false, true);
        assert_eq!(jar.header(&at, HOME, false), "c=3; d=5");
        let seconds = |t| date(t).unwrap().duration_since(UNIX_EPOCH).unwrap().as_secs();
        assert_eq!((seconds("Thu, 01 Jan 1970 00:00:10 GMT"), seconds("Tue, 29 Feb 2000 12:00:00 GMT")), (10, 951_825_600));
    }

    #[test]
    fn some_outlast_the_program() {
        let old = jar("https://a.b.com/x/", &["key=1; Max-Age=1000; HttpOnly; Secure; SameSite=Strict", "wide=2; Domain=b.com; Max-Age=1000; Path=/", "short=3", "any=4; Max-Age=1000; SameSite=None; Secure"]);
        let mut new = Jar::default();
        new.restore(&old.lasting());
        for (to, situation, script) in [("https://a.b.com/x/", HOME, false), ("https://a.b.com/x/", HOME, true), ("https://a.b.com/x/", LINK, false), ("http://b.com/", HOME, false), ("https://a.b.com/x/", FOREIGN, false)] {
            let expected = old.header(&url(to), situation, script).replace("; short=3", "").replace("short=3; ", "");
            assert_eq!(new.header(&url(to), situation, script), expected, "{to}");
        }
        assert_eq!(new.lasting(), old.lasting());
        new.restore(&["x".into(), "a".into(), "b".into(), "c".into(), "d".into(), "99999999999999999999 l".into()]);
        assert_eq!(new.lasting(), old.lasting());
    }

    #[test]
    fn sites() {
        for (host, own) in [("a.b.com", "b.com"), ("a.b.co.uk", "b.co.uk"), ("me.github.io", "me.github.io"), ("1.2.3.4", "1.2.3.4"), ("localhost", "localhost"), ("com", "com")] {
            assert_eq!(site(host), own);
        }
    }
}
