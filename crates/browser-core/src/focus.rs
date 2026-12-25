//! A stretch of work on one tab: how long it lasts, where it may go, and what waits until it is over.

use url::Url;

pub const LATER_LIMIT: usize = 20;
/// The longest one, in minutes. Zero stands for no limit.
pub const LONGEST: u32 = 480;

pub struct Session {
    pub goal: String,
    pub minutes: u32,
    /// When the time is up, in milliseconds since 1970.
    pub ends: Option<u64>,
    /// The time is up, and the person has not said yet how to go on.
    pub over: bool,
    /// Only these sites open without a question. Empty until the first site has loaded.
    pub stay: bool,
    pub sites: Vec<String>,
    /// An address outside them that waits for an answer.
    pub strayed: Option<Url>,
    /// Links to open when it is over.
    pub later: Vec<Url>,
}

impl Session {
    pub fn new(goal: &str, minutes: u32, stay: bool, page: Option<&Url>, now: u64, minute: u64) -> Self {
        let minutes = minutes.min(LONGEST);
        let mut session = Self {
            goal: crate::look::short(goal, 80), minutes, ends: (minutes > 0).then(|| now + u64::from(minutes) * minute),
            over: false, stay, sites: Vec::new(), strayed: None, later: Vec::new(),
        };
        if let Some(page) = page {
            session.arrived(page);
        }
        session
    }

    /// The first site that opens is the one to stay on.
    pub fn arrived(&mut self, page: &Url) {
        if self.stay && self.sites.is_empty() {
            self.allow(page);
        }
    }

    pub fn allow(&mut self, page: &Url) {
        if let Some(host) = page.host_str().filter(|_| matches!(page.scheme(), "http" | "https")) {
            self.sites.push(plain(host).to_owned());
        }
    }

    /// Says whether the time has just run out.
    pub fn check(&mut self, now: u64) -> bool {
        let up = !self.over && self.ends.is_some_and(|ends| ends <= now);
        self.over |= up;
        up
    }

    /// More time, counted from now when the old one is already up.
    pub fn extend(&mut self, minutes: u32, now: u64, minute: u64) {
        let minutes = minutes.clamp(1, LONGEST);
        self.ends = Some(self.ends.unwrap_or(now).max(now) + u64::from(minutes) * minute);
        self.minutes = self.minutes.saturating_add(minutes);
        self.over = false;
    }

    /// Keeps a link for afterwards. Says whether there was room for it.
    pub fn keep(&mut self, link: Url) -> bool {
        if !matches!(link.scheme(), "http" | "https") {
            return false;
        }
        if self.later.contains(&link) {
            return true;
        }
        if self.later.len() >= LATER_LIMIT {
            return false;
        }
        self.later.push(link);
        true
    }
}

fn plain(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// Whether this address belongs to one of the sites, or to a part of one.
pub fn within(sites: &[String], url: &Url) -> bool {
    if sites.is_empty() || !matches!(url.scheme(), "http" | "https") {
        return true;
    }
    let Some(host) = url.host_str().map(plain) else { return true };
    let part_of = |a: &str, b: &str| a.strip_suffix(b).is_some_and(|rest| rest.ends_with('.'));
    sites.iter().any(|site| host == site || part_of(host, site))
}
