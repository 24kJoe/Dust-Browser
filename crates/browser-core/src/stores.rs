//! What the browser remembers, kept as small files on this computer.

use crate::split::Split;
use crate::{address::display_host, bring, groups::Group, json_file, look::short, pace::{Motion, Pace}, words::Language};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::{BTreeMap, HashMap, HashSet}, io, path::{Path, PathBuf}};
use url::Url;

pub const DEFAULT_SEARCH: &str = "https://www.google.com/search?q=";
const HISTORY_LIMIT: usize = 10_000;
const ICON_LIMIT: usize = 400;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageEntry {
    pub url: String,
    pub title: String,
    /// Seconds since 1970.
    pub at: u64,
    /// The folder of a bookmark that came from another browser, with those around it. Empty for all others.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    /// Tabs that are beside each other, as places in the list of addresses.
    #[serde(default)]
    pub splits: Vec<Split>,
}

fn matching<'a>(items: &'a [PageEntry], text: &str) -> Vec<&'a PageEntry> {
    let text = text.to_lowercase();
    items.iter().filter(|p| p.title.to_lowercase().contains(&text) || p.url.to_lowercase().contains(&text) || p.folder.to_lowercase().contains(&text)).collect()
}

pub struct HistoryStore {
    path: PathBuf,
    items: Vec<PageEntry>,
    /// How often each site was visited, and its newest page. Every new tab asks for it, so it is only counted once.
    sites: RefCell<Option<HashMap<String, (usize, Url)>>>,
}

