//! What the browser remembers, kept as small files on this computer.

use crate::{address::display_host, groups::Group, json_file, look::short};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, HashMap}, io, path::{Path, PathBuf}};
use url::Url;

pub const DEFAULT_SEARCH: &str = "https://www.google.com/search?q=";
const HISTORY_LIMIT: usize = 10_000;
const ICON_LIMIT: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageEntry {
    pub url: String,
    pub title: String,
    /// Seconds since 1970.
    pub at: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub urls: Vec<String>,
    pub active: usize,
    /// How many tabs at the start are pinned.
    #[serde(default)]
    pub pinned: usize,
    #[serde(default)]
    pub groups: Vec<Group>,
    /// For each address, its place in the list of groups.
    #[serde(default)]
    pub grouped: Vec<Option<usize>>,
}

fn matching<'a>(items: &'a [PageEntry], text: &str) -> Vec<&'a PageEntry> {
    let text = text.to_lowercase();
    items.iter().filter(|p| p.title.to_lowercase().contains(&text) || p.url.to_lowercase().contains(&text)).collect()
}

pub struct HistoryStore {
    path: PathBuf,
    items: Vec<PageEntry>,
}

impl HistoryStore {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("history.json");
        Ok(Self { items: json_file::load(&path)?, path })
    }

    pub fn add(&mut self, entry: PageEntry) -> io::Result<()> {
        self.items.insert(0, entry);
        self.items.truncate(HISTORY_LIMIT);
        json_file::save(&self.path, &self.items)
    }

    pub fn all(&self) -> impl Iterator<Item = &PageEntry> {
        self.items.iter()
    }

    pub fn newest(&self) -> Option<&PageEntry> {
        self.items.first()
    }

    pub fn search(&self, text: &str) -> Vec<&PageEntry> {
        matching(&self.items, text)
    }

    /// Sites visited at least twice, most visited first. Each opens its front page, so no private address is shown.
    pub fn frequent(&self, limit: usize, except: &[String]) -> Vec<PageEntry> {
        let mut sites: HashMap<String, (usize, Url)> = HashMap::new();
        for url in self.items.iter().filter_map(|p| Url::parse(&p.url).ok()) {
            let Some(host) = url.host_str().map(str::to_owned) else { continue };
            if !except.contains(&host) {
                sites.entry(host).or_insert((0, url)).0 += 1;
            }
        }
        let mut sites: Vec<_> = sites.into_values().filter(|(visits, _)| *visits > 1).collect();
        sites.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.host_str().cmp(&y.host_str())));
        sites.truncate(limit);
        sites.into_iter().filter_map(|(_, url)| {
            let name = display_host(&url);
            Some(PageEntry { title: name.strip_prefix("www.").unwrap_or(&name).to_owned(), url: url.join("/").ok()?.into(), at: 0 })
        }).collect()
    }

    pub fn remove(&mut self, entry: &PageEntry) -> io::Result<()> {
        self.items.retain(|p| p != entry);
        json_file::save(&self.path, &self.items)
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.items.clear();
        json_file::save(&self.path, &self.items)
    }
}

pub struct FavoritesStore {
    path: PathBuf,
    items: Vec<PageEntry>,
}

impl FavoritesStore {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("favorites.json");
        Ok(Self { items: json_file::load(&path)?, path })
    }

    pub fn search(&self, text: &str) -> Vec<&PageEntry> {
        matching(&self.items, text)
    }

    pub fn contains(&self, url: &str) -> bool {
        self.items.iter().any(|p| p.url == url)
    }

    pub fn toggle(&mut self, entry: PageEntry) -> io::Result<()> {
        if self.contains(&entry.url) {
            self.items.retain(|p| p.url != entry.url);
        } else {
            self.items.push(entry);
        }
        json_file::save(&self.path, &self.items)
    }
}

impl FavoritesStore {
    pub fn rename(&mut self, url: &str, title: &str) -> io::Result<()> {
        let title = short(title, 200);
        match self.items.iter_mut().find(|p| p.url == url) {
            Some(p) if !title.is_empty() => p.title = title,
            _ => return Ok(()),
        }
        json_file::save(&self.path, &self.items)
    }
}

