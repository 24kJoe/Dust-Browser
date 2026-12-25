//! What the browser remembers, kept as small files on this computer.

use crate::{address::display_host, groups::Group, json_file, look::short, words::Language};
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
        self.clear_since(0)
    }

    /// Forgets the visits from this time on, in seconds since 1970.
    pub fn clear_since(&mut self, since: u64) -> io::Result<()> {
        self.items.retain(|p| p.at < since);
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
    live_search: bool,
    /// The engine for private windows. Empty when it is the same one.
    private_prefix: String,
    tracking: Tracking,
    /// Where files go. Empty for the Downloads folder of Windows.
    download_folder: String,
    ask_download: bool,
    /// How many minutes a tab is out of sight before it sleeps.
    sleep_after: u32,
    notice_sound: bool,
    /// In the upper corner of the screen, and not the lower one.
    notice_top: bool,
    /// Whether what they say is shown, or only from whom they are.
    notice_text: bool,
    /// How large pages are at first, in percent.
    zoom: u32,
    focus_minutes: u32,
    focus_stay: bool,
    focus_hush: bool,
    block_ads: bool,
    /// Sites that may show everything.
    ads_on: Vec<String>,
    /// Whether what is typed into forms is offered again, from the engine's own list. The older `autofill` was on for everybody.
    form_fill: bool,
    /// Nothing means the language of Windows.
    language: Option<Language>,
}

/// How much the engine keeps from sites that follow people around.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tracking {
    Off,
    Basic,
    #[default]
    Balanced,
    Strict,
}

/// One setting with its new value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Tracking(Tracking),
    AskDownload(bool),
    SleepAfter(u32),
    NoticeSound(bool),
    NoticeTop(bool),
    NoticeText(bool),
    Zoom(u32),
    FocusMinutes(u32),
    FocusStay(bool),
    FocusHush(bool),
    BlockAds(bool),
    /// Nothing means the language of Windows.
    Language(Option<Language>),
}