impl HistoryStore {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("history.json");
        Ok(Self { items: json_file::load(&path)?, path, sites: RefCell::default() })
    }

    pub fn add(&mut self, entry: PageEntry) -> io::Result<()> {
        let gone = if self.items.len() >= HISTORY_LIMIT { self.items.split_off(HISTORY_LIMIT - 1) } else { Vec::new() };
        if let Some(sites) = self.sites.get_mut() {
            for host in gone.iter().filter_map(|p| Some(Url::parse(&p.url).ok()?.host_str()?.to_owned())) {
                if let Some((visits, _)) = sites.get_mut(&host) {
                    *visits -= 1;
                    if *visits == 0 {
                        sites.remove(&host);
                    }
                }
            }
            if let Ok(url) = Url::parse(&entry.url) && let Some(host) = url.host_str().map(str::to_owned) {
                let visits = sites.get(&host).map_or(0, |(visits, _)| *visits);
                sites.insert(host, (visits + 1, url));
            }
        }
        self.items.insert(0, entry);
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
        let mut counted = self.sites.borrow_mut();
        let sites = counted.get_or_insert_with(|| {
            let mut sites: HashMap<String, (usize, Url)> = HashMap::new();
            for url in self.items.iter().filter_map(|p| Url::parse(&p.url).ok()) {
                let Some(host) = url.host_str().map(str::to_owned) else { continue };
                sites.entry(host).or_insert((0, url)).0 += 1;
            }
            sites
        });
        let except: HashSet<&str> = except.iter().map(String::as_str).collect();
        let mut sites: Vec<_> = sites.iter().filter(|(host, (visits, _))| *visits > 1 && !except.contains(host.as_str())).map(|(_, site)| site).collect();
        sites.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.host_str().cmp(&y.host_str())));
        sites.truncate(limit);
        sites.into_iter().filter_map(|(_, url)| {
            let name = display_host(&url);
            Some(PageEntry { title: name.strip_prefix("www.").unwrap_or(&name).to_owned(), url: url.join("/").ok()?.into(), ..Default::default() })
        }).collect()
    }

    pub fn remove(&mut self, entry: &PageEntry) -> io::Result<()> {
        self.sites.take();
        self.items.retain(|p| p != entry);
        json_file::save(&self.path, &self.items)
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.clear_since(0)
    }

    /// Forgets the visits from this time on, in seconds since 1970.
    pub fn clear_since(&mut self, since: u64) -> io::Result<()> {
        self.sites.take();
        self.items.retain(|p| p.at < since);
        json_file::save(&self.path, &self.items)
    }

    /// Adds visits from another browser in their order of time, and tells which were new. None of Dust's own has to go for them.
    pub fn bring(&mut self, mut new: Vec<PageEntry>) -> io::Result<Vec<u64>> {
        new.sort_by_key(|p| std::cmp::Reverse(p.at));
        let mut new = bring::only_new(self.items.iter(), new, true);
        new.truncate(HISTORY_LIMIT.saturating_sub(self.items.len()));
        let marks = new.iter().map(bring::mark).collect();
        self.sites.take();
        self.items.extend(new);
        self.items.sort_by_key(|p| std::cmp::Reverse(p.at));
        json_file::save(&self.path, &self.items)?;
        Ok(marks)
    }

    pub fn take_back(&mut self, marks: &[u64]) -> io::Result<()> {
        self.sites.take();
        let marks: HashSet<_> = marks.iter().collect();
        self.items.retain(|p| !marks.contains(&bring::mark(p)));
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

    pub fn all(&self) -> &[PageEntry] {
        &self.items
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
    /// Takes the bookmarks of another copy of this profile in place of these.
    pub fn replace(&mut self, items: Vec<PageEntry>) -> io::Result<()> {
        self.items = bring::only_new([].iter(), items, false);
        json_file::save(&self.path, &self.items)
    }

    /// Adds bookmarks from another browser, and tells the addresses that were new.
    pub fn bring(&mut self, new: Vec<PageEntry>) -> io::Result<Vec<String>> {
        let new = bring::only_new(self.items.iter(), new, false);
        let urls = new.iter().map(|p| p.url.clone()).collect();
        self.items.extend(new);
        json_file::save(&self.path, &self.items)?;
        Ok(urls)
    }

    pub fn take_back(&mut self, urls: &[String]) -> io::Result<()> {
        let urls: std::collections::HashSet<_> = urls.iter().collect();
        self.items.retain(|p| !urls.contains(&p.url));
        json_file::save(&self.path, &self.items)
    }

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
        Self::open_as(dir, "icons.json")
    }

    pub fn open_as(dir: &Path, name: &str) -> io::Result<Self> {
        let path = dir.join(name);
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

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    search_prefix: String,
    theme: Theme,
    restore_tabs: bool,
    show_frequent: bool,
    sleep_tabs: bool,
    save_passwords: bool,
    /// Windows makes sure who is there before a password is filled in.
    fill_asks: bool,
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
    /// Which sound, by its name in `tunes`. Empty for the one of Windows.
    notice_tune: String,
    /// In the upper corner of the screen, and not the lower one.
    notice_top: bool,
    /// Whether what they say is shown, or only from whom they are.
    notice_text: bool,
    /// Whether Windows shows them and keeps them in its notification centre.
    notice_windows: bool,
    /// How large pages are at first, in percent.
    zoom: u32,
    focus_minutes: u32,
    focus_stay: bool,
    focus_hush: bool,
    /// Buttons and bookmarks are put away during a session.
    /// Dust does not suggest itself as the usual browser before this, in seconds since 1970.
    default_after: u64,
    focus_plain: bool,
    /// A card says when a round or a break is over.
    focus_tell: bool,
    /// Rounds of work, and minutes of rest between them.
    focus_rounds: u32,
    focus_rest: u32,
    /// Which calm sound plays. Zero is none.
    focus_sound: u32,
    /// Whether the time on each site is counted.
    count_time: bool,
    block_ads: bool,
    /// Two also closes windows that are in doubt. Zero left trackers alone in earlier versions, which `tracking` decides now.
    ads_level: u32,
    /// Goes past pages that only stand between a link and where it leads.
    skip_between: bool,
    /// The switch of earlier versions. When it was on, `films` takes it over.
    #[serde(skip_serializing)]
    light_films: bool,
    films: Films,
    /// Whether pages glide when they are scrolled. The engine hears of it when it starts.
    smooth_scroll: bool,
    /// The letters of all websites. Empty when each keeps its own.
    site_font: String,
    search_ai: SearchAi,
    /// Tells every site not to sell or share what it learns (Global Privacy Control).
    ask_privacy: bool,
    /// Whether sites inside other sites get no cookies. The engine hears of this and the next one when it starts.
    foreign_cookies: bool,
    graphics: bool,
    /// Darkens sites that have no dark look, while Dust is dark.
    dark_sites: bool,
    on_close: Sweep,
    /// The formats that this computer's graphics card leaves to the processor, as the engine said last.
    hard_films: Vec<String>,
    stay_ready: bool,
    power: Power,
    /// What was seen of how well this computer draws.
    pace: Pace,
    /// Sites that may show everything.
    ads_on: Vec<String>,
    /// Whether what is typed into forms is offered again, from the engine's own list. The older `autofill` was on for everybody.
    form_fill: bool,
    /// Nothing means the language of Windows.
    language: Option<Language>,
}

/// How much Dust asks of the computer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Power {
    /// Little on a weak computer or while the battery is saved, and otherwise all it needs.
    #[default]
    Fitting,
    Light,
    Full,
    /// For the oldest computers: plain surfaces, no movement, and sites that are asked for less of it.
    Bare,
}