/// Small pictures of sites, by host, for the homepage.
pub struct IconStore {
    path: PathBuf,
    items: BTreeMap<String, String>,
}

impl IconStore {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("icons.json");
        Ok(Self { items: json_file::load(&path)?, path })
    }

    pub fn get(&self, host: &str) -> Option<&str> {
        self.items.get(host).map(String::as_str)
    }

    pub fn set(&mut self, host: &str, icon: &str) -> io::Result<()> {
        if self.get(host) == Some(icon) {
            return Ok(());
        }
        self.items.insert(host.into(), icon.into());
        if self.items.len() > ICON_LIMIT && let Some(other) = self.items.keys().find(|h| *h != host).cloned() {
            self.items.remove(&other);
        }
        json_file::save(&self.path, &self.items)
    }

    /// Used when history is cleared, so the icons do not tell where someone has been.
    pub fn keep_only(&mut self, hosts: &[String]) -> io::Result<()> {
        self.items.retain(|host, _| hosts.contains(host));
        json_file::save(&self.path, &self.items)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    search_prefix: String,
    theme: Theme,
    restore_tabs: bool,
    show_frequent: bool,
    sleep_tabs: bool,
    save_passwords: bool,
    autofill: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { search_prefix: DEFAULT_SEARCH.into(), theme: Theme::System, restore_tabs: true, show_frequent: true, sleep_tabs: true, save_passwords: true, autofill: true }
    }
}

pub struct SettingsStore {
    path: PathBuf,
    data: Settings,
}

impl SettingsStore {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("settings.json");
        Ok(Self { data: json_file::load(&path)?, path })
    }

    pub fn search_prefix(&self) -> &str {
        let prefix = &self.data.search_prefix;
        if Url::parse(prefix).is_ok_and(|u| u.scheme() == "https") { prefix } else { DEFAULT_SEARCH }
    }

    pub fn theme(&self) -> Theme {
        self.data.theme
    }

    pub fn restore_tabs(&self) -> bool {
        self.data.restore_tabs
    }

    pub fn show_frequent(&self) -> bool {
        self.data.show_frequent
    }

    pub fn sleep_tabs(&self) -> bool {
        self.data.sleep_tabs
    }

    pub fn save_passwords(&self) -> bool {
        self.data.save_passwords
    }

    pub fn set_save_passwords(&mut self, value: bool) -> io::Result<()> {
        self.data.save_passwords = value;
        json_file::save(&self.path, &self.data)
    }

    /// Whether names and addresses typed into forms are offered again.
    pub fn autofill(&self) -> bool {
        self.data.autofill
    }

    pub fn set_autofill(&mut self, value: bool) -> io::Result<()> {
        self.data.autofill = value;
        json_file::save(&self.path, &self.data)
    }

    pub fn set_sleep_tabs(&mut self, value: bool) -> io::Result<()> {
        self.data.sleep_tabs = value;
        json_file::save(&self.path, &self.data)
    }

    pub fn set_show_frequent(&mut self, value: bool) -> io::Result<()> {
        self.data.show_frequent = value;
        json_file::save(&self.path, &self.data)
    }

    pub fn set_search_prefix(&mut self, value: &str) -> io::Result<()> {
        self.data.search_prefix = value.into();
        json_file::save(&self.path, &self.data)
    }

    pub fn set_theme(&mut self, value: Theme) -> io::Result<()> {
        self.data.theme = value;
        json_file::save(&self.path, &self.data)
    }

    pub fn set_restore_tabs(&mut self, value: bool) -> io::Result<()> {
        self.data.restore_tabs = value;
        json_file::save(&self.path, &self.data)
    }
}

pub struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    pub fn open(dir: &Path) -> Self {
        Self { path: dir.join("session.json") }
    }

    pub fn save(&self, session: &Session) -> io::Result<()> {
        json_file::save(&self.path, session)
    }

    pub fn load(&self) -> io::Result<Session> {
        let mut session: Session = json_file::load(&self.path)?;
        session.active = session.active.min(session.urls.len().saturating_sub(1));
        session.pinned = session.pinned.min(session.urls.len());
        session.grouped.resize(session.urls.len(), None);
        let groups = session.groups.len();
        session.grouped.iter_mut().for_each(|g| *g = g.filter(|g| *g < groups));
        Ok(session)
    }
}
