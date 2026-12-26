//! A stretch of work on one tab: how long it lasts, where it may go, and what waits until it is over.

use serde::{Deserialize, Serialize};
use url::Url;

pub const LATER_LIMIT: usize = 20;
/// The most rounds of work with breaks between them.
pub const ROUNDS: u32 = 12;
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
    /// How many rounds there are with a break between them. One without breaks.
    pub rounds: u32,
    pub round: u32,
    /// How long a break is, in minutes.
    pub rest: u32,
    /// It is a break now.
    pub resting: bool,
    pub paused: bool,
    /// How much was left when it was paused, in milliseconds. Nothing without a limit.
    left: Option<u64>,
    /// How long a round is, whatever was added to one of them.
    length: u32,
    /// From when work has not been counted yet.
    since: Option<u64>,
    worked: u64,
}

/// What the clock has just brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Rest,
    Work,
    Over,
}

/// A session as it is kept while Dust is closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub page: String,
    goal: String,
    minutes: u32,
    length: u32,
    /// Milliseconds.
    left: Option<u64>,
    over: bool,
    stay: bool,
    sites: Vec<String>,
    later: Vec<String>,
    rounds: u32,
    round: u32,
    rest: u32,
    resting: bool,
}

impl Session {
    pub fn new(goal: &str, minutes: u32, stay: bool, page: Option<&Url>, now: u64, minute: u64) -> Self {
        let minutes = minutes.min(LONGEST);
        let mut session = Self {
            goal: crate::look::short(goal, 80), minutes, ends: (minutes > 0).then(|| now + u64::from(minutes) * minute),
            over: false, stay, sites: Vec::new(), strayed: None, later: Vec::new(),
            rounds: 1, round: 1, rest: 5, resting: false, paused: false, left: None, length: minutes, since: Some(now), worked: 0,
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

    /// Several rounds with breaks. They need a length.
    pub fn in_rounds(mut self, rounds: u32, rest: u32) -> Self {
        if self.minutes > 0 {
            (self.rounds, self.rest) = (rounds.clamp(1, ROUNDS), rest.clamp(1, 60));
        }
        self
    }

    /// Every fourth break is three times as long.
    pub fn rest_now(&self) -> u32 {
        if self.round.is_multiple_of(4) { self.rest * 3 } else { self.rest }
    }

    /// Says what has just begun, if the time of what was before it has run out.
    pub fn check(&mut self, now: u64, minute: u64) -> Option<Turn> {
        if self.over || self.paused || self.ends.is_none_or(|ends| ends > now) {
            return None;
        }
        Some(self.next(now, minute))
    }

    /// Goes on to the break, to the next round, or to the end.
    pub fn next(&mut self, now: u64, minute: u64) -> Turn {
        self.settle(now);
        (self.paused, self.left) = (false, None);
        if self.resting {
            (self.resting, self.round, self.minutes) = (false, self.round + 1, self.length);
            (self.ends, self.since) = (Some(now + u64::from(self.length) * minute), Some(now));
            Turn::Work
        } else if self.round < self.rounds {
            (self.resting, self.minutes) = (true, self.rest_now());
            (self.ends, self.since) = (Some(now + u64::from(self.minutes) * minute), None);
            Turn::Rest
        } else {
            (self.over, self.since) = (true, None);
            Turn::Over
        }
    }

    pub fn pause(&mut self, now: u64) {
        if !self.over && !self.paused {
            self.settle(now);
            (self.left, self.paused, self.since) = (self.ends.map(|ends| ends.saturating_sub(now)), true, None);
            self.ends = None;
        }
    }

    pub fn resume(&mut self, now: u64) {
        if self.paused {
            self.ends = self.left.take().map(|left| now + left);
            (self.paused, self.since) = (false, (!self.resting).then_some(now));
        }
    }

    /// How much is left while it is paused.
    pub fn left(&self) -> Option<u64> {
        self.left
    }

    /// Sites are only kept closed while there is work to do.
    pub fn guards(&self) -> bool {
        !self.paused && !self.resting
    }

    fn settle(&mut self, now: u64) -> u64 {
        let until = self.ends.map_or(now, |ends| ends.min(now));
        let Some(since) = self.since else { return 0 };
        self.since = Some(until.max(since));
        self.worked += until.saturating_sub(since);
        self.worked
    }

    /// The work since the last time somebody asked, in milliseconds.
    pub fn take_worked(&mut self, now: u64) -> u64 {
        self.settle(now);
        std::mem::take(&mut self.worked)
    }

    pub fn keep_for_next_time(&self, now: u64) -> Kept {
        Kept {
            page: String::new(), goal: self.goal.clone(), minutes: self.minutes, length: self.length, left: self.left.or(self.ends.map(|e| e.saturating_sub(now))), over: self.over, stay: self.stay,
            sites: self.sites.clone(), later: self.later.iter().map(Url::to_string).collect(), rounds: self.rounds, round: self.round, rest: self.rest, resting: self.resting,
        }
    }

    /// It waits, paused, until the person goes on.
    pub fn from_last_time(kept: Kept) -> Self {
        let later = kept.later.iter().filter_map(|u| Url::parse(u).ok()).take(LATER_LIMIT).collect();
        Self {
            goal: kept.goal, minutes: kept.minutes, length: kept.length, ends: None, over: kept.over, stay: kept.stay, sites: kept.sites, strayed: None, later, rounds: kept.rounds.clamp(1, ROUNDS),
            round: kept.round.max(1), rest: kept.rest.clamp(1, 60), resting: kept.resting, paused: !kept.over, left: kept.left, since: None, worked: 0,
        }
    }

    /// More time, counted from now when the old one is already up.
    pub fn extend(&mut self, minutes: u32, now: u64, minute: u64) {
        let minutes = minutes.clamp(1, LONGEST);
        if self.paused {
            self.left = Some(self.left.unwrap_or(0) + u64::from(minutes) * minute);
        } else {
            self.ends = Some(self.ends.unwrap_or(now).max(now) + u64::from(minutes) * minute);
        }
        if self.over {
            self.since = Some(now);
        }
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

pub(crate) fn plain(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// Whether an address may open: it is on none of the closed sites, and on one of the open ones if there are any.
pub fn may_open(only: &[String], never: &[String], url: &Url) -> bool {
    within(only, url) && (never.is_empty() || !matches!(url.scheme(), "http" | "https") || !within(never, url))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_have_breaks_and_only_work_is_counted() {
        let mut s = Session::new("", 25, false, None, 0, 1).in_rounds(2, 5);
        assert_eq!((s.check(24, 1), s.check(25, 1)), (None, Some(Turn::Rest)));
        assert!(!s.guards() && s.ends == Some(30));
        assert_eq!(s.take_worked(28), 25);
        assert_eq!(s.check(30, 1), Some(Turn::Work));
        assert_eq!((s.round, s.guards(), s.ends), (2, true, Some(55)));
        assert_eq!(s.check(60, 1), Some(Turn::Over));
        assert_eq!((s.take_worked(90), s.over), (25, true));
        s.extend(5, 100, 1);
        assert_eq!((s.over, s.ends, s.take_worked(103)), (false, Some(105), 3));
    }

    #[test]
    fn a_pause_stops_the_clock_also_while_dust_is_closed() {
        let mut s = Session::new("Goal", 25, true, Url::parse("https://a.test/").ok().as_ref(), 0, 1);
        s.pause(10);
        assert_eq!((s.check(99, 1), s.left(), s.take_worked(99)), (None, Some(15), 10));
        let mut s = Session::from_last_time(s.keep_for_next_time(99));
        assert!(s.paused && s.sites == ["a.test"]);
        s.resume(200);
        assert_eq!((s.ends, s.check(214, 1), s.check(215, 1)), (Some(215), None, Some(Turn::Over)));
        // One that ran when Dust went away waits as well.
        let s = Session::new("", 25, false, None, 0, 1);
        assert_eq!(Session::from_last_time(s.keep_for_next_time(5)).left(), Some(20));
    }

    #[test]
    fn closed_sites_stay_closed_and_open_ones_open() {
        let url = |s| Url::parse(s).unwrap();
        let (only, never) = (vec!["work.test".to_owned()], vec!["fun.test".to_owned()]);
        assert!(may_open(&only, &never, &url("https://docs.work.test/")) && !may_open(&only, &[], &url("https://other.test/")));
        assert!(may_open(&[], &never, &url("https://other.test/")) && !may_open(&[], &never, &url("https://www.fun.test/x")));
        assert!(may_open(&[], &never, &url("about:blank")));
    }
}