/// What Google shows of its own AI. Other engines have no such choice in their addresses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchAi {
    /// As Google does it.
    #[default]
    Usual,
    /// Only links, without written answers.
    Links,
    /// Its AI Mode at once.
    Mode,
}

const SEARCH_LINKS: &str = "https://www.google.com/search?udm=14&q=";
const SEARCH_MODE: &str = "https://www.google.com/search?udm=50&q=";

/// Which formats YouTube hears of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Films {
    /// Those that the graphics card plays by itself.
    #[default]
    Fitting,
    /// Only the one that nearly every card plays.
    Light,
    All,
}

/// The formats that may be left out. Every computer plays H.264.
pub const HARD_FILMS: [&str; 2] = ["vp9", "av1"];

/// How much is kept from those who follow people from site to site. Dust does this with its own lists: the engine's layer for it
/// now and then held a start up for five seconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tracking {
    Off,
    /// Known trackers of other sites.
    Basic,
    /// Also those that a site uses itself.
    #[default]
    Balanced,
    /// Also those that the lists let through so that a site works.
    Strict,
}

/// What goes when the last window is closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sweep {
    pub history: bool,
    pub cookies: bool,
    pub cache: bool,
}

impl Sweep {
    pub fn any(self) -> bool {
        self.history || self.cookies || self.cache
    }
}

/// One setting with its new value.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    SmoothScroll(bool),
    SiteFont(String),
    SearchAi(SearchAi),
    AskPrivacy(bool),
    ForeignCookies(bool),
    Graphics(bool),
    DarkSites(bool),
    OnClose(Sweep),
    Tracking(Tracking),
    AskDownload(bool),
    SleepAfter(u32),
    NoticeSound(bool),
    NoticeTune(String),
    NoticeTop(bool),
    NoticeText(bool),
    NoticeWindows(bool),
    Zoom(u32),
    FocusMinutes(u32),
    FocusStay(bool),
    FocusHush(bool),
    FocusPlain(bool),
    FocusTell(bool),
    DefaultAfter(u64),
    FocusRounds(u32),
    FocusRest(u32),
    FocusSound(u32),
    CountTime(bool),
    BlockAds(bool),
    AdsLevel(u32),
    SkipBetween(bool),
    Films(Films),
    StayReady(bool),
    Power(Power),
    /// Nothing means the language of Windows.
    Language(Option<Language>),
}

