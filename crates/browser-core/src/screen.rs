//! How long each site was looked at, day by day. It stays in the profile's folder and goes nowhere else.

use crate::{extension::site_name, focus::{plain, within}, json_file};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::{Path, PathBuf}};
use url::Url;

/// How many days are kept.
const DAYS: u32 = 100;
const SITES: usize = 400;
/// Sites that are for fun, unless the person says something else.
const FUN: [&str; 38] = [
    "youtube.com", "netflix.com", "twitch.tv", "tiktok.com", "facebook.com", "instagram.com", "x.com", "twitter.com", "reddit.com", "snapchat.com", "pinterest.com", "threads.net", "threads.com",
    "primevideo.com", "disneyplus.com", "hulu.com", "max.com", "shahid.mbc.net", "watchit.com", "crunchyroll.com", "dailymotion.com", "vimeo.com", "spotify.com", "soundcloud.com", "anghami.com",
    "9gag.com", "imgur.com", "tumblr.com", "roblox.com", "steampowered.com", "epicgames.com", "chess.com", "poki.com", "kick.com", "discord.com", "bsky.app", "imdb.com", "yallakora.com",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    /// Milliseconds on each site: all of them, and those in a focus session.
    pub sites: BTreeMap<String, [u64; 2]>,
    /// Milliseconds in each hour.
    pub hours: [u64; 24],
    /// Milliseconds of work in focus sessions, and how many rounds were finished.
    pub focus: u64,
    pub rounds: u32,
    /// Minutes beyond the limit that were given to a site on this day.
    pub more: BTreeMap<String, u32>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    /// By the number of the day since 1970, as the clock on the wall counts.
    days: BTreeMap<u32, Day>,
    /// Minutes a day.
    limits: BTreeMap<String, u32>,
    /// What the person said about a site: for fun, or not.
    fun: BTreeMap<String, bool>,
    /// Closed, and always open, during a focus session.
    closed: Vec<String>,
    open: Vec<String>,
}

pub struct ScreenTime {
    path: PathBuf,
    data: Data,
    changed: bool,
}

/// The name under which a page is counted. Only websites have one.
pub fn counted_as(page: &Url) -> Option<String> {
    page.host_str().filter(|h| !h.is_empty() && matches!(page.scheme(), "http" | "https")).map(|h| plain(h).to_owned())
}

fn part_of(host: &str, site: &str) -> bool {
    host == site || host.strip_suffix(site).is_some_and(|rest| rest.ends_with('.'))
}

