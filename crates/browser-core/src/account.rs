//! The account at Dust's website: what is kept there of a profile, when it is sent or fetched, and when Dust offers something.
//! Passwords, history and open tabs are never part of it.

use crate::{json_file, stores::{PageEntry, Site}};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{io, path::{Path, PathBuf}};

const DAY: u64 = 24 * 60 * 60;
/// The website takes 3 MB. A larger background stays on this computer.
const PICTURE: usize = 2_200_000;
const ALL: usize = 2_900_000;
/// Settings about this computer, which would be wrong on another one.
const HERE_ONLY: [&str; 9] = ["download_folder", "hard_films", "pace", "default_after", "power", "graphics", "light_films", "stay_ready", "films"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Whose account it is, as the website told.
    pub name: String,
    pub email: String,
    /// Whether the settings are kept there.
    pub keeps: bool,
    /// The copy there that this profile knows, and what was here then.
    pub revision: u32,
    pub mark: String,
    pub saved_at: u64,
    /// The one free question without an account was asked.
    pub tried: bool,
    /// When this profile was first used with these offers, and what was offered since.
    pub since: u64,
    pub account_at: u64,
    pub account_times: u32,
    pub account_never: bool,
    pub rate_at: u64,
    pub rated: bool,
    pub rate_never: bool,
    /// The few questions at the very beginning: 1 while they are still to come, 2 afterwards.
    pub welcome: u8,
}

pub struct Account {
    path: PathBuf,
    pub kept: Kept,
}

/// What to do after the website told which copy it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Nothing,
    Send,
    /// Another computer changed something, and nothing changed here.
    Take,
    /// Both changed. What was chosen here stays, and the bookmarks of both are kept.
    Join,
    /// There are settings from before, and this profile has never seen them: the person decides.
    Ask,
    /// The copy was deleted on the website, so it isn't made again without being asked.
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Offer {
    Account,
    Rate,
}

impl Account {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("account.json");
        Ok(Self { kept: json_file::load(&path)?, path })
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Kept)) -> io::Result<()> {
        let before = self.kept.clone();
        change(&mut self.kept);
        if self.kept == before { Ok(()) } else { json_file::save(&self.path, &self.kept) }
    }
}

impl Kept {
    pub fn next(&self, there: u32, mark: &str) -> Next {
        match (there, self.revision) {
            (0, 0) => Next::Send,
            (0, _) => Next::Stop,
            (_, 0) => Next::Ask,
            (a, b) if a == b => if self.mark == mark { Next::Nothing } else { Next::Send },
            _ => if self.mark == mark { Next::Take } else { Next::Join },
        }
    }

    /// Something to offer now, or nothing. Never in the first days, never two within three days, and "never" is never.
    pub fn offer(&self, now: u64, connected: bool) -> Option<Offer> {
        let after = |at: u64, days: u64| now >= at.saturating_add(days * DAY);
        if self.since == 0 || !after(self.account_at.max(self.rate_at), 3) {
            return None;
        }
        if !connected && !self.account_never && after(self.since, 3) && after(self.account_at, if self.account_times < 4 { 14 } else { 45 }) {
            return Some(Offer::Account);
        }
        (!self.rate_never && after(self.since, 7) && after(self.rate_at, if self.rated { 365 } else { 120 })).then_some(Offer::Rate)
    }
}

/// Everything of a profile that goes to its account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Copy {
    pub settings: Map<String, Value>,
    pub look: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    pub bookmarks: Vec<PageEntry>,
    pub sites: Vec<Site>,
    pub shortcuts: Value,
    pub skills: Value,
}

fn object(value: Value) -> Map<String, Value> {
    match value { Value::Object(map) => map, _ => Map::new() }
}

impl Copy {
    pub fn new(settings: Value, look: Value, bookmarks: Vec<PageEntry>, sites: Vec<Site>, shortcuts: Value, skills: Value) -> Self {
        let (mut settings, mut look) = (object(settings), object(look));
        HERE_ONLY.iter().for_each(|name| { settings.remove(*name); });
        // Buttons of extensions belong to this computer.
        if let Some(Value::Array(buttons)) = look.get_mut("buttons") {
            buttons.retain(|b| !b.as_str().is_some_and(|b| b.starts_with("ext:")));
        }
        Self { settings, look, picture: None, bookmarks, sites, shortcuts, skills }
    }

    /// Reads a copy part by part, so that one thing this version doesn't know never costs the others. None if there is no copy at all.
    pub fn read(mut copy: Value) -> Option<Self> {
        fn each<T: serde::de::DeserializeOwned>(list: Value) -> Vec<T> {
            match list { Value::Array(all) => all.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(), _ => Vec::new() }
        }
        copy.is_object().then(|| Self {
            settings: object(copy["settings"].take()),
            look: object(copy["look"].take()),
            picture: copy["picture"].as_str().map(str::to_owned),
            bookmarks: each(copy["bookmarks"].take()),
            sites: each(copy["sites"].take()),
            shortcuts: copy["shortcuts"].take(),
            skills: copy["skills"].take(),
        })
    }

    /// Changes whenever something in it does. The picture counts by the name that the look has for it.
    pub fn mark(&self) -> String {
        let text = serde_json::to_vec(&Self { picture: None, ..self.clone() }).unwrap_or_default();
        format!("{:016x}", text.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)))
    }

    /// What is sent. Whatever makes it too large is left out, the least missed first. None if even that isn't enough.
    pub fn letter(mut self, picture: Option<String>, seen: u32) -> Option<String> {
        self.picture = picture.filter(|p| p.len() <= PICTURE);
        // The website refuses the whole letter for one of these.
        self.bookmarks.retain(|b| b.url.len() <= 4000);
        self.bookmarks.truncate(20_000);
        for text in self.bookmarks.iter_mut().flat_map(|b| [&mut b.title, &mut b.folder]).filter(|t| t.len() > 1000) {
            *text = text.chars().take(300).collect();
        }
        for step in 0..3 {
            let text = json!({ "seen": seen, "data": self }).to_string();
            if text.len() <= ALL {
                return Some(text);
            }
            match step {
                0 => self.picture = None,
                1 => self.sites.iter_mut().for_each(|s| s.picture.clear()),
                _ => {}
            }
        }
        None
    }

    /// The values of a store with those of the copy in their place. Whatever the store no longer understands leaves it as it is.
    pub fn over<T: Serialize + serde::de::DeserializeOwned>(now: &T, theirs: &Map<String, Value>, leave: &[&str]) -> Option<T> {
        let mut all = object(serde_json::to_value(now).ok()?);
        for (name, value) in theirs {
            if all.contains_key(name) && !HERE_ONLY.contains(&name.as_str()) && !leave.contains(&name.as_str()) {
                // One value that this version doesn't know must not cost the others.
                let before = all.insert(name.clone(), value.clone());
                if serde_json::from_value::<T>(Value::Object(all.clone())).is_err() && let Some(before) = before {
                    all.insert(name.clone(), before);
                }
            }
        }
        serde_json::from_value(Value::Object(all)).ok()
    }
}

/// Whether this is a page of the same website, and nothing that could lead to another one.
pub fn is_page(path: &str) -> bool {
    path.len() <= 200 && path.starts_with('/') && !path.starts_with("//") && !path.contains("sign-in") && !path.starts_with("/api/") && path.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-'))
}

/// The key that the website gives out.
pub fn is_key(key: &str) -> bool {
    key.strip_prefix("dust_").is_some_and(|k| k.len() == 43 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}