impl Default for Settings {
    fn default() -> Self {
        Self { search_prefix: DEFAULT_SEARCH.into(), theme: Theme::System, restore_tabs: true, show_frequent: false, sleep_tabs: true, save_passwords: true, fill_asks: false, live_search: true, private_prefix: String::new(),
            tracking: Tracking::Balanced, download_folder: String::new(), ask_download: false, sleep_after: 5, notice_sound: true, notice_tune: String::new(), notice_top: false, notice_text: true, notice_windows: true, zoom: 100, focus_minutes: 25, focus_stay: false, focus_hush: false,
            default_after: 0, focus_plain: true, focus_tell: true, focus_rounds: 1, focus_rest: 5, focus_sound: 0, count_time: true,
            block_ads: true, ads_level: 1, skip_between: true, light_films: false, films: Films::Fitting, smooth_scroll: true, site_font: String::new(), search_ai: SearchAi::Usual, ask_privacy: true, foreign_cookies: true, graphics: true, dark_sites: false, on_close: Sweep::default(), hard_films: Vec::new(), stay_ready: true, power: Power::Fitting, pace: Pace::default(), ads_on: Vec::new(), form_fill: false, language: None }
    }
}

/// Whether someone has been browsing with this folder already.
pub(crate) fn was_used(dir: &Path) -> bool {
    dir.join("history.json").exists() || dir.join("session.json").exists()
}

pub struct SettingsStore {
    path: PathBuf,
    data: Settings,
}