impl Default for Settings {
    fn default() -> Self {
        Self { search_prefix: DEFAULT_SEARCH.into(), theme: Theme::System, restore_tabs: true, show_frequent: true, sleep_tabs: true, save_passwords: true, live_search: true, private_prefix: String::new(),
            tracking: Tracking::Balanced, download_folder: String::new(), ask_download: false, sleep_after: 5, notice_sound: true, notice_top: false, notice_text: true, zoom: 100, focus_minutes: 25, focus_stay: false, focus_hush: false,
            block_ads: true, ads_on: Vec::new(), form_fill: false, language: None }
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

    pub fn choose(&mut self, choice: Choice) -> io::Result<()> {
        let d = &mut self.data;
        match choice {
            Choice::Tracking(v) => d.tracking = v,
            Choice::AskDownload(v) => d.ask_download = v,
            Choice::SleepAfter(v) => d.sleep_after = v,
            Choice::NoticeSound(v) => d.notice_sound = v,
            Choice::NoticeTop(v) => d.notice_top = v,
            Choice::NoticeText(v) => d.notice_text = v,
            Choice::Zoom(v) => d.zoom = v,
            Choice::FocusMinutes(v) => d.focus_minutes = v,
            Choice::FocusStay(v) => d.focus_stay = v,
            Choice::FocusHush(v) => d.focus_hush = v,
            Choice::BlockAds(v) => d.block_ads = v,
            Choice::Language(v) => d.language = v,
        }
        json_file::save(&self.path, &self.data)
    }

    pub fn tracking(&self) -> Tracking {
        self.data.tracking
    }

    pub fn ask_download(&self) -> bool {
        self.data.ask_download
    }

    pub fn notice_sound(&self) -> bool {
        self.data.notice_sound
    }

    pub fn notice_top(&self) -> bool {
        self.data.notice_top
    }

    pub fn notice_text(&self) -> bool {
        self.data.notice_text
    }

    pub fn sleep_after(&self) -> u32 {
        self.data.sleep_after.clamp(1, 24 * 60)
    }

    pub fn zoom(&self) -> u32 {
        self.data.zoom.clamp(50, 300)
    }

    pub fn focus_minutes(&self) -> u32 {
        self.data.focus_minutes.min(crate::focus::LONGEST)
    }

    pub fn focus_stay(&self) -> bool {
        self.data.focus_stay
    }

    /// Whether the other tabs are silent meanwhile.
    pub fn focus_hush(&self) -> bool {
        self.data.focus_hush
    }

    pub fn block_ads(&self) -> bool {
        self.data.block_ads
    }

    pub fn ads_on(&self) -> &[String] {
        &self.data.ads_on
    }

    /// Lets a site show everything, or no longer.
    pub fn set_ads_on(&mut self, host: &str, on: bool) -> io::Result<()> {
        let host = host.strip_prefix("www.").unwrap_or(host);
        self.data.ads_on.retain(|h| h != host);
        if on && !host.is_empty() {
            self.data.ads_on.push(host.into());
        }
        json_file::save(&self.path, &self.data)
    }

    pub fn download_folder(&self) -> Option<&Path> {
        Some(Path::new(&self.data.download_folder)).filter(|p| p.is_absolute())
    }

    pub fn set_download_folder(&mut self, folder: Option<&Path>) -> io::Result<()> {
        self.data.download_folder = folder.map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        json_file::save(&self.path, &self.data)
    }

    /// Everything as it was in the beginning.
    pub fn reset(&mut self) -> io::Result<()> {
        self.data = Settings::default();
        json_file::save(&self.path, &self.data)
    }

    pub fn search_prefix(&self) -> &str {
        let prefix = &self.data.search_prefix;
        if Url::parse(prefix).is_ok_and(|u| u.scheme() == "https") { prefix } else { DEFAULT_SEARCH }
    }

    pub fn language(&self) -> Option<Language> {
        self.data.language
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
        self.data.form_fill
    }

    pub fn set_autofill(&mut self, value: bool) -> io::Result<()> {
        self.data.form_fill = value;
        json_file::save(&self.path, &self.data)
    }

    pub fn private_prefix(&self) -> Option<&str> {
        Some(self.data.private_prefix.as_str()).filter(|p| Url::parse(p).is_ok_and(|u| u.scheme() == "https"))
    }

    pub fn set_private_prefix(&mut self, value: Option<&str>) -> io::Result<()> {
        self.data.private_prefix = value.unwrap_or_default().into();
        json_file::save(&self.path, &self.data)
    }

    /// Whether the search engine is asked for ideas while someone types.
    pub fn live_search(&self) -> bool {
        self.data.live_search
    }

    pub fn set_live_search(&mut self, value: bool) -> io::Result<()> {
        self.data.live_search = value;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub name: String,
    pub url: String,
}

/// The sites someone put on the homepage by hand, in their own order.
pub struct SitesStore {
    path: PathBuf,
    items: Vec<Site>,
}

pub const SITES_LIMIT: usize = 24;

impl SitesStore {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("sites.json");
        let mut items: Vec<Site> = json_file::load(&path)?;
        items.retain(|s| Url::parse(&s.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https")));
        items.truncate(SITES_LIMIT);
        Ok(Self { items, path })
    }

    pub fn all(&self) -> &[Site] {
        &self.items
    }

    /// Adds a site, or changes the one that had the address `old`. The reason is one the person can read.
    pub fn put(&mut self, old: Option<&str>, name: &str, url: &Url) -> Result<io::Result<()>, &'static str> {
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err("Enter the address of a website, like example.com.");
        }
        let at = old.and_then(|old| self.items.iter().position(|s| s.url == old));
        if self.items.iter().enumerate().any(|(i, s)| s.url == url.as_str() && Some(i) != at) {
            return Err("This address is already on your homepage.");
        }
        let name = short(name, 60);
        let host = display_host(url);
        let site = Site { name: if name.is_empty() { host.strip_prefix("www.").unwrap_or(&host).to_owned() } else { name }, url: url.to_string() };
        match at {
            Some(at) => self.items[at] = site,
            None if self.items.len() >= SITES_LIMIT => return Err("Your homepage is full. Remove a site first."),
            None => self.items.push(site),
        }
        Ok(json_file::save(&self.path, &self.items))
    }

    pub fn remove(&mut self, url: &str) -> io::Result<()> {
        self.items.retain(|s| s.url != url);
        json_file::save(&self.path, &self.items)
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
