//! What the browser remembers, kept as small files on this computer.

use crate::json_file;
use serde::{Deserialize, Serialize};
use std::{io, path::{Path, PathBuf}};
use url::Url;

pub const DEFAULT_SEARCH: &str = "https://www.google.com/search?q=";
const HISTORY_LIMIT: usize = 10_000;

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

    pub fn newest(&self) -> Option<&PageEntry> {
        self.items.first()
    }

    pub fn search(&self, text: &str) -> Vec<&PageEntry> {
        matching(&self.items, text)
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

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    search_prefix: String,
    theme: Theme,
    restore_tabs: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { search_prefix: DEFAULT_SEARCH.into(), theme: Theme::System, restore_tabs: true }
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
        Ok(session)
    }
}