impl SettingsStore {
    /// Everything in it, for the copy that an account keeps.
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::to_value(&self.data).unwrap_or_default()
    }

    pub fn take_copy(&mut self, theirs: &serde_json::Map<String, serde_json::Value>) -> io::Result<()> {
        if let Some(data) = crate::account::Copy::over(&self.data, theirs, &[]) {
            self.data = data;
        }
        json_file::save(&self.path, &self.data)
    }

    /// Imports a small allowlist, preserving non-default choices already made in Dust.
    pub fn bring_preferences(&mut self, incoming: &crate::migration::Preferences) -> io::Result<(Vec<crate::migration::Change>, usize)> {
        use serde_json::{Value, json};
        let mut wanted = Vec::<(&str, Value)>::new();
        if let Some(theme) = incoming.theme.as_deref().and_then(|v| match v { "system" => Some(Theme::System), "light" => Some(Theme::Light), "dark" => Some(Theme::Dark), _ => None }) { wanted.push(("theme", json!(theme))); }
        if let Some(search) = incoming.search.as_ref().filter(|s| [DEFAULT_SEARCH, "https://www.bing.com/search?q=", "https://duckduckgo.com/?q=", "https://search.brave.com/search?q="].contains(&s.as_str())) { wanted.push(("search_prefix", json!(search))); }
        if let Some(restore) = incoming.restore_tabs { wanted.push(("restore_tabs", json!(restore))); }
        if let Some(zoom) = incoming.zoom.filter(|v| (50..=300).contains(v)) { wanted.push(("zoom", json!(zoom))); }
        let mut current = serde_json::to_value(&self.data)?;
        let defaults = serde_json::to_value(Settings::default())?;
        let (mut changes, mut skipped) = (Vec::new(), 0);
        for (key, value) in wanted {
            if current[key] != defaults[key] || current[key] == value { skipped += 1; continue }
            changes.push(crate::migration::Change { key: key.into(), before: current[key].clone(), after: value.clone() });
            current[key] = value;
        }
        if !changes.is_empty() { self.data = serde_json::from_value(current)?; json_file::save(&self.path, &self.data)?; }
        Ok((changes, skipped))
    }

    pub fn undo_preferences(&mut self, changes: &[crate::migration::Change]) -> io::Result<()> {
        let mut current = serde_json::to_value(&self.data)?;
        for change in changes {
            if ["theme", "search_prefix", "restore_tabs", "zoom"].contains(&change.key.as_str()) && current[&change.key] == change.after { current[&change.key] = change.before.clone(); }
        }
        self.data = serde_json::from_value(current)?;
        json_file::save(&self.path, &self.data)
    }

    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("settings.json");
        let mut data: Settings = json_file::load(&path)?;
        if std::mem::take(&mut data.light_films) {
            data.films = Films::Light;
        }
        if data.ads_level == 0 {
            data.ads_level = 1;
            data.tracking = if data.tracking == Tracking::Off { Tracking::Off } else { Tracking::Basic };
        }
        if !path.exists() {
            // Whoever used Dust before, and never changed a setting, keeps the homepage as it was.
            data.show_frequent = was_used(dir);
            json_file::save(&path, &data)?;
        }
        Ok(Self { data, path })
    }

    pub fn choose(&mut self, choice: Choice) -> io::Result<()> {
        let d = &mut self.data;
        match choice {
            Choice::Tracking(v) => d.tracking = v,
            Choice::AskDownload(v) => d.ask_download = v,
            Choice::SleepAfter(v) => d.sleep_after = v,
            Choice::NoticeSound(v) => d.notice_sound = v,
            Choice::NoticeTune(v) => d.notice_tune = crate::tunes::known(&v).unwrap_or_default().to_owned(),
            Choice::NoticeTop(v) => d.notice_top = v,
            Choice::NoticeText(v) => d.notice_text = v,
            Choice::NoticeWindows(v) => d.notice_windows = v,
            Choice::Zoom(v) => d.zoom = v,
            Choice::FocusMinutes(v) => d.focus_minutes = v,
            Choice::FocusStay(v) => d.focus_stay = v,
            Choice::FocusHush(v) => d.focus_hush = v,
            Choice::FocusPlain(v) => d.focus_plain = v,
            Choice::FocusTell(v) => d.focus_tell = v,
            Choice::DefaultAfter(v) => d.default_after = v,
            Choice::FocusRounds(v) => d.focus_rounds = v,
            Choice::FocusRest(v) => d.focus_rest = v,
            Choice::FocusSound(v) => d.focus_sound = v,
            Choice::CountTime(v) => d.count_time = v,
            Choice::BlockAds(v) => d.block_ads = v,
            Choice::AdsLevel(v) => d.ads_level = v,
            Choice::SkipBetween(v) => d.skip_between = v,
            Choice::Films(v) => d.films = v,
            Choice::SmoothScroll(v) => d.smooth_scroll = v,
            Choice::SiteFont(v) => d.site_font = if crate::look::is_font(&v) { v } else { String::new() },
            Choice::SearchAi(v) => d.search_ai = v,
            Choice::AskPrivacy(v) => d.ask_privacy = v,
            Choice::ForeignCookies(v) => d.foreign_cookies = v,
            Choice::Graphics(v) => d.graphics = v,
            Choice::DarkSites(v) => d.dark_sites = v,
            Choice::OnClose(v) => d.on_close = v,
            Choice::StayReady(v) => d.stay_ready = v,
            // Whoever chooses anew also wants it measured anew.
            Choice::Power(v) => (d.power, d.pace) = (v, Pace::default()),
            Choice::Language(v) => d.language = v,
        }
        json_file::save(&self.path, &self.data)
    }

    pub fn tracking(&self) -> Tracking {
        self.data.tracking
    }

    /// Whether what pages load is compared with the lists at all.
    pub fn watches(&self) -> bool {
        self.data.block_ads || self.data.tracking != Tracking::Off
    }

    pub fn ask_download(&self) -> bool {
        self.data.ask_download
    }

    pub fn notice_sound(&self) -> bool {
        self.data.notice_sound
    }

    pub fn notice_tune(&self) -> &str {
        &self.data.notice_tune
    }

    pub fn notice_top(&self) -> bool {
        self.data.notice_top
    }

    pub fn notice_windows(&self) -> bool {
        self.data.notice_windows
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

    pub fn focus_plain(&self) -> bool {
        self.data.focus_plain
    }

    pub fn default_after(&self) -> u64 {
        self.data.default_after
    }

    pub fn focus_tell(&self) -> bool {
        self.data.focus_tell
    }

    pub fn focus_rounds(&self) -> u32 {
        self.data.focus_rounds.clamp(1, crate::focus::ROUNDS)
    }

    pub fn focus_rest(&self) -> u32 {
        self.data.focus_rest.clamp(1, 60)
    }

    pub fn focus_sound(&self) -> u32 {
        self.data.focus_sound.min(3)
    }

    pub fn count_time(&self) -> bool {
        self.data.count_time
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

    pub fn ads_level(&self) -> u32 {
        self.data.ads_level.clamp(1, 2)
    }

    /// Whether Dust stays for a while after its last window, to open at once.
    pub fn stay_ready(&self) -> bool {
        self.data.stay_ready
    }

    pub fn power(&self) -> Power {
        self.data.power
    }

    /// How much to move, where `guess` is what the parts of the computer say.
    pub fn motion(&self, guess: Motion, now: u64) -> Motion {
        match self.data.power {
            Power::Fitting => self.data.pace.motion(guess, now),
            Power::Light => Motion::Less,
            Power::Full => Motion::Full,
            Power::Bare => Motion::Bare,
        }
    }

    /// Hears how one animation came out. True when another motion fits from now on.
    pub fn hear_pace(&mut self, smooth: bool, guess: Motion, now: u64) -> io::Result<bool> {
        if self.data.power != Power::Fitting || !self.data.pace.hear(smooth, guess, now) {
            return Ok(false);
        }
        json_file::save(&self.path, &self.data).map(|()| true)
    }

    pub fn smooth_scroll(&self) -> bool {
        self.data.smooth_scroll
    }

    /// The font that websites are shown in, if they don't keep their own.
    pub fn site_font(&self) -> Option<&str> {
        Some(self.data.site_font.as_str()).filter(|f| crate::look::is_font(f))
    }

    pub fn ask_privacy(&self) -> bool {
        self.data.ask_privacy
    }

    pub fn foreign_cookies(&self) -> bool {
        self.data.foreign_cookies
    }

    pub fn graphics(&self) -> bool {
        self.data.graphics
    }

    pub fn dark_sites(&self) -> bool {
        self.data.dark_sites
    }

    pub fn on_close(&self) -> Sweep {
        self.data.on_close
    }

    pub fn search_ai(&self) -> SearchAi {
        self.data.search_ai
    }

    /// Where a search with this engine goes, by what was chosen about AI in the results.
    pub fn searching<'a>(&self, prefix: &'a str) -> &'a str {
        match self.data.search_ai {
            SearchAi::Links if prefix == DEFAULT_SEARCH => SEARCH_LINKS,
            SearchAi::Mode if prefix == DEFAULT_SEARCH => SEARCH_MODE,
            _ => prefix,
        }
    }

    pub fn films(&self) -> Films {
        self.data.films
    }

    /// Remembers what the graphics card leaves to the processor. True when that is news.
    pub fn set_hard_films(&mut self, hard: &[String]) -> io::Result<bool> {
        let hard: Vec<_> = HARD_FILMS.iter().filter(|f| hard.iter().any(|h| h == *f)).map(|f| (*f).to_owned()).collect();
        if hard == self.data.hard_films {
            return Ok(false);
        }
        self.data.hard_films = hard;
        json_file::save(&self.path, &self.data).map(|()| true)
    }

    /// The formats that YouTube doesn't hear of.
    pub fn films_left_out(&self) -> Vec<String> {
        match self.data.films {
            Films::Fitting => self.data.hard_films.clone(),
            Films::Light => HARD_FILMS.map(str::to_owned).to_vec(),
            Films::All => Vec::new(),
        }
    }

    pub fn skip_between(&self) -> bool {
        self.data.skip_between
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

    /// Takes over what another profile chose: how Dust works, and what the person prefers to see.
    pub fn take_from(&mut self, other: &Self, works: bool, prefers: bool) -> io::Result<()> {
        let (o, d) = (other.data.clone(), &mut self.data);
        if works {
            *d = Settings { theme: d.theme, language: d.language, show_frequent: d.show_frequent, notice_sound: d.notice_sound, notice_tune: d.notice_tune.clone(), notice_top: d.notice_top, notice_text: d.notice_text, notice_windows: d.notice_windows, zoom: d.zoom,
                focus_minutes: d.focus_minutes, focus_stay: d.focus_stay, focus_hush: d.focus_hush, focus_plain: d.focus_plain, focus_tell: d.focus_tell, focus_rounds: d.focus_rounds,
                focus_rest: d.focus_rest, focus_sound: d.focus_sound, count_time: d.count_time, ..o.clone() };
        }
        if prefers {
            *d = Settings { theme: o.theme, language: o.language, show_frequent: o.show_frequent, notice_sound: o.notice_sound, notice_tune: o.notice_tune.clone(), notice_top: o.notice_top, notice_text: o.notice_text, notice_windows: o.notice_windows, zoom: o.zoom,
                focus_minutes: o.focus_minutes, focus_stay: o.focus_stay, focus_hush: o.focus_hush, focus_plain: o.focus_plain, focus_tell: o.focus_tell, focus_rounds: o.focus_rounds,
                focus_rest: o.focus_rest, focus_sound: o.focus_sound, ..d.clone() };
        }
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

    pub fn fill_asks(&self) -> bool {
        self.data.fill_asks
    }

    pub fn set_fill_asks(&mut self, value: bool) -> io::Result<()> {
        self.data.fill_asks = value;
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
    /// A picture the person chose in place of the site's own. Empty when there is none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
}

/// The sites someone put on the homepage by hand, in their own order.
pub struct SitesStore {
    path: PathBuf,
    items: Vec<Site>,
}

pub const SITES_LIMIT: usize = 24;
const PICTURE_LIMIT: usize = 200_000;
/// How a tab that shows the homepage is written in the session.
pub const HOME: &str = "dust:home";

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
        let site = Site { name: if name.is_empty() { host.strip_prefix("www.").unwrap_or(&host).to_owned() } else { name }, url: url.to_string(),
            picture: at.map(|at| self.items[at].picture.clone()).unwrap_or_default() };
        match at {
            Some(at) => self.items[at] = site,
            None if self.items.len() >= SITES_LIMIT => return Err("Your homepage is full. Remove a site first."),
            None => self.items.push(site),
        }
        Ok(json_file::save(&self.path, &self.items))
    }

    /// Gives a site a picture of the person's own, or its own one back.
    pub fn picture(&mut self, url: &str, picture: Option<String>) -> io::Result<bool> {
        let picture = picture.unwrap_or_default();
        if !picture.is_empty() && (picture.len() > PICTURE_LIMIT || !crate::look::is_picture(&picture)) {
            return Ok(false);
        }
        if let Some(site) = self.items.iter_mut().find(|s| s.url == url) {
            site.picture = picture;
        }
        json_file::save(&self.path, &self.items)?;
        Ok(true)
    }

    /// Adds the sites of another profile that are not here yet.
    pub fn take_from(&mut self, other: &Self) -> io::Result<()> {
        for site in &other.items {
            if self.items.len() < SITES_LIMIT && !self.items.iter().any(|s| s.url == site.url) {
                self.items.push(site.clone());
            }
        }
        json_file::save(&self.path, &self.items)
    }

    /// Takes the sites of another copy of this profile in place of these.
    pub fn replace(&mut self, sites: Vec<Site>) -> io::Result<()> {
        self.items.clear();
        for site in sites {
            let picture = Some(site.picture).filter(|p| p.len() <= PICTURE_LIMIT && crate::look::is_picture(p)).unwrap_or_default();
            if self.items.len() < SITES_LIMIT && Url::parse(&site.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                self.items.push(Site { name: short(&site.name, 60), url: site.url, picture });
            }
        }
        json_file::save(&self.path, &self.items)
    }

    /// Puts a site at another place in the row.
    pub fn place(&mut self, url: &str, to: usize) -> io::Result<()> {
        let Some(from) = self.items.iter().position(|s| s.url == url) else { return Ok(()) };
        let moved = self.items.remove(from);
        self.items.insert(to.min(self.items.len()), moved);
        json_file::save(&self.path, &self.items)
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
        let pages = session.urls.len();
        session.splits.retain_mut(|s| s.settle(|t| t < pages));
        let groups = session.groups.len();
        session.grouped.iter_mut().for_each(|g| *g = g.filter(|g| *g < groups));
        Ok(session)
    }
}