impl ScreenTime {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("screen_time.json");
        Ok(Self { data: json_file::load(&path)?, path, changed: false })
    }

    pub fn count(&mut self, day: u32, hour: u32, site: &str, ms: u64, focused: bool) {
        self.data.days.retain(|d, _| d + DAYS > day);
        let today = self.data.days.entry(day).or_default();
        if today.sites.len() < SITES || today.sites.contains_key(site) {
            let spent = today.sites.entry(site.to_owned()).or_default();
            spent[0] += ms;
            spent[1] += if focused { ms } else { 0 };
        }
        today.hours[hour.min(23) as usize] += ms;
        self.changed = true;
    }

    pub fn worked(&mut self, day: u32, ms: u64, rounds: u32) {
        if ms > 0 || rounds > 0 {
            let today = self.data.days.entry(day).or_default();
            today.focus += ms;
            today.rounds += rounds;
            self.changed = true;
        }
    }

    /// Writes down what was counted. Counting itself writes nothing.
    pub fn save(&mut self) -> io::Result<()> {
        if !std::mem::take(&mut self.changed) {
            return Ok(());
        }
        json_file::save(&self.path, &self.data)
    }

    fn save_now(&mut self) -> io::Result<()> {
        self.changed = true;
        self.save()
    }

    pub fn days(&self) -> &BTreeMap<u32, Day> {
        &self.data.days
    }

    pub fn limits(&self) -> &BTreeMap<String, u32> {
        &self.data.limits
    }

    pub fn closed(&self) -> &[String] {
        &self.data.closed
    }

    pub fn always_open(&self) -> &[String] {
        &self.data.open
    }

    pub fn is_fun(&self, host: &str) -> bool {
        let said = self.data.fun.iter().filter(|(site, _)| part_of(host, site)).max_by_key(|(site, _)| site.len());
        said.map_or_else(|| FUN.iter().any(|site| part_of(host, site)), |(_, fun)| *fun)
    }

    pub fn set_fun(&mut self, host: &str, fun: bool) -> io::Result<()> {
        self.data.fun.insert(host.to_owned(), fun);
        self.save_now()
    }

    /// Minutes a day for a site and all of its parts. Without any there is no limit. Says whether that was the name of a site.
    pub fn set_limit(&mut self, site: &str, minutes: u32) -> io::Result<bool> {
        let Some(site) = site_name(site).filter(|s| s.contains('.') || s == "localhost") else { return Ok(false) };
        match minutes {
            0 => { self.data.limits.remove(&site); }
            m => { self.data.limits.insert(site, m.min(24 * 60)); }
        }
        self.save_now().map(|()| true)
    }

    /// Puts a site in one of the two lists for focus sessions, or takes it out.
    pub fn set_in_focus(&mut self, site: &str, open: bool, on: bool) -> io::Result<bool> {
        let Some(site) = site_name(site).filter(|s| s.contains('.') || s == "localhost") else { return Ok(false) };
        self.data.closed.retain(|s| *s != site);
        self.data.open.retain(|s| *s != site);
        if on {
            let list = if open { &mut self.data.open } else { &mut self.data.closed };
            list.push(site);
            list.sort();
        }
        self.save_now().map(|()| true)
    }

    /// The limit this page has used up today, if it has one that is.
    pub fn used_up(&self, day: u32, page: &Url) -> Option<(&str, u32)> {
        let host = counted_as(page)?;
        self.data.limits.iter().filter(|(site, _)| part_of(&host, site)).find(|(site, minutes)| {
            let Some(today) = self.data.days.get(&day) else { return false };
            let spent: u64 = today.sites.iter().filter(|(h, _)| part_of(h, site)).map(|(_, [all, _])| all).sum();
            spent >= u64::from(**minutes + today.more.get(*site).copied().unwrap_or(0)) * 60_000
        }).map(|(site, minutes)| (site.as_str(), *minutes))
    }

    /// More time today. Counted from what was spent, so that the minutes are whole.
    pub fn give_more(&mut self, day: u32, site: &str, minutes: u32) -> io::Result<()> {
        let limit = self.data.limits.get(site).copied().unwrap_or(0);
        let today = self.data.days.entry(day).or_default();
        let spent: u64 = today.sites.iter().filter(|(h, _)| part_of(h, site)).map(|(_, [all, _])| all).sum();
        let beyond = (spent.div_ceil(60_000) as u32).saturating_sub(limit);
        today.more.insert(site.to_owned(), beyond.saturating_add(minutes));
        self.save_now()
    }

    /// Forgets what was counted. Limits and lists stay.
    pub fn forget(&mut self) -> io::Result<()> {
        self.data.days.clear();
        self.save_now()
    }

    /// Whether a page is on one of the sites that are closed during focus sessions.
    pub fn is_closed(&self, page: &Url) -> bool {
        !self.data.closed.is_empty() && within(&self.data.closed, page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_is_counted_kept_and_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ScreenTime::open(dir.path()).unwrap();
        s.count(1, 9, "old.test", 5, false);
        s.count(200, 9, "a.test", 1000, false);
        s.count(200, 10, "a.test", 500, true);
        s.worked(200, 700, 1);
        s.save().unwrap();
        let mut s = ScreenTime::open(dir.path()).unwrap();
        assert_eq!(s.days().len(), 1, "old days go");
        let day = &s.days()[&200];
        assert_eq!((day.sites["a.test"], day.hours[9], day.hours[10], day.focus, day.rounds), ([1500, 500], 1000, 500, 700, 1));
        s.set_limit("a.test", 5).unwrap();
        s.forget().unwrap();
        let s = ScreenTime::open(dir.path()).unwrap();
        assert!(s.days().is_empty() && s.limits().len() == 1);
    }

    #[test]
    fn a_limit_holds_for_all_parts_of_a_site_and_can_be_put_off() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ScreenTime::open(dir.path()).unwrap();
        let page = Url::parse("https://m.a.test/x").unwrap();
        assert!(s.set_limit("https://www.a.test/", 2).unwrap() && !s.set_limit("no site", 2).unwrap());
        s.count(5, 1, "m.a.test", 60_000, false);
        assert_eq!(s.used_up(5, &page), None);
        s.count(5, 1, "a.test", 90_000, false);
        assert_eq!(s.used_up(5, &page), Some(("a.test", 2)));
        assert_eq!((s.used_up(6, &page), s.used_up(5, &Url::parse("https://nota.test/").unwrap())), (None, None));
        s.give_more(5, "a.test", 1).unwrap();
        assert_eq!(s.used_up(5, &page), None);
        s.count(5, 1, "a.test", 90_000, false);
        assert!(s.used_up(5, &page).is_some());
        s.set_limit("a.test", 0).unwrap();
        assert_eq!(s.used_up(5, &page), None);
    }

    #[test]
    fn what_is_for_fun_can_be_changed() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = ScreenTime::open(dir.path()).unwrap();
        assert!(s.is_fun("m.youtube.com") && !s.is_fun("work.test") && !s.is_fun("notyoutube.com"));
        s.set_fun("m.youtube.com", false).unwrap();
        assert!(!s.is_fun("m.youtube.com") && s.is_fun("youtube.com"));
        s.set_in_focus("youtube.com", false, true).unwrap();
        s.set_in_focus("youtube.com", true, true).unwrap();
        assert!(s.closed().is_empty() && s.always_open() == ["youtube.com"]);
    }
}
