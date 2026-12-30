//! All browser state, and what happens for each event.

mod account;
mod assist;
mod brought;
mod carry;
mod features;
mod frame;
mod home;
mod gate;
mod keeper;
mod forms;
mod kept;
mod others;
mod page_menu;
mod parts;
mod main_menu;
mod notices;
mod prefs;
mod renew;
mod search;
mod sharp;
mod site;
mod time;
mod work;

pub use account::AccountNews;
pub use brought::Wanted;
pub use carry::Which;
pub use keeper::Typed;
pub use page_menu::PageMenu;
use crate::problems::{self, What};
use crate::{downloads::{Download, describe_logged}, engine::{self, OwnPage, Profile}, events::*, popup::{Anchor, Kind, Popup, Side, from_right}, shortcuts::{Given, Shortcut}, tab::*, tools::{EDGE, HEAD, Place, Tools, ToolsSide}, window};
use base64::{Engine, engine::general_purpose::STANDARD};
use browser_core::connection::Connection;
use browser_core::{
    Url,
    address::{self, display_host, is_local},
    closed_tabs::ClosedTabs,
    download_log::DownloadLog,
    download_risk::is_risky,
    groups::{GROUP_COLORS, Group, after_move},
    https_policy::HttpsPolicy,
    passwords::Passwords,
    json_file,
    look::{BUTTONS, Look, SWATCHES},
    profiles::Profiles,
    reader::Article,
    saved_groups::SavedGroups,
    site_rules::SiteRules,
    stores::*,
    extension::power,
    pace::Motion,
    say,
    suggest::{self, Found, Source},
    words::{self, Language, tr},
    zoom::{Zooms, step, zoomed_as},
};
use serde_json::json;
use std::{collections::{HashMap, HashSet}, path::PathBuf, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::{Foundation::{HWND, POINT, RECT}, UI::WindowsAndMessaging::*};
use windows::core::{HSTRING, Result};

const ENGINES: [(&str, &str); 4] = [
    ("Google", DEFAULT_SEARCH),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave Search", "https://search.brave.com/search?q="),
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
];
const LIST_LIMIT: usize = 300;
const HOME_BOOKMARKS: usize = 40;
const SUGGESTIONS: usize = 7;
/// How long a page must have been out of sight before it is closed when memory is short.
const HURRIED: Duration = Duration::from_secs(5 * 60);
const PUT_AWAY_AFTER: Duration = Duration::from_secs(30 * 60);
/// So long a page stays open behind the others, however many there are.
const SEEN_JUST_NOW: Duration = Duration::from_secs(20);

/// What the browser remembers between runs.
pub struct Data {
    dir: PathBuf,
    /// Where all profiles are, and the number of this one.
    root: PathBuf,
    person: String,
    profiles: Profiles,
    look: Look,
    log: DownloadLog,
    extensions: Vec<crate::extensions::Extension>,
    history: HistoryStore,
    favorites: FavoritesStore,
    settings: SettingsStore,
    assistant: browser_core::assistant::Assistant,
    account: browser_core::account::Account,
    rules: SiteRules,
    zooms: Zooms,
    passwords: Passwords,
    forms: browser_core::form_fill::Forms,
    screen: browser_core::screen::ScreenTime,
    icons: IconStore,
    sharp: IconStore,
    sites: SitesStore,
    sessions: SessionStore,
    session: Session,
    groups: SavedGroups,
    placement: Option<window::Placement>,
}

impl Data {
    pub fn opening(&self, private: bool) -> Result<HWND> {
        window::set_root(crate::number_of(&self.root));
        let dark = private || match self.settings.theme() {
            Theme::Dark => true, Theme::Light => false, Theme::System => window::windows_is_dark(),
        };
        let colors = if private { browser_core::look::private_palette() } else { browser_core::look::palette(&self.look.style,dark) };
        let hwnd=window::create(0,dark,&colors["strip"],self.placement)?;
        window::show(hwnd,self.placement.is_some_and(|p| p.maximized));
        window::paint_now(hwnd);
        Ok(hwnd)
    }
    pub fn open(dir: &std::path::Path, root: PathBuf, person: String) -> std::io::Result<Self> {
        let sessions = SessionStore::open(dir);
        Ok(Self {
            profiles: Profiles::load(&root)?,
            root,
            person,
            look: Look::load(dir)?,
            log: DownloadLog::open(dir)?,
            extensions: crate::extensions::load(dir)?,
            history: HistoryStore::open(dir)?,
            favorites: FavoritesStore::open(dir)?,
            settings: SettingsStore::open(dir)?,
            assistant: browser_core::assistant::Assistant::open(dir)?,
            account: browser_core::account::Account::open(dir)?,
            rules: SiteRules::open(dir)?,
            zooms: Zooms::open(dir)?,
            passwords: { crate::shortcuts::load(dir)?; Passwords::open(dir)? },
            forms: browser_core::form_fill::Forms::open(dir)?,
            screen: browser_core::screen::ScreenTime::open(dir)?,
            icons: IconStore::open(dir)?,
            sharp: IconStore::open_as(dir, "icons-sharp.json")?,
            sites: SitesStore::open(dir)?,
            session: sessions.load()?,
            groups: SavedGroups::open(dir)?,
            sessions,
            placement: json_file::load(&dir.join("window.json"))?,
            dir: dir.to_owned(),
        })
    }
}

/// Where the keyboard should go once the screen is up to date.
enum Focus {
    Page,
    Interface(&'static str),
}

struct Window {
    id: WindowId,
    hwnd: HWND,
    private: bool,
    ui: Option<(ICoreWebView2Controller, ICoreWebView2)>,
    ui_window: Option<HWND>,
    ready: bool,
    chrome_height: i32,
    panel: Option<Panel>,
    /// As wide as the interface says it is, in screen pixels.
    panel_width: i32,
    side_width: i32,
    /// How wide those tabs are at rest.
    side_rest: i32,
    /// It was pulled away from the others, and only stands for its own profile.
    alone: bool,
    tabs: Vec<Tab>,
    groups: Vec<(usize, Group)>,
    active: TabId,
    policy: HttpsPolicy,
    maximize: bool,
    focus: Option<Focus>,
    /// Hosts whose certificate was bad; they never get a lock.
    bad_hosts: HashSet<String>,
    find: Option<String>,
    notice: String,
    /// What the person calls this window.
    name: String,
    fullscreen: Option<WINDOWPLACEMENT>,
    /// Full screen because the person asked for it, not the page.
    wants_fullscreen: bool,
    /// Focus mode: the one tab that may show. Nothing else opens until it is left.
    only: Option<TabId>,
    /// What the focus is for, how long it lasts and what waits until it is over. There as long as `only` is.
    work: Option<browser_core::focus::Session>,
    /// Another profile's window stands in its place, so this one is not shown.
    aside: bool,
    last_state: String,
    last_layout: Option<(RECT, RECT, TabId, bool, Option<RECT>)>,
    /// Where the developer tools are, with their edge and the line above them.
    tools: Option<RECT>,
    /// Tabs that are shown beside each other. A tab is in one of them at most.
    splits: Vec<browser_core::split::Split>,
    /// The tab with the assistant that opens beside the page, and which one it is.
    helper: Option<(TabId, browser_core::assistant::Site)>,
    /// Where a tab that is held over this window would go.
    edge: Option<parts::Edge>,
    /// All the room for pages, and how it is divided.
    room: Option<RECT>,
    parts: Vec<parts::Part>,
}

/// Choices in the list of tabs that are not a tab. No tab gets a number this high.
const TURN_TABS: usize = 1 << 40;
const GROUP_TABS: usize = TURN_TABS + 1;
const CLOSE_TWICE: usize = TURN_TABS + 2;
const CLOSED_TABS: usize = TURN_TABS + 100;

impl Window {
    /// Tabs whose page another tab has as well. The one in front, pinned ones and those with sound are not among them.
    fn twice(&self) -> Vec<TabId> {
        let page = |t: &Tab| t.page().map(|u| u.to_string());
        let mut seen: HashSet<String> = self.tabs.iter().filter(|t| t.id == self.active || t.pinned || t.playing).filter_map(page).collect();
        self.tabs.iter().filter(|t| t.id != self.active && !t.pinned && !t.playing && !self.is_away(t)).filter(|t| page(t).is_some_and(|p| !seen.insert(p))).map(|t| t.id).collect()
    }

    /// Sites with at least two tabs that are in no group yet, with those tabs.
    fn of_one_site(&self) -> Vec<(String, Vec<TabId>)> {
        let mut sites: Vec<(String, Vec<TabId>)> = Vec::new();
        for t in self.tabs.iter().filter(|t| !t.pinned && t.group.is_none()) {
            let Some(site) = t.page().map(|u| display_host(&u)).filter(|h| !h.is_empty()) else { continue };
            match sites.iter_mut().find(|(s, _)| *s == site) {
                Some((_, tabs)) => tabs.push(t.id),
                None => sites.push((site, vec![t.id])),
            }
        }
        sites.retain(|(_, tabs)| tabs.len() > 1);
        sites
    }

    fn tab(&mut self) -> Option<&mut Tab> {
        let active = self.active;
        self.tabs.iter_mut().find(|t| t.id == active)
    }

    /// Whether this tab is in a group that was put away.
    fn is_away(&self, tab: &Tab) -> bool {
        tab.group.is_some_and(|g| self.groups.iter().any(|(id, group)| *id == g && group.away))
    }

    /// How many tabs the row has. The ones that were put away come after them.
    fn in_row(&self) -> usize {
        self.tabs.iter().filter(|t| !self.is_away(t)).count()
    }

    fn send(&self, message: &serde_json::Value) {
        if let (true, Some((_, core))) = (self.ready, &self.ui) {
            unsafe {
                let _ = core.PostWebMessageAsJson(&HSTRING::from(message.to_string()));
            }
        }
    }

    fn send_text(&self, message: &str) {
        if let (true, Some((_, core))) = (self.ready, &self.ui) {
            unsafe {
                let _ = core.PostWebMessageAsJson(&HSTRING::from(message));
            }
        }
    }

    fn focus_ui(&mut self, field: &'static str) {
        self.focus = Some(Focus::Interface(field));
    }

    fn focus_page(&mut self) {
        self.focus = Some(Focus::Page);
    }

    /// Runs after the layout and state are sent: hidden views cannot take the keyboard.
    fn move_focus(&mut self) {
        let Some(focus) = self.focus.take() else { return };
        if window::in_background() {
            return;
        }
        let page = self.tab().filter(|t| t.is_web()).and_then(|t| t.controller.clone());
        let interface = self.ui.as_ref().map(|(controller, _)| controller.clone());
        let (controller, field) = match (focus, page) {
            (Focus::Page, Some(page)) => (Some(page), ""),
            (Focus::Page, None) => (interface, ""),
            (Focus::Interface(field), _) => (interface, field),
        };
        if let Some(controller) = controller {
            unsafe {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        if !field.is_empty() {
            self.send(&json!({ "type": "focus", "id": field }));
        }
    }
}

pub struct App {
    opening: Option<HWND>,
    /// The window that waits for another profile to take its place.
    leaving: Option<others::Leaving>,
    /// What this Dust was started with: the window whose place it takes, and a page to open.
    arriving: Option<Arrival>,
    /// The sites whose news Dust offered to tell since it started.
    asked_news: HashSet<String>,
    mended: browser_core::mended::Mended,
    /// Since when every window of this profile waits behind another profile's.
    unused: Option<Instant>,
    /// Without a window, but ready to open one at once.
    waiting: Option<others::Waiting>,
    /// A window that was made for later and was never seen.
    unshown: Option<WindowId>,
    /// Profiles that were asked to get ready, and when.
    warmed: Vec<(String, Instant)>,
    /// Whether the profile used last was got ready already.
    warmed_usual: bool,
    /// Windows starts Dust when someone signs in, to wait without a window.
    with_windows: bool,
    /// The next time no window is left, Dust ends at once.
    leaves: bool,
    /// How often in a row nothing of any profile was to be seen.
    unseen: u32,
    /// The window being moved by its only tab, or by the group that is all it has.
    carried: Option<WindowId>,
    /// That group.
    whole: Option<usize>,
    /// The window that shows where the carried tab would go.
    offering: Option<(WindowId, (i32, i32))>,
    /// The window at whose edge the carried tab is held.
    edging: Option<(WindowId, parts::Edge)>,
    /// The other profiles that have a window of their own.
    elsewhere: Vec<String>,
    /// The window of another profile that a window is carried over, to go back behind it.
    relative: Option<(WindowId, HWND)>,
    popup: Popup,
    environment: ICoreWebView2Environment,
    engine_version: String,
    /// When Dust started, until its first window was ready.
    pub began: Option<u64>,
    history: HistoryStore,
    favorites: FavoritesStore,
    settings: SettingsStore,
    rules: SiteRules,
    zooms: Zooms,
    screen: browser_core::screen::ScreenTime,
    watch: time::Watch,
    passwords: Passwords,
    forms: browser_core::form_fill::Forms,
    /// When Windows last made sure who is there, and what was wanted then.
    sure: Option<Instant>,
    wished: Option<(WindowId, keeper::Wish)>,
    /// A file with passwords that waits for its own password.
    locked: Option<String>,
    /// The window that waits for news about leaks.
    asking_leaks: Option<WindowId>,
    /// Programs that wait for an answer.
    held: Vec<gate::Held>,
    /// When the rules against advertisements were made, and whether they are just being fetched.
    shield_at: Option<u64>,
    shield_busy: bool,
    /// When the lists were last asked for, in seconds since 1970.
    shield_tried: u64,
    /// The person's own rules: how many there are, and which lines cannot be used.
    own_filters: (usize, Vec<usize>),
    totals_saved: browser_core::shield::Totals,
    renewal: renew::Renewal,
    /// Around an update the tabs come back, whatever the settings say.
    keeps_tabs: bool,
    icons: IconStore,
    sharp: IconStore,
    sharpening: std::collections::HashSet<String>,
    sites: SitesStore,
    typing: search::Typing,
    sessions: SessionStore,
    saved_session: Session,
    saved_groups: SavedGroups,
    bringing: brought::Bringing,
    closed: ClosedTabs,
    windows: Vec<Window>,
    next_id: usize,
    downloads: Vec<Download>,
    notices: notices::Notices,
    /// What the list of downloads last showed.
    shown_files: String,
    /// Closed tabs kept alive, blank and hidden, until their downloads finish.
    finishing: Vec<(WindowId, TabId, ICoreWebView2Controller)>,
    helper: features::Helper,
    look: Look,
    log: DownloadLog,
    extensions: Vec<crate::extensions::Extension>,
    /// The extension that is being fetched from the store, and the window it was asked for in.
    fetching: Option<(WindowId, String)>,
    tools: Place,
    /// The tab whose developer tools are just opening.
    tools_for: Option<TabId>,
    /// An extension the engine is just being given.
    candidate: Option<(WindowId, crate::extensions::Candidate)>,
    /// Whether the engine was asked if it still has them all.
    extensions_checked: bool,
    root: PathBuf,
    person: String,
    profiles: Profiles,
    data_dir: PathBuf,
    placement: Option<window::Placement>,
    windows_dark: bool,
    started: Instant,
    /// Until when sleeping pages are closed at once, because somebody asked for it.
    freeing: Option<Instant>,
    /// A question to the engine about the memory is on its way.
    weighing: Option<Instant>,
    /// With which options the engine was started.
    engine_has: engine::Start,
    /// The clearing up after the last window: since when, and the view that does it.
    sweeping: Option<(Instant, Option<ICoreWebView2Controller>)>,
    swept: bool,
    assistant: browser_core::assistant::Assistant,
    account: browser_core::account::Account,
    joined: account::Joined,
    /// What was said to the assistant in each window.
    talks: HashMap<WindowId, assist::Talk>,
    /// The conversations from before, once somebody needed them.
    kept_talks: Option<browser_core::talks::Talks>,
    busy: assist::Busy,
}

impl App {
    pub fn new(data: Data, arriving: Option<Arrival>, opening: Option<HWND>) -> webview2_com::Result<Self> {
        let (environment, engine_has) = engine::create_environment(&data.dir, others::start_wanted(&data.settings))?;
        crate::guard::set_font(data.settings.site_font());
        engine::ask_where(data.settings.ask_download());
        words::set(data.settings.language().unwrap_or_else(window::ui_language));
        window::set_root(crate::number_of(&data.root));
        let mut app = Self {
            opening,
            leaving: None,
            arriving,
            asked_news: HashSet::new(),
            mended: browser_core::mended::Mended::open(&data.dir).unwrap_or_default(),
            unused: None,
            waiting: None,
            unshown: None,
            warmed: Vec::new(),
            warmed_usual: false,
            with_windows: false,
            leaves: false,
            unseen: 0,
            carried: None,
            whole: None,
            offering: None,
            edging: None,
            relative: None,
            elsewhere: Vec::new(),
            popup: Popup::new()?,
            engine_version: { let version = engine::text(|v| unsafe { environment.BrowserVersionString(v) }); problems::engine_is(&version); version },
            began: None,
            environment,
            history: data.history,
            favorites: data.favorites,
            settings: data.settings,
            rules: data.rules,
            zooms: data.zooms,
            passwords: data.passwords,
            forms: data.forms,
            sure: None,
            wished: None,
            locked: None,
            asking_leaks: None,
            held: Vec::new(),
            shield_at: None,
            shield_busy: false,
            shield_tried: 0,
            own_filters: Default::default(),
            totals_saved: Default::default(),
            screen: data.screen,
            watch: Default::default(),
            icons: data.icons,
            sharp: data.sharp,
            sharpening: Default::default(),
            sites: data.sites,
            typing: search::Typing::default(),
            saved_session: data.session,
            saved_groups: data.groups,
            bringing: Default::default(),
            sessions: data.sessions,
            tools: Place::load(&data.dir),
            tools_for: None,
            fetching: None,
            look: data.look,
            log: data.log,
            extensions: data.extensions,
            candidate: None,
            extensions_checked: false,
            data_dir: data.dir,
            placement: data.placement,
            helper: features::Helper::default(),
            root: data.root,
            person: data.person,
            profiles: data.profiles,
            closed: ClosedTabs::default(),
            windows: Vec::new(),
            next_id: 1,
            downloads: Vec::new(),
            notices: Default::default(),
            shown_files: String::new(),
            finishing: Vec::new(),
            windows_dark: window::windows_is_dark(),
            started: Instant::now(),
            freeing: None,
            weighing: None,
            engine_has,
            sweeping: None,
            swept: false,
            assistant: data.assistant,
            account: data.account,
            joined: Default::default(),
            talks: HashMap::new(),
            kept_talks: None,
            busy: assist::Busy::default(),
            renewal: Default::default(),
            keeps_tabs: crate::update::brings_tabs_back(),
        };
        app.look_at_sign_in();
        app.start_renewal();
        app.start_guard();
        app.prepare_shield(false);
        app.name_me();
        Ok(app)
    }

    fn id(&mut self) -> usize {
        self.next_id += 1;
        self.next_id
    }

    fn dark(&self, private: bool) -> bool {
        private || match self.settings.theme() {
            Theme::System => self.windows_dark,
            Theme::Light => false,
            Theme::Dark => true,
        }
    }

    pub fn open_window(&mut self, private: bool) -> Result<()> {
        self.make_window(private, false)
    }

    /// Makes the window with everything in it but the pages, and shows it only when this profile is wanted.
    pub fn open_behind(&mut self) -> Result<()> {
        self.make_window(false, true)
    }

    fn make_window(&mut self, private: bool, behind: bool) -> Result<()> {
        let id = self.id();
        // A second window starts empty and takes its own place.
        let first = !private && !self.windows.iter().any(|w| !w.private);
        // What waited for this moment has its interface already.
        let next = if private || behind { None } else { self.waiting.take() };
        let id = next.as_ref().map_or(id, |n| n.id);
        let hwnd = match (self.opening.take(), &next) {
            (Some(hwnd), _) => { window::adopt(hwnd,id); hwnd },
            (None, Some(next)) => {
                self.popup.rest(false);
                window::begin_use(next.hwnd, self.dark(private), &self.colors(private)["strip"]);
                next.hwnd
            }
            (None, None) => window::create(id, self.dark(private), &self.colors(private)["strip"], self.placement.filter(|_| first))?,
        };
        let taken = self.arriving.as_ref().filter(|_| first).and_then(|a| window::copy_place(hwnd, a.from));
        let policy = HttpsPolicy::default();
        let mut urls: Vec<(Url, Option<usize>)> = Vec::new();
        let mut groups = Vec::new();
        let mut selected = 0;
        if first && (self.settings.restore_tabs() || std::mem::take(&mut self.keeps_tabs)) {
            selected = self.saved_session.active;
            groups = self.saved_session.groups.clone().into_iter().map(|g| (self.id(), g)).collect();
            urls = self.saved_session.urls.iter().zip(&self.saved_session.grouped).filter_map(|(u, g)| Some((Url::parse(u).ok()?, *g)))
                .filter(|(u, _)| matches!(u.scheme(), "http" | "https") || u.as_str() == HOME || u.scheme() == "dust" && address::own_page(u.as_str()).is_some()).collect();
        }
        let mut tabs: Vec<Tab> = urls.into_iter().map(|(u, group)| {
            let mut tab = Tab::restore(self.id(), u, policy.for_another_tab());
            tab.group = group.and_then(|g| groups.get(g)).map(|(id, _)| *id);
            tab
        }).collect();
        if first {
            tabs.iter_mut().take(self.saved_session.pinned).for_each(|t| t.pinned = true);
        }
        if tabs.is_empty() {
            tabs.push(Tab::new(self.id(), None, policy.for_another_tab()));
        }
        let active = tabs[selected.min(tabs.len() - 1)].id;
        self.windows.push(Window {
            id, hwnd, private, ui: None, ui_window: None, ready: false, chrome_height: 0, panel: None, panel_width: 0, side_width: 0, side_rest: 0, alone: false, groups, tabs, active, policy, focus: None,
            maximize: taken.unwrap_or(first && self.placement.is_some_and(|p| p.maximized)),
            bad_hosts: HashSet::new(), find: None, notice: String::new(), name: String::new(), fullscreen: None, wants_fullscreen: false, only: None, work: None, aside: false, last_state: String::new(),
            last_layout: None, tools: None, splits: Vec::new(), helper: None, edge: None, room: None, parts: Vec::new(),
        });
        if first && let Some(w) = self.windows.last_mut().filter(|w| w.tabs.len() == self.saved_session.urls.len()) {
            w.splits = self.saved_session.splits.iter().map(|s| browser_core::split::Split { tabs: s.tabs.iter().map(|at| w.tabs[*at].id).collect(), ..s.clone() }).collect();
        }
        if first {
            self.bring_focus_back(id);
        }
        match next {
            Some(others::Waiting { ui: Some((ui, ui_window)), loaded, .. }) => {
                if let Some(w) = self.window(id) {
                    (w.ui, w.ui_window) = (Some(ui), ui_window);
                }
                if loaded.is_some() {
                    post(Event::Ui(id, Command::Ready));
                }
            }
            // It is on its way.
            Some(others::Waiting { coming: true, .. }) => {}
            _ => engine::create_view(&self.environment, hwnd, Profile::Interface, move |result| post(Event::UiReady(id, result)))?,
        }
        if behind {
            self.unshown = Some(id);
            if let Some(w) = self.window(id) {
                w.aside = true;
            }
            window::step_aside(hwnd);
            return Ok(());
        }
        self.note_use();
        // The page begins while the interface is still loading, and the window is there before both.
        self.wake(id, active);
        if self.arriving.is_none() {
            let maximize = self.window(id).is_some_and(|w| w.maximize);
            window::show(hwnd, maximize);
        }
        Ok(())
    }

    /// Gives a tab that was pulled out of the row its own window, and lets the mouse carry that window.
    fn tear_tab(&mut self, window: WindowId, id: TabId, x: i32, y: i32) -> Result<()> {
        self.tear(window, vec![id], None, x, y)
    }

    /// A whole group gets a window of its own, with its name and colour.
    fn tear_group(&mut self, window: WindowId, group: usize, x: i32, y: i32) -> Result<()> {
        let Some(w) = self.window(window) else { return Ok(()) };
        let Some((_, mut own)) = w.groups.iter().find(|(id, _)| *id == group).cloned() else { return Ok(()) };
        own.folded = false;
        let ids: Vec<TabId> = w.tabs.iter().filter(|t| t.group == Some(group)).map(|t| t.id).collect();
        self.tear(window, ids, Some((group, own)), x, y)
    }

    /// Takes tabs of one window into a new one that hangs on the mouse.
    fn tear(&mut self, window: WindowId, ids: Vec<TabId>, group: Option<(usize, Group)>, x: i32, y: i32) -> Result<()> {
        let Some(w) = self.window(window).filter(|w| !ids.is_empty() && ids.iter().all(|id| w.tabs.iter().any(|t| t.id == *id))) else { return Ok(()) };
        let id = if ids.contains(&w.active) { w.active } else { ids[0] };
        let (old, private) = (w.hwnd, w.private);
        let whole = group.as_ref().map(|(number, _)| *number);
        if w.in_row() <= ids.len() || w.only.is_some() {
            self.carried = w.only.is_none().then_some(window);
            self.whole = whole;
            window::drag(old, x, y);
            return Ok(());
        }
        let new = self.id();
        let hwnd = window::create(new, self.dark(private), &self.colors(private)["strip"], window::placement(old))?;
        let Some(w) = self.window(window) else { return Ok(()) };
        let window_like_it = Window {
            id: new, hwnd, private, ui: None, ui_window: None, ready: false, chrome_height: w.chrome_height, panel: None, panel_width: 0, side_width: w.side_width, side_rest: w.side_rest, alone: w.alone, groups: Vec::new(), tabs: Vec::new(), active: id, policy: HttpsPolicy::default(),
            focus: None, maximize: false, bad_hosts: HashSet::new(), find: None, notice: String::new(), name: String::new(), fullscreen: None, wants_fullscreen: false,
            only: None, work: None, aside: false, last_state: String::new(), last_layout: None, tools: None, splits: Vec::new(), helper: None, edge: None, room: None, parts: Vec::new(),
        };
        self.windows.push(window_like_it);
        if let Some((number, own)) = group {
            // The page that shows here next is one that stays, so none of the others wakes up on the way.
            if let Some(next) = self.window(window).filter(|w| w.active == id).and_then(|w| w.tabs.iter().find(|t| !ids.contains(&t.id) && !w.is_away(t)).map(|t| t.id)) {
                self.select(window, next);
            }
            for tab in &ids {
                self.hand_over(*tab, new, false);
            }
            if let Some(w) = self.window(new) {
                w.groups.push((number, own));
                w.tabs.iter_mut().for_each(|t| t.group = Some(number));
            }
            self.select(new, id);
        } else {
            self.hand_over(id, new, true);
        }
        self.carried = Some(new);
        self.whole = whole;
        self.refresh();
        window::drag(hwnd, x, y);
        engine::create_view(&self.environment, hwnd, Profile::Interface, move |result| post(Event::UiReady(new, result)))
    }

    /// Moves a tab with its living page to the end of another window's row.
    fn hand_over(&mut self, id: TabId, to: WindowId, show: bool) {
        let Some(w) = self.window_of(id) else { return };
        let (from, was_active, bad_hosts) = (w.id, w.active == id, w.bad_hosts.clone());
        if was_active {
            Self::close_find(w);
        }
        let Some(at) = w.tabs.iter().position(|t| t.id == id) else { return };
        let partner = w.partner(id);
        let mut tab = w.tabs.remove(at);
        w.last_layout = None;
        let next = partner.or_else(|| w.tabs.get(at.min(w.in_row().saturating_sub(1))).map(|t| t.id));
        if let (true, Some(next)) = (was_active, next) {
            self.select(from, next);
            // The keyboard goes with the tab.
            if let Some(w) = self.window(from) {
                w.focus = None;
            }
        }
        let Some(w) = self.window(to) else { return };
        tab.pinned = false;
        tab.group = None;
        if let Some(controller) = &tab.controller {
            unsafe {
                let _ = controller.SetParentWindow(w.hwnd);
            }
        }
        if let Some(tools) = &tab.tools {
            tools.move_to(w.hwnd);
        }
        w.tabs.push(tab);
        w.bad_hosts.extend(bad_hosts);
        w.last_layout = None;
        self.downloads.iter_mut().filter(|d| d.tab == id).for_each(|d| d.window = to);
        if show {
            self.select(to, id);
        }
        self.send_icon(id);
    }

    /// A carried window that is let go over another window's row of tabs joins it.
    fn window_dropped(&mut self, id: WindowId, canceled: bool) {
        let relative = self.near_relative(id, None).filter(|_| !canceled);
        if let Some(relative) = relative {
            self.carried = None;
            return self.join_relative(id, relative);
        }
        if self.carried.take() != Some(id) {
            return;
        }
        // What was shown is what happens.
        let (target, edge) = (self.offering.filter(|_| !canceled), self.edging.filter(|_| !canceled));
        self.offer_place(id, None);
        self.offer_edge(id, None);
        if let Some((to, edge)) = edge {
            let Some(tab) = self.window(id).map(|w| w.active) else { return };
            self.hand_over(tab, to, true);
            self.close_window(id);
            self.join(to, tab, edge);
            if let Some(w) = self.window(to) {
                unsafe {
                    let _ = SetForegroundWindow(w.hwnd);
                }
            }
            return;
        }
        let Some((to, (x, y))) = target else { return };
        let place = if let Some(group) = self.whole {
            self.hand_over_group(id, group, to);
            json!({ "type": "place_group", "group": group, "x": x, "y": y })
        } else {
            let Some(tab) = self.window(id).map(|w| w.active) else { return };
            self.hand_over(tab, to, true);
            json!({ "type": "place_tab", "id": tab, "x": x, "y": y })
        };
        self.close_window(id);
        self.refresh();
        if let Some(w) = self.window(to) {
            w.send(&place);
            unsafe {
                let _ = SetForegroundWindow(w.hwnd);
            }
        }
    }

    /// Moves a whole group with its name and colour to the end of another window's row.
    fn hand_over_group(&mut self, from: WindowId, group: usize, to: WindowId) {
        let Some(w) = self.window(from) else { return };
        let Some(at) = w.groups.iter().position(|(id, _)| *id == group) else { return };
        let (own, active) = (w.groups.remove(at), w.active);
        let ids: Vec<TabId> = w.tabs.iter().filter(|t| t.group == Some(group)).map(|t| t.id).collect();
        if ids.is_empty() {
            return;
        }
        // The one that shows goes last, so none of the others wakes up on the way.
        for id in ids.iter().filter(|id| **id != active).chain(ids.iter().filter(|id| **id == active)) {
            self.hand_over(*id, to, false);
        }
        if let Some(w) = self.window(to) {
            w.groups.push(own);
            w.tabs.iter_mut().filter(|t| ids.contains(&t.id)).for_each(|t| t.group = Some(group));
            let start = w.tabs.len() - ids.len();
            w.tabs[start..].sort_by_key(|t| ids.iter().position(|id| *id == t.id));
        }
        self.select(to, if ids.contains(&active) { active } else { ids[0] });
    }

    /// The window whose tabs a carried window is over, if it can join them, and where in the window that is.
    fn row_under(&self, id: WindowId, mouse: POINT) -> Option<(WindowId, (i32, i32))> {
        let carried = self.windows.iter().find(|w| w.id == id && match self.whole {
            Some(group) => w.tabs.iter().filter(|t| !w.is_away(t)).all(|t| t.group == Some(group)),
            None => w.in_row() == 1,
        })?;
        let (behind, at) = window::behind(carried.hwnd, mouse)?;
        let in_row = window::tabs_behind(carried.hwnd, mouse).is_some();
        let target = self.windows.iter().find(|w| w.hwnd == behind && w.private == carried.private && w.ready && w.fullscreen.is_none() && w.only.is_none())?;
        let across = if self.look.tabs_right { window::client_size(behind).0 - at.x } else { at.x };
        (in_row || target.side_width > 0 && across < target.side_width + window::scaled(behind, 16)).then_some((target.id, (at.x, at.y)))
    }

    /// Opens a gap for the carried tab in the row it is over, and closes it when it moves on.
    fn offer_place(&mut self, id: WindowId, target: Option<(WindowId, (i32, i32))>) {
        let (before, now) = (self.offering.map(|(to, _)| to), target.map(|(to, _)| to));
        self.offering = target;
        if before != now {
            if let Some(w) = before.and_then(|old| self.window(old)) {
                w.send(&json!({ "type": "incoming", "x": null }));
            }
            if let Some(w) = self.window(id) {
                window::see_through(w.hwnd, now.is_some());
            }
        }
        let Some((to, (x, y))) = target else { return };
        let whole = self.whole;
        let Some(w) = self.window(id) else { return };
        let group = whole.and_then(|group| w.groups.iter().find(|(id, _)| *id == group)).map(|(id, g)| json!({ "name": g.name, "color": g.color, "count": w.tabs.iter().filter(|t| t.group == Some(*id)).count() }));
        let Some(t) = w.tab() else { return };
        let message = json!({ "type": "incoming", "x": x, "y": y, "title": t.label(), "icon": t.icon().filter(|_| t.is_web()), "web": t.is_web(), "group": group });
        if let Some(w) = self.window(to) {
            w.send(&message);
        }
    }

    fn window(&mut self, id: WindowId) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    fn window_of(&mut self, tab: TabId) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.tabs.iter().any(|t| t.id == tab))
    }

    fn find_tab(&mut self, id: TabId) -> Option<&mut Tab> {
        self.windows.iter_mut().flat_map(|w| &mut w.tabs).find(|t| t.id == id)
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::WarmProfiles => self.warm_usual(),
            Event::FrameMenu(id, at) => if let Some(hwnd) = self.window(id).map(|w| w.hwnd) {
                let (x, y) = window::from_screen(hwnd, at);
                self.frame_menu(id, x, y);
            },
            Event::ErrorName { tab, name } => self.error_named(tab, name),
            Event::Dialog { tab, request } => self.dialog_opened(tab, request),
            Event::SignIn { tab, request } => {
                let id = self.id();
                if let Some(t) = self.find_tab(tab) {
                    t.prompts.push_back((id, Prompt::SignIn(request)));
                }
            }
            Event::SecondLaunch(launch @ (Launch::Window | Launch::Tab)) => self.launched(launch),
            Event::SecondLaunch(Launch::Private) => match self.windows.iter().find(|w| w.only.is_some()).map(|w| (w.id, w.hwnd)) {
                Some((id, hwnd)) => {
                    window::bring_forward(hwnd);
                    self.refuses(id);
                }
                None => self.report(|app| app.open_window(true)),
            },
            Event::SecondLaunch(Launch::Show) => match self.windows.iter().filter(|w| !w.private).min_by_key(|w| w.aside).map(|w| w.id) {
                Some(id) => self.come_back(id),
                None => self.report(|app| app.open_window(false)),
            },
            Event::ThemeChanged => {
                self.windows_dark = window::windows_is_dark();
                self.apply_theme();
            }
            Event::Notified { tab, id, text } => self.notified(tab, id, text),
            Event::NoticeGone(id) => self.notice_gone(id),
            Event::NoticesReady(result) => self.notices_ready(result),
            Event::Notice(command) => self.notice_said(command),
            Event::PopupReady(result) => {
                let environment = self.environment.clone();
                self.popup.view_ready(&environment, result);
            }
            Event::ExtensionPopupReady { turn, url, result } => self.popup.extension_ready(turn, &url, result),
            Event::ExtensionPopupClose { turn } => { if self.popup.current(turn).is_some() { self.popup.close(); } }
            Event::ExtensionPopupSize { turn, width, height } => self.popup.extension_size(turn, width, height),
            Event::ExtensionPopupLink { turn, url } => {
                if let Some(window) = self.popup.current(turn).map(|o| o.window)
                    && let Ok(url) = Url::parse(&url)
                    && matches!(url.scheme(), "https" | "http") {
                    self.popup.close();
                    self.new_tab(window, Some(url));
                }
            }
            Event::Popup(command) => self.popup(command),
            Event::PageMenu { tab, request, items, under, x, y } => self.page_menu(tab, request, &items, under, x, y),
            Event::Article { tab, article, show } => self.article(tab, article, show),
            Event::SourceReady {window,url,text} => self.source_ready(window,url,text),
            Event::Nap => {
                self.nap();
                self.notices_later();
                self.rest_notices();
                self.look_around();
                self.look_at_family();
                self.rest_behind();
                self.waited();
                self.warm_usual();
                self.freshen_shield();
                self.renew_sometimes();
                self.keep_account();
                self.save_totals();
            }
            Event::Arrival(arrival) => self.arrive(arrival),
            Event::Taken { window, stays } => self.taken(window, stays),
            Event::Leave => self.leave(),
            Event::OthersGone => self.others_gone(),
            Event::Copied => self.copied(),
            Event::ComeBack(id) => self.come_back(id),
            Event::GoBehind(id, front) => self.join_relative(id, front),
            Event::MenuTick => return self.popup.look(),
            Event::Pressed => return self.popup.pressed(),
            Event::Slept(tab) => {
                if let Some(t) = self.find_tab(tab).filter(|t| t.hidden.is_some()) {
                    t.asleep = true;
                }
                if self.freeing.is_some() {
                    self.close_sleeping();
                }
            }
            Event::Weighed(weights) => self.weighed(&weights),
            Event::Tasks(window, weights) => self.tasks(window, &weights),
            Event::PageText { window, number, text, page } => self.send_question(window, number, text, page),
            Event::CanGo { tab, place } => {
                if let Some(t) = self.find_tab(tab) {
                    t.can_go = place.filter(|_| t.hidden.is_some());
                }
            }
            Event::Resized(id) => {
                if self.popup.open().is_some_and(|o| o.window == id) {
                    self.popup.close();
                }
                if let Some(w) = self.window(id) {
                    for controller in w.ui.iter().map(|u| &u.0).chain(w.tabs.iter().filter_map(|t| t.controller.as_ref())) {
                        unsafe {
                            let _ = controller.NotifyParentWindowPositionChanged();
                        }
                    }
                }
            }
            Event::Focused(id) => {
                if self.popup.takes_keyboard() || self.popup.gave_back(id) {
                    return;
                }
                // A click in the developer tools gives them the keyboard.
                if let Some(w) = self.window(id)
                    && w.tab().and_then(|t| t.tools.as_ref()).is_none_or(|t| !t.under_mouse())
                {
                    w.focus_page();
                }
                // Another profile may have changed them meanwhile.
                self.reload_profiles();
            }
            Event::CloseWindow(id) if self.waiting.as_ref().is_some_and(|w| w.id == id) => window::quit(),
            Event::CloseWindow(0) => if let Some(id)=self.windows.first().map(|w|w.id) { self.close_window(id); },
            // Take the snapshot before the window is removed.  This matters when Windows
            // ends the process or closes several profile windows in quick succession:
            // waiting for the next refresh would otherwise persist only the last window
            // that happened to survive long enough to be observed.
            Event::CloseWindow(id) => {
                self.save_session();
                self.close_window(id)
            },
            Event::Shortcut(id, shortcut) => self.shortcut(id, shortcut),
            Event::TabShortcut(tab, shortcut) => {
                if let Some(id) = self.window_of(tab).map(|w| w.id) {
                    self.shortcut(id, shortcut);
                }
            }
            Event::WindowDropped { window, canceled } => self.window_dropped(window, canceled),
            Event::WindowMoved { window, mouse } => if self.carried == Some(window) {
                let target = self.row_under(window, mouse);
                self.offer_place(window, target);
                let edge = if target.is_none() { self.edge_under(window, mouse) } else { None };
                self.offer_edge(window, edge);
                if target.is_none() && edge.is_none() {
                    self.carried_near(window, mouse);
                }
            } else if window::is_carried() {
                self.carried_near(window, mouse);
            },
            Event::PageEntered(tab) => self.part_entered(tab),
            Event::GuestNear(id, near, from) => {
                let message = json!({ "type": "guest", "near": near, "person": self.person_of(from) });
                if let Some(w) = self.window(id) {
                    w.send(&message);
                }
            }
            Event::Family => if !self.look_at_family() { return },
            Event::UiReady(id, result) => self.ui_ready(id, result),
            Event::UiCrashed(id) => {
                problems::tell(What::Window, "window", 0);
                if let Some(next) = self.waiting.as_mut().filter(|n| n.id == id) {
                    (next.loaded, next.rests) = (None, false);
                    if let Some(((_, core), _)) = &next.ui {
                        unsafe {
                            let _ = core.Reload();
                        }
                    }
                }
                if let Some(w) = self.window(id) {
                    w.ready = false;
                    if let Some((_, core)) = &w.ui {
                        unsafe {
                            let _ = core.Reload();
                        }
                    }
                }
            }
            Event::Ui(id, command) => self.command(id, command),
            Event::TabReady(id, result) => self.tab_ready(id, result),
            Event::Started { tab, id, url } => {
                self.dismiss_fields(tab);
                if let Some(t) = self.find_tab(tab) {
                    t.loading = true;
                    t.prompts.retain(|(_, p)| matches!(p, Prompt::Dialog(d) if d.kind == DialogKind::Leave));
                    (t.dialogs, t.quiet) = (0, false);
                    let host = |u: Option<&Url>| u.and_then(|u| u.host_str().map(str::to_owned));
                    if let Some(u) = &mut t.upgrade {
                        if host(Some(&u.original)) == host(url.as_ref()) {
                            u.started = Some(id);
                        } else if u.started.is_some() {
                            t.set_upgrade(None);
                        }
                    }
                }
            }
            Event::Upgrade { tab, url } => {
                if let Some(t) = self.find_tab(tab) {
                    let mut secure = url.clone();
                    if secure.set_scheme("https").is_ok() {
                        t.load(&secure);
                        t.set_upgrade(Some(Upgrade { original: url, guessed: false, started: None }));
                    }
                }
            }
            Event::UpgradeTimeout(tab) => {
                if let Some(url) = self.find_tab(tab).and_then(|t| Some(t.upgrade.as_ref()?.original.clone())) {
                    if let Some(core) = self.find_tab(tab).and_then(|t| t.core.clone()) {
                        unsafe {
                            let _ = core.Stop();
                        }
                    }
                    self.warn_insecure(tab, url, false);
                }
            }
            Event::Insecure { tab, url } => self.warn_insecure(tab, url, false),
            Event::Loaded { tab, id, error_page } => {
                if let Some(t) = self.find_tab(tab) {
                    t.sync();
                    t.error_page = error_page;
                    t.readable = false;
                    t.article = None;
                    (t.heard, t.media) = (false, None);
                    (t.stale, t.cookies) = (false, None);
                    // The page went somewhere else by itself, so its old text is no longer it.
                    if t.view == View::Reader || !error_page && matches!(t.view, View::Failed { .. }) {
                        t.view = View::Web;
                    }
                    // The last page's answer says nothing about this one.
                    t.connection = None;
                    if let Some(core) = &t.core {
                        let _ = engine::check_connection(core);
                    }
                    if !error_page && !t.is_old_news(id) {
                        t.set_upgrade(None);
                        t.policy.borrow_mut().settle();
                    }
                }
                self.send_icon(tab);
                self.site_left(tab);
                self.settle_sounds();
                self.arrived(tab);
            }

            Event::Icon { tab, page, png } => {
                let known = self.icon_for(&page);
                let private = self.window_of(tab).is_some_and(|w| w.private);
                let Some(t) = self.find_tab(tab) else { return };
                let Some(url) = t.committed.clone().filter(|u| Url::parse(&page).is_ok_and(|p| p.host_str() == u.host_str())) else { return };
                let icon = (!png.is_empty()).then(|| format!("data:image/png;base64,{}", STANDARD.encode(png)));
                t.site_icon = icon.clone().and_then(|icon| Some((url.host_str()?.to_owned(), icon)));
                if let (false, Some(icon), Some(host)) = (private, icon, url.host_str())
                    && known.as_ref() != Some(&icon)
                {
                    let saved = self.icons.set(host, &icon);
                    self.check(saved);
                    if self.favorites.search("").iter().any(|p| p.url.contains(host)) {
                        self.send_bookmarks();
                    }
                }
                self.send_icon(tab);
            }
            Event::Finished { tab, id, ok, status, http } => {
                self.too_many();
                self.finished(tab, id, ok, status);
                if ok {
                    self.look_for_session(tab);
                    self.hear_title(tab);
                }
                self.explain(tab, ok, status, http);
            }
            Event::Changed(tab) => {
                let Some(t) = self.find_tab(tab) else { return };
                let playing = t.playing;
                t.sync();
                let (hidden, same) = (t.hidden.is_some(), t.playing == playing);
                self.zoom_arrived(tab);
                self.hear_title(tab);
                // Many pages change their titles all the time. While nobody sees them, the row hears of all of them together.
                if hidden && same {
                    return crate::events::wake_once(crate::events::STIR_TIMER, 250);
                }
            }
            Event::Stirred => {}
            Event::Crowded => self.nap(),
            Event::Connection { tab, message } => {
                if let Some(t) = self.find_tab(tab) {
                    t.connection = Some(Connection::parse(&message));
                }
                self.site_changed(tab);
            }
            Event::BadCertificate { tab, host } => {
                if let Some(w) = self.window_of(tab) {
                    w.bad_hosts.insert(host);
                }
            }
            Event::Permission { tab, request } => self.permission_asked(tab, request),
            Event::Cookies { tab, sites } => self.cookies_counted(tab, sites),
            Event::SiteCleared { tab, ok, whole } => self.site_cleared(tab, ok, whole),
            Event::Strayed { tab, url } => self.strayed(tab, url),
            Event::FocusTick => self.focus_tick(),
            Event::Look => {
                self.look_at_default();
                self.count_time();
            }
            Event::DownloadPlace { tab, request } => self.place_download(tab, request, false),
            Event::Astray { tab, url, ask } => self.astray(tab, url, ask),
            Event::Login { tab, site, user, secret } => self.signed_in(tab, site, user, secret),
            Event::LoginName {tab,site,user} => self.login_name(tab,site,user),
            Event::Calm(tab) => self.calmed(tab),
            Event::Broken { tab, page, why } => self.mend(tab, &page, why),
            Event::Field { tab, context, site, place, fresh, key, query } => self.field_clicked(tab, context, site, place, fresh, key, query),
            Event::FormField {tab, context, site, key, query, place} => self.form_field(tab, context, site, key, query, place),
            Event::FormValues {tab, site, fields} => self.form_values(tab, &site, fields),
            Event::FieldKeys => self.popup.enter(),
            Event::FieldLeft => self.field_left(),
            // Without its opener the page is told that nothing opened.
            Event::NewWindow { tab, opener, .. } if self.window_of(tab).is_some_and(|w| w.only.is_some()) => {
                let link = Url::parse(&engine::text(|v| unsafe { opener.args.Uri(v) }));
                match (self.window_of(tab).map(|w| w.id), link) {
                    (Some(id), Ok(link)) => self.keep_for_later(id, link),
                    (Some(id), _) => {
                        self.refuses(id);
                    }
                    _ => {}
                }
            }
            Event::PopupBlocked { tab, .. } if self.window_of(tab).is_some_and(|w| w.only.is_some()) => self.ask_on(tab),
            Event::NewWindow { tab, opener, behind } => self.window_wanted(tab, opener, behind),
            Event::PopupBlocked { tab, url } => {
                self.ask_on(tab);
                let id = self.id();
                match self.popup_right(tab) {
                    Some(false) => return,
                    Some(true) => {
                        let from = self.window_of(tab).map(|w| w.id);
                        if let (Some(window), Ok(url)) = (from, Url::parse(&url)) && matches!(url.scheme(), "http" | "https") {
                            self.new_tab(window, Some(url));
                        }
                        return self.refresh();
                    }
                    None => {}
                }
                if let (Some(t), Ok(url)) = (self.find_tab(tab), Url::parse(&url))
                    && matches!(url.scheme(), "http" | "https")
                    && !t.prompts.iter().any(|(_, p)| matches!(p, Prompt::Popup { .. }))
                {
                    let from = t.committed.as_ref().map(display_host).unwrap_or_default();
                    t.prompts.push_back((id, Prompt::Popup { from, url, moved: false }));
                }
            }
            Event::PageClosedItself(tab) => {
                // The engine also asks this of a tab that only held a download.
                if self.held.iter().any(|h| h.tab == tab) {
                    if let Some(t) = self.find_tab(tab) {
                        t.closes_when_answered = true;
                    }
                } else {
                    self.close_tab(tab);
                }
            }
            Event::Download { tab, operation, path } => {
                let id = self.id();
                let (window, private) = self.window_of(tab).map_or((0, true), |w| (w.id, w.private));
                let download = Download::new(id, tab, window, private, path, operation);
                if let Some(t) = self.find_tab(tab) {
                    t.settle();
                    if t.committed.is_none() && t.is_web() && !t.closes_when_answered {
                        t.view = View::Downloads;
                    }
                }
                self.downloads.insert(0, download);
                self.log_finished();
            }
            Event::SavePage { tab, request } => {
                let hwnd = self.window_of(tab).map(|w| w.hwnd).unwrap_or_default();
                engine::choose_where_to_save(hwnd, request);
            }
            Event::NothingToEdit { tab, advice } => {
                if let Some(window) = self.window_of(tab).map(|w| w.id) {
                    self.notice(window, advice);
                }
            }
            Event::Picture { tab, png } => self.picture_ready(tab, &png),
            Event::SaveFailed(tab) => {
                if let Some(id) = self.window_of(tab).map(|w| w.id) {
                    self.notice(id, "The page couldn't be saved. Try another folder or name.");
                }
            }
            Event::DownloadChanged => {
                self.downloads.iter_mut().for_each(Download::update);
                self.log_finished();
                let downloads = &self.downloads;
                self.finishing.retain(|(_, tab, controller)| {
                    let busy = downloads.iter().any(|d| d.tab == *tab && d.active());
                    if !busy {
                        unsafe {
                            let _ = controller.Close();
                        }
                    }
                    busy
                });
            }
            Event::PageCrashed(tab) => {
                problems::tell(What::Page, "page", 0);
                if let Some(t) = self.find_tab(tab) {
                    t.loading = false;
                    t.prompts.clear();
                    t.view = View::Crashed;
                }
            }
            // Without its engine a waiting Dust is ready for nothing.
            Event::EngineExited if self.waiting.is_some() => window::quit(),
            Event::EngineExited => {
                problems::tell(What::Engine, "engine", 0);
                self.restart();
            }
            Event::FindChanged => {}
            Event::HelperReady(result) => self.helper_ready(result),
            Event::Cleared { ok, what } => self.cleared(ok, what),
            Event::SweepReady(result) => self.sweep_ready(result),
            Event::Swept => self.swept(),
            Event::Media { tab, media } => self.media_answer(tab, media),
            // Without a video, the whole window takes the screen.
            Event::FilmScreen { tab, done } => {
                if !done && let Some(w) = self.window_of(tab).filter(|w| w.active == tab) {
                    w.wants_fullscreen = true;
                }
            }
            Event::ExtensionAdded(result) => self.extension_added(result),
            Event::ExtensionRemoved { id, ok } => self.extension_removed(&id, ok),
            Event::StorePressed(tab) => {
                if let Some(w) = self.window_of(tab).filter(|w| w.active == tab) {
                    let window = w.id;
                    self.add_from_store(window, None);
                }
            }
            Event::KeyGiven(tab, key) => self.key_given(tab, &key.0),
            Event::Distant(Distant::Account(news)) => self.account_heard(news),
            Event::Distant(Distant::Fetched(result)) => self.fetched(result),
            Event::Distant(Distant::Leaked(found)) => self.leaks_known(found),
            Event::Distant(Distant::Owner(answer)) => self.owner_known(answer),
            Event::Distant(Distant::Browsers(found)) => self.browsers_found(found),
            Event::Distant(Distant::Loads { loads, apart }) => self.loads_came(loads, apart),
            Event::Distant(Distant::MemoryLow) => self.nap(),
            Event::Distant(Distant::Toast(id, done)) => self.toast_done(id, done),
            Event::Distant(Distant::PdfRead { window, number, text, page }) => self.send_question(window, number, text, Some(page)),
            Event::Distant(Distant::Assist { window, number, part, end }) => self.assist_said(window, number, &part, end),
            Event::Distant(Distant::SharpIcons { host, pictures }) => self.heard_sharp(host, pictures),
            Event::Distant(Distant::Models { window, found }) => self.models_found(window, found),
            Event::Distant(Distant::MenuLate(number)) => engine::menu_ready(number, None),
            Event::Distant(Distant::Shield { shield, at }) => {
                self.shield_busy = false;
                self.shield_at = at.or(self.shield_at);
                if let Some(shield) = shield {
                    crate::guard::arm(shield);
                    self.films_changed();
                }
            }
            Event::Distant(Distant::ProblemSent) => self.problem_sent(),
            Event::Distant(Distant::Update(news)) => self.update_known(news),
            Event::Distant(Distant::Guessed { prefix, text, words }) => self.guessed(&prefix, text, words),
            Event::ToolsOpened(hwnd) => self.tools_opened(hwnd),
            Event::ToolsClosed(hwnd) => self.tools_closed(hwnd),
        }
        self.refresh();
    }

    fn report(&mut self, action: impl FnOnce(&mut Self) -> Result<()>) {
        if let Err(error) = action(self) {
            window::tell(None, &say!("The browser window couldn't be opened. {0}", error.message()));
        }
    }

    fn ui_ready(&mut self, id: WindowId, result: Result<ICoreWebView2Controller>) {
        let environment = self.environment.clone();
        let next = self.waiting.as_ref().filter(|n| n.id == id).map(|n| n.hwnd);
        let Some(hwnd) = next.or_else(|| self.window(id).map(|w| w.hwnd)) else {
            if let Ok(controller) = result {
                unsafe {
                    let _ = controller.Close();
                }
            }
            return;
        };
        let made = result.and_then(|c| engine::setup_interface(&environment, &c, OwnPage::Window(id)).map(|core| (c, core))).map(|ui| {
            // Behind the websites, so that a side panel can show next to them.
            const UNUSUAL: (i32, i32) = (37, 23);
            unsafe {
                let _ = ui.0.SetBounds(RECT { left: 0, top: 0, right: UNUSUAL.0, bottom: UNUSUAL.1 });
            }
            (ui, window::child_of_size(hwnd, UNUSUAL))
        });
        if let Some(waiting) = self.waiting.as_mut().filter(|n| n.id == id) {
            (waiting.ui, waiting.coming) = (made.ok(), false);
            if let Some(((controller, _), _)) = &waiting.ui {
                let (width, height) = window::client_size(hwnd);
                unsafe {
                    let _ = controller.SetBounds(RECT { left: 0, top: 0, right: width, bottom: height });
                }
            }
            return;
        }
        let Some(w) = self.window(id) else { return };
        match made {
            Ok((ui, ui_window)) => {
                w.ui_window = ui_window;
                w.last_layout = None;
                w.ui = Some(ui);
                self.popup.prepare(&environment);
            }
            Err(error) => {
                window::tell(Some(w.hwnd), &say!("The browser window couldn't be opened. {0}", error.message()));
                self.leaves = true;
                self.close_window(id);
            }
        }
    }

    fn tab_ready(&mut self, id: TabId, result: Result<ICoreWebView2Controller>) {
        let environment = self.environment.clone();
        let Some(w) = self.window_of(id) else {
            if let Ok(controller) = result {
                unsafe {
                    let _ = controller.Close();
                }
            }
            return;
        };
        let (window, private, hwnd) = (w.id, w.private, w.hwnd);
        w.last_layout = None;
        let Some((policy, opened)) = w.tabs.iter().find(|t| t.id == id).map(|t| (t.policy.clone(), t.opener.is_some())) else { return };
        let (keeps, watches) = (self.keeps(private), self.settings.watches());
        let folder = self.download_folder();
        // A page that is on its way has its size from the start.
        let going = self.find_tab(id).and_then(|t| t.pending.clone());
        let zoom = self.zooms.of(going.as_ref()).unwrap_or(self.settings.zoom());
        let unchecked = if private { None } else { self.unchecked_extensions() };
        let result = result.and_then(|controller| {
            // The tab may have moved to another window while its view was starting.
            let mut parent = HWND::default();
            unsafe {
                controller.ParentWindow(&mut parent)?;
                if parent != hwnd {
                    controller.SetParentWindow(hwnd)?;
                }
            }
            let core = engine::setup_site(&environment, &controller, id, policy, keeps, watches, opened)?;
            engine::set_profile(&core, folder.as_deref())?;
            if zoom != 100 {
                unsafe {
                    let _ = controller.SetZoomFactor(f64::from(zoom) / 100.0);
                }
            }
            if let Some(list) = unchecked {
                let _ = engine::restore_extensions(&core, list);
            }
            Ok((controller, core))
        });
        let dark = self.dark(private);
        let darken = dark && self.settings.dark_sites();
        if let Some(t) = self.find_tab(id) {
            t.creating = false;
            t.zoomed = going.as_ref().and_then(zoomed_as).map(str::to_owned);
            match result {
                Ok((controller, core)) => unsafe {
                    engine::set_dark(&core, dark);
                    if darken {
                        engine::darken(&core, true);
                    }
                    if let Some(opener) = t.opener.take() {
                        let _ = opener.args.SetNewWindow(&core);
                    } else if let Some(url) = &t.pending {
                        if let Some(script) = t.put_away.as_ref().and_then(crate::events::Place::script) {
                            let _ = engine::before_next(&core, &script);
                        }
                        crate::guard::asked(id, url);
                        crate::guard::open(&core, id, url);
                    }
                    t.controller = Some(controller);
                    t.core = Some(core);
                },
                Err(_) => {
                    t.opener = None;
                    if t.is_web() {
                        t.view = View::Crashed;
                    }
                }
            }
        }
        if let Some(w) = self.window(window).filter(|w| w.active == id && w.tabs.iter().any(|t| t.id == id && t.is_web())) {
            w.focus_page();
        }
    }

    fn warn_insecure(&mut self, tab: TabId, url: Url, after_error: bool) {
        if let Some(t) = self.find_tab(tab) {
            t.policy.borrow_mut().upgrade_failed(url.host_str().unwrap_or_default());
            t.set_upgrade(None);
            t.loading = false;
            t.pending = None;
            t.view = View::Insecure { url, after_error };
        }
    }

    fn finished(&mut self, tab: TabId, id: u64, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS) {
        let Some(t) = self.find_tab(tab) else { return };
        t.sync();
        if t.is_old_news(id) {
            if !ok {
                return;
            }
        } else if ok {
            t.settle();
        }
        if ok {
            if let Some(core) = &t.core {
                let _ = engine::read_article(core, tab, false);
                if t.committed.as_ref().is_some_and(crate::store::is_store) {
                    let _ = engine::help_store(core);
                }
            }
            let Some(url) = t.committed.clone() else { return };
            let title = t.title.clone();
            // The same visit goes on, so it is not a new one.
            let again = t.put_away.take();
            if let (Some(place), Some(core)) = (&again, &t.core) {
                let _ = engine::scroll_to(core, place.at);
            }
            let Some(w) = self.window_of(tab) else { return };
            let private = w.private;
            if !private && again.is_none() && matches!(url.scheme(), "http" | "https")
                && self.history.newest().is_none_or(|p| p.url != url.as_str())
            {
                let saved = self.history.add(entry(&url, title));
                self.check(saved);
            }
            return;
        }
        match status {
            // Our own switch to https, a new address typed meanwhile, or a link that became a download.
            COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED => {
                if t.upgrade.is_none() {
                    t.loading = false;
                    // Nothing came of it, such as an empty answer, so its address must not stay.
                    if status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED {
                        t.pending = None;
                    }
                }
            }
            COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED | COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => {
                t.settle();
            }
            _ => {
                let certificate = matches!(status, COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS);
                // A bad certificate on a name typed without a scheme keeps the engine's stronger warning.
                match t.upgrade.take() {
                    Some(u) if !(u.guessed && certificate) => self.warn_insecure(tab, u.original, true),
                    _ => t.settle(),
                }
            }
        }
    }

    /// Shows a problem with saving instead of hiding it.
    fn check(&mut self, saved: std::io::Result<()>) {
        if let Err(error) = saved {
            self.windows.iter_mut().for_each(|w| w.notice = say!("Changes couldn't be saved: {0}", error));
        }
    }

    /// In focus mode, says that nothing else opens.
    fn refuses(&mut self, window: WindowId) -> bool {
        let Some(w) = self.window(window).filter(|w| w.only.is_some()) else { return false };
        w.send(&json!({ "type": "refused" }));
        true
    }

    fn select(&mut self, window: WindowId, tab: TabId) {
        if self.popup.open().is_some_and(|p| p.window == window && matches!(p.kind, Kind::Accounts { .. } | Kind::FormFill { .. } | Kind::SavePassword { .. })) { self.popup.close(); }
        let Some(w) = self.window(window) else { return };
        if w.only.is_some_and(|only| only != tab) {
            self.refuses(window);
            return;
        }
        if w.active != tab {
            Self::close_find(w);
        }
        w.active = tab;
        // A tab that is opened cannot stay folded away.
        let group = w.tabs.iter().find(|t| t.id == tab).and_then(|t| t.group);
        w.groups.iter_mut().filter(|(id, _)| Some(*id) == group).for_each(|(_, g)| (g.folded, g.away) = (false, false));
        self.wake(window, tab);
        let Some(w) = self.window(window) else { return };
        let Some(t) = w.tab() else { return };
        if t.view == View::Start { w.focus_ui("address") } else { w.focus_page() }
    }

    /// Starts the tab's engine view if it needs one and has none.
    fn wake(&mut self, window: WindowId, tab: TabId) {
        let environment = self.environment.clone();
        let Some(w) = self.window(window) else { return };
        // Nobody has asked for the pages of a profile that is only getting ready.
        if w.aside {
            return;
        }
        let (hwnd, private) = (w.hwnd, w.private);
        let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab) else { return };
        if t.is_web() && t.core.is_none() && !t.creating {
            t.creating = true;
            t.loading = t.pending.is_some();
            let profile = if private { Profile::Private } else { Profile::Normal };
            if engine::create_view(&environment, hwnd, profile, move |r| post(Event::TabReady(tab, r))).is_err() {
                t.creating = false;
                t.view = View::Crashed;
            }
        }
    }

    /// Makes the page of a new tab while its address is still being typed, so that it only has to load then.
    fn prepare_page(&mut self, window: WindowId, tab: TabId) {
        let environment = self.environment.clone();
        // One at a time: each takes memory, and only the newest is likely to be typed in.
        let Some(w) = self.window(window).filter(|w| !w.aside && !w.tabs.iter().any(|t| t.id != tab && matches!(t.view, View::Start) && (t.core.is_some() || t.creating))) else { return };
        let (hwnd, profile) = (w.hwnd, if w.private { Profile::Private } else { Profile::Normal });
        if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab && t.core.is_none() && !t.creating) {
            t.creating = engine::create_view(&environment, hwnd, profile, move |r| post(Event::TabReady(tab, r))).is_ok();
        }
    }

    /// Whether to go easy on this computer.
    fn light(&self) -> bool {
        match self.settings.power() {
            Power::Light | Power::Bare => true,
            Power::Full => false,
            Power::Fitting => !window::in_background() && (window::is_weak() || self.motion() == Motion::Bare),
        }
    }

    /// How much moves. A computer can have plenty of memory and still a small graphics chip.
    fn motion(&self) -> Motion {
        let fits = self.settings.motion(window::motion_guess(), site::now());
        if self.settings.power() == Power::Fitting && !window::in_background() && window::saves_battery() { fits.max(Motion::Less) } else { fits }
    }

    /// The window told how one of its animations came out.
    fn paced(&mut self, smooth: bool) {
        match self.settings.hear_pace(smooth, window::motion_guess(), site::now()) {
            Ok(true) => self.apply_theme(),
            Ok(false) => {}
            Err(e) => self.check(Err(e)),
        }
    }

    fn icon_for(&self, page: &str) -> Option<String> {
        self.icons.get(Url::parse(page).ok()?.host_str()?).map(str::to_owned)
    }

    fn send_icon(&mut self, tab: TabId) {
        if let Some(w) = self.window_of(tab) && let Some(t) = w.tabs.iter().find(|t| t.id == tab) {
            w.send(&json!({ "type": "tab_icon", "id": tab, "icon": t.icon() }));
        }
    }

    /// What the homepage shows besides the search box. Private windows show no visited sites.
    fn send_home(&mut self, window: WindowId) {
        self.sharpen();
        let favorites: Vec<PageEntry> = self.favorites.search("").into_iter().cloned().collect();
        let private = self.window(window).is_none_or(|w| w.private);
        // A private window belongs to no profile, so it shows nothing of one.
        if private {
            if let Some(w) = self.window(window) {
                w.send(&json!({ "type": "home", "sites": [], "room": false, "favorites": [], "ideas": [], "frequent": [], "looked": null }));
            }
            return;
        }
        let mut hosts = hosts(&favorites);
        hosts.extend(self.sites.all().iter().filter_map(|s| Some(Url::parse(&s.url).ok()?.host_str()?.to_owned())));
        let frequent = if !self.settings.show_frequent() { Vec::new() } else { self.history.frequent(8, &hosts) };
        let tile = |p: &PageEntry| json!({ "entry": p, "icon": self.icon_for(&p.url) });
        let sites: Vec<_> = self.sites.all().iter().map(|s| json!({ "entry": { "url": s.url, "title": s.name }, "picture": s.picture, "icon": if s.picture.is_empty() { self.tile_icon(&s.url) } else { Some(s.picture.clone()) } })).collect();
        // Those in no folder were chosen most deliberately. With hundreds the homepage would be a list.
        let (loose, filed): (Vec<_>, Vec<_>) = favorites.iter().partition(|p| p.folder.is_empty());
        let favorites: Vec<_> = loose.into_iter().chain(filed).take(HOME_BOOKMARKS).collect();
        let message = json!({ "type": "home", "sites": sites, "room": self.sites.all().len() < SITES_LIMIT, "favorites": favorites.into_iter().map(tile).collect::<Vec<_>>(), "ideas": self.home_ideas(window),
            "frequent": frequent.iter().map(tile).collect::<Vec<_>>(), "looked": self.looked_today() });
        if let Some(w) = self.window(window) {
            w.send(&message);
        }
    }

    /// Icons tell where someone has been, so only those of favorites and of the homepage stay.
    fn forget_icons(&mut self) {
        let keep: Vec<PageEntry> = self.favorites.search("").into_iter().cloned().collect();
        let mut keep = hosts(&keep);
        keep.extend(self.sites.all().iter().filter_map(|s| Some(Url::parse(&s.url).ok()?.host_str()?.to_owned())));
        let saved = self.icons.keep_only(&keep).and_then(|()| self.sharp.keep_only(&keep));
        self.check(saved);
    }

    fn tab_action(&mut self, tab: TabId, action: TabAction) {
        let Some(w) = self.window_of(tab) else { return };
        let window = w.id;
        let Some(at) = w.tabs.iter().position(|t| t.id == tab) else { return };
        match action {
            TabAction::Pin => {
                let mut moved = w.tabs.remove(at);
                moved.pinned = !moved.pinned;
                moved.group = None;
                let to = pinned(&w.tabs);
                w.tabs.insert(to, moved);
            }
            TabAction::Mute => {
                use windows::core::Interface;
                let t = &mut w.tabs[at];
                if let Some(sound) = t.core.as_ref().and_then(|c| c.cast::<ICoreWebView2_8>().ok()) {
                    unsafe {
                        let _ = sound.SetIsMuted(!t.muted);
                    }
                    t.sync();
                    t.hushed = false;
                }
            }
            TabAction::Reload => {
                self.select(window, tab);
                self.command(window, Command::Reload);
            }
            TabAction::Duplicate => {
                if self.refuses(window) {
                    return;
                }
                let new = self.id();
                let Some(w) = self.window(window) else { return };
                let url = w.tabs[at].page().cloned();
                let mut tab = Tab::new(new, url, w.policy.for_another_tab());
                tab.group = w.tabs[at].group;
                w.tabs.insert((at + 1).max(pinned(&w.tabs)), tab);
                self.select(window, new);
            }
            TabAction::Close => self.close_tab(tab),
            TabAction::CloseOthers | TabAction::CloseRight => {
                let from = if action == TabAction::CloseRight { at + 1 } else { 0 };
                let closing: Vec<TabId> = w.tabs[from..].iter().filter(|t| t.id != tab && !t.pinned && !w.is_away(t)).map(|t| t.id).collect();
                if closing.contains(&w.active) {
                    self.select(window, tab);
                }
                for id in closing {
                    self.close_tab(id);
                }
            }
        }
    }

    fn tab_menu(&mut self, tab: TabId, x: i32, y: i32) {
        let Some(w) = self.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == tab)) else { return };
        let Some(at) = w.tabs.iter().position(|t| t.id == tab) else { return };
        let (t, focused, others) = (&w.tabs[at], w.only.is_some(), w.tabs.iter().any(|t| t.id != tab && !t.pinned && !w.is_away(t)));
        let mut groups = Vec::new();
        if !focused {
            groups.push(vec![line(1, "add", "New tab\tCtrl+T"), line(3, "duplicate", "Duplicate")]);
        }
        let mut this = Vec::new();
        if t.is_web() {
            this.push(line(2, "reload", "Reload\tCtrl+R"));
        }
        this.push(if t.pinned { line(4, "unpin", "Unpin") } else { line(4, "pin", "Pin") });
        if t.core.is_some() {
            this.push(if t.muted { line(5, "unmute", "Unmute") } else { line(5, "mute", "Mute") });
        }
        if !focused && !w.private && let Some(url) = t.page() {
            this.push(if self.sites.all().iter().any(|s| s.url == url.as_str()) { line(13, "home", "Remove from homepage") } else { line(13, "home", "Add to homepage") });
        }
        this.push(line(10, "focus", if focused { "Leave focus mode\tCtrl+Shift+F" } else { "Focus on this tab\tCtrl+Shift+F" }));
        groups.push(this);
        if !focused {
            groups.push(match w.splits.iter().find(|s| s.has(tab)) {
                Some(s) => vec![if s.stacked { line(16, "split", "Put side by side") } else { line(16, "splitDown", "Put one below the other") }, line(15, "ungroup", "Take out of split view")],
                None if tab == w.active => vec![line(14, "split", "Split view with a new tab\tAlt+Shift+N")],
                None => vec![line(14, "split", "Show beside the open tab")],
            });
        }
        if !focused {
            let mut group = vec![line(11, "group", "Add to new group")];
            for (i, (id, g)) in w.groups.iter().enumerate().filter(|(_, (id, _))| t.group != Some(*id)) {
                let _ = id;
                group.push(named(100 + i, "", &say!("Add to {0}", if g.name.is_empty() { tr("Group") } else { g.name.clone() })));
            }
            if !w.private {
                let closed = self.saved_groups.all().iter().filter(|g| !w.groups.iter().any(|(_, open)| open.saved == Some(g.id)));
                group.extend(closed.take(12).map(|g| named(10_000 + g.id, "", &say!("Add to {0}", if g.name.is_empty() { tr("Group") } else { g.name.clone() }))));
            }
            if t.group.is_some() {
                group.push(line(12, "ungroup", "Remove from group"));
            }
            groups.push(group);
        }
        if !focused && !w.private && !self.is_guest() && t.page().is_some() && self.profiles.list.len() > 1 {
            groups.push(self.profiles.list.iter().enumerate().filter(|(_, p)| p.id != self.person).take(8)
                .map(|(i, p)| json!({ "id": 20_000 + i, "face": [p.name, p.color], "label": say!("Move to {0}", p.name) })).collect());
        }
        let mut closing = vec![line(6, "close", "Close\tCtrl+W")];
        if !focused && others {
            closing.push(line(7, "", "Close other tabs"));
        }
        if !focused && w.tabs[at + 1..].iter().any(|t| !t.pinned && !w.is_away(t)) {
            closing.push(line(8, "", "Close tabs to the right"));
        }
        if !focused && !w.private {
            closing.push(line(9, "undo", "Reopen closed tab\tCtrl+Shift+T"));
        }
        groups.push(closing);
        let window = w.id;
        self.open_popup(window, Anchor { x, y, side: Side::Start }, Kind::Tab(tab), json!({ "type": "menu", "groups": groups }));
    }

    fn tab_menu_chosen(&mut self, window: WindowId, tab: TabId, id: usize, anchor: Anchor) {
        let action = match id {
            1 => return self.shortcut(window, Shortcut::NewTab),
            2 => TabAction::Reload,
            3 => TabAction::Duplicate,
            4 => TabAction::Pin,
            5 => TabAction::Mute,
            6 => TabAction::Close,
            7 => TabAction::CloseOthers,
            8 => TabAction::CloseRight,
            9 => return self.shortcut(window, Shortcut::ReopenTab),
            10 => {
                self.select(window, tab);
                return self.shortcut(window, Shortcut::FocusMode);
            }
            11 => return self.new_group(window, tab, anchor),
            12 => return self.set_group(tab, None),
            13 => return self.tab_to_home(window, tab),
            14 => {
                let Some(beside) = self.window(window).map(|w| w.active) else { return };
                return if beside == tab { self.split_open(window, None) } else { self.join(window, tab, parts::Edge { beside, before: false, stacked: false }) };
            }
            15 => return self.split_leave(tab),
            16 => return self.split_turn(tab),
            20_000.. => {
                if let Some(person) = self.profiles.list.get(id - 20_000).map(|p| p.id.clone()) {
                    self.switch_profile(window, &person, Some(tab), None);
                }
                return;
            }
            10_000.. => return self.take_tab(id - 10_000, tab),
            100.. => {
                let group = self.window(window).and_then(|w| w.groups.get(id - 100)).map(|(id, _)| *id);
                if group.is_some() {
                    self.set_group(tab, group);
                    // The tab that is showing keeps its group open.
                    if let Some(active) = self.window(window).map(|w| w.active).filter(|a| *a == tab) {
                        self.select(window, active);
                    }
                }
                return;
            }
            _ => return,
        };
        self.tab_action(tab, action);
    }

    fn navigate(&mut self, window: WindowId, url: Url) {
        let Some(w) = self.window(window) else { return };
        w.notice.clear();
        let id = w.active;
        if let Some(t) = w.tab() {
            t.navigate(url);
        }
        self.select(window, id);
    }

    fn new_tab(&mut self, window: WindowId, url: Option<Url>) {
        if self.refuses(window) {
            return;
        }
        let id = self.id();
        if let Some(w) = self.window(window) {
            let blank = url.is_none();
            w.tabs.push(Tab::new(id, url, w.policy.for_another_tab()));
            self.select(window, id);
            if blank && !self.light() {
                self.prepare_page(window, id);
            }
        }
    }

    fn close_tab(&mut self, id: TabId) {
        let Some(w) = self.window_of(id) else { return };
        let (window, hwnd) = (w.id, w.hwnd);
        if w.in_row() == 1 && w.tabs.iter().any(|t| t.id == id && !w.is_away(t)) {
            return self.close_window(window);
        }
        let ends_focus = w.only == Some(id);
        if self.held.iter().any(|h| h.tab == id) {
            if !self.ask(hwnd, "A download in this tab is waiting for your answer. Close the tab and cancel the download?", "Close tab") {
                return;
            }
            self.held.retain(|h| h.tab != id);
        }
        let Some(w) = self.window(window) else { return };
        if ends_focus {
            w.only = None;
        }
        let private = w.private;
        let Some(at) = w.tabs.iter().position(|t| t.id == id) else { return };
        let partner = w.partner(id);
        let mut tab = w.tabs.remove(at);
        let next = partner.unwrap_or_else(|| w.tabs[at.min(w.in_row().max(1) - 1)].id);
        let was_active = w.active == id;
        tab.set_upgrade(None);
        crate::guard::forget(id);
        engine::forget_frames(id);
        Self::drop_tools(&mut tab);
        if let (false, Some(url)) = (private, tab.page()) {
            self.closed.push(url.to_string(), tab.label());
        }
        if let Some(controller) = tab.controller.take() {
            unsafe {
                if self.downloads.iter().any(|d| d.tab == id && d.active()) {
                    let _ = controller.SetIsVisible(false);
                    if let Some(core) = &tab.core {
                        let _ = core.Navigate(windows::core::w!("about:blank"));
                    }
                    self.finishing.push((window, id, controller));
                } else {
                    let _ = controller.Close();
                }
            }
        }
        if was_active {
            self.select(window, next);
        }
        if ends_focus {
            engine::stay_on(id, Vec::new(), Vec::new());
            self.leave_focus(window);
        }
    }

    fn close_window(&mut self, id: WindowId) {
        let Some(w) = self.windows.iter().find(|w| w.id == id) else { return };
        let (hwnd, private) = (w.hwnd, w.private);
        let busy = |d: &Download| d.active() && d.window == id;
        if self.downloads.iter().any(busy)
            && !self.ask(hwnd, "A download hasn't finished. Close the window and stop the download?", "Close window")
        {
            return;
        }
        self.held.retain(|h| h.window != id);
        for download in self.downloads.iter().filter(|d| busy(d)) {
            unsafe {
                let _ = download.operation.Cancel();
            }
        }
        if self.popup.open().is_some_and(|o| o.window == id) {
            self.popup.close();
        }
        self.helper.window_closed(id);
        self.save_totals();
        self.count_time();
        if self.windows.iter().any(|w| w.id == id && w.work.is_some()) {
            self.count_work(id, 0);
            self.keep_focus();
        }
        // Files stay; the window's list of them does not.
        self.downloads.retain(|d| d.window != id);
        let unseen = self.unshown.take_if(|w| *w == id).is_some();
        if !private && !unseen && !window::in_background() && let Some(now) = window::placement(hwnd) {
            self.placement = Some(now);
            let _ = json_file::save(&self.data_dir.join("window.json"), &self.placement);
        }
        let Some(at) = self.windows.iter().position(|w| w.id == id) else { return };
        let mut w = self.windows.remove(at);
        unsafe {
            for tab in &mut w.tabs {
                tab.set_upgrade(None);
                Self::drop_tools(tab);
                if let Some(controller) = tab.controller.take() {
                    let _ = controller.Close();
                }
            }
            if let Some((controller, _)) = w.ui.take() {
                let _ = controller.Close();
            }
            self.finishing.retain(|(window, _, controller)| {
                if *window == id {
                    let _ = controller.Close();
                }
                *window != id
            });
            let _ = DestroyWindow(hwnd);
        }
        self.tell_others_gone();
    }

    fn close_find(w: &mut Window) {
        w.find = None;
        if let Some(find) = w.tab().and_then(|t| t.find.as_ref()) {
            unsafe {
                let _ = find.Stop();
            }
        }
    }

    /// Runs one engine action on the page in front.
    fn page(&mut self, window: WindowId, action: impl FnOnce(&ICoreWebView2Controller, &ICoreWebView2)) {
        if let Some(t) = self.window(window).and_then(Window::tab)
            && let (Some(controller), Some(core)) = (&t.controller, &t.core)
        {
            action(controller, core);
        }
    }

    /// Like `page`, but only while the website itself is showing.
    fn web_page(&mut self, window: WindowId, action: impl FnOnce(&ICoreWebView2)) {
        if self.window(window).and_then(Window::tab).is_some_and(|t| t.is_web()) {
            self.page(window, |_, core| action(core));
        }
    }

    fn show(&mut self, window: WindowId, view: View) {
        if view.is_own() {
            self.make_room_for(window, &view);
        }
        if let Some(w) = self.window(window) {
            w.notice.clear();
            Self::close_find(w);
            if let Some(t) = w.tab() {
                if !view.is_own() {
                    t.came_from = None;
                }
                t.view = view;
            }
            w.focus_ui("");
        }
    }

    /// The homepage and Dust's own pages give their place to another one. A website keeps its tab, and Dust's page gets one beside it.
    fn make_room_for(&mut self, window: WindowId, view: &View) {
        let asked: Vec<TabId> = self.held.iter().map(|h| h.tab).collect();
        let Some(w) = self.window(window).filter(|w| w.only.is_none()) else { return };
        let from = w.active;
        // The empty tab of a download that waits for an answer closes with that answer, so nothing else goes into it.
        if w.tab().is_none_or(|t| (t.view == View::Start && !asked.contains(&t.id)) || t.is_own()) {
            return;
        }
        // The one that is open already is enough.
        if let Some(there) = w.tabs.iter().find(|t| t.view == *view).map(|t| t.id) {
            return self.select(window, there);
        }
        self.new_tab(window, None);
        if let Some(t) = self.window(window).and_then(Window::tab).filter(|t| t.id != from) {
            t.came_from = Some(from);
        }
    }

    /// Opens a page of Dust's own by its address.
    fn open_own(&mut self, window: WindowId, page: &str, part: &str) {
        let view = match page {
            "settings" => View::Settings,
            "history" => View::History,
            "bookmarks" => View::Favorites,
            "downloads" => View::Downloads,
            "extensions" => View::Extensions,
            "profiles" => View::Profiles,
            "passwords" => View::Passwords,
            "time" => View::Time,
            "shortcuts" => View::Shortcuts,
            _ => View::Start,
        };
        self.show(window, view);
        if let Some(w) = self.window(window).filter(|_| !part.is_empty()) {
            w.send(&json!({ "type": "own_at", "page": page, "part": part }));
        }
    }

    /// Leaves one of our own pages for the website underneath, or the start page.
    fn close_view(&mut self, window: WindowId) {
        let Some(w) = self.window(window) else { return };
        w.notice.clear();
        let id = w.active;
        // A tab that was only there for this page goes with it.
        if let Some(from) = w.tab().filter(|t| t.is_own() && t.committed.is_none() && t.pending.is_none()).and_then(|t| t.came_from).filter(|_| w.in_row() > 1) {
            let there = w.tabs.iter().any(|t| t.id == from);
            self.close_tab(id);
            return if there { self.select(window, from) };
        }
        let Some(w) = self.window(window) else { return };
        if let Some(t) = w.tab() {
            t.view = if t.committed.is_some() || t.pending.is_some() { View::Web } else { View::Start };
        }
        self.select(window, id);
    }

    fn history_step(&mut self, window: WindowId, back: bool) {
        let covered = self.window(window).and_then(Window::tab).is_some_and(|t| !t.is_page() && (t.view != View::Start || t.committed.is_some()));
        if back && covered {
            return self.command(window, Command::InsecureBack);
        }
        if let Some(t) = self.window(window).and_then(Window::tab).filter(|t| t.core.is_some() && !matches!(t.view, View::Failed { .. })) {
            t.view = View::Web;
        }
        if let Some(t) = self.window(window).and_then(Window::tab) {
            t.step(back);
        }
    }

    fn shortcut(&mut self, id: WindowId, shortcut: Shortcut) {
        // Checked first, so that a refused key changes nothing at all, not even full screen.
        let opens = matches!(shortcut, Shortcut::NewTab | Shortcut::ReopenTab | Shortcut::NextTab | Shortcut::PreviousTab | Shortcut::Tab(_)
            | Shortcut::LastTab | Shortcut::MoveTabLeft | Shortcut::MoveTabRight | Shortcut::NewWindow | Shortcut::PrivateWindow | Shortcut::SearchTabs);
        if opens && self.refuses(id) {
            return;
        }
        let Some(w) = self.window(id) else { return };
        let ids: Vec<TabId> = w.tabs.iter().filter(|t| !w.is_away(t)).map(|t| t.id).collect();
        let at = ids.iter().position(|t| *t == w.active).unwrap_or(0);
        // These need the toolbar, which full screen hides.
        if matches!(shortcut, Shortcut::NewTab | Shortcut::FocusAddress | Shortcut::Search | Shortcut::Find) {
            w.wants_fullscreen = false;
        }
        match shortcut {
            Shortcut::NewTab => self.new_tab(id, None),
            Shortcut::CloseTab => self.close_tab(ids[at]),
            Shortcut::ReopenTab => {
                if !w.private && let Some(url) = self.closed.pop().and_then(|u| Url::parse(&u).ok()) {
                    self.new_tab(id, Some(url));
                }
            }
            Shortcut::NextTab | Shortcut::PreviousTab => {
                // Past the tabs that are folded away.
                let hidden = |id: &TabId| w.tabs.iter().any(|t| t.id == *id && w.groups.iter().any(|(g, group)| t.group == Some(*g) && group.hidden()));
                let step = if shortcut == Shortcut::NextTab { 1 } else { ids.len() - 1 };
                let next = (1..=ids.len()).map(|n| ids[(at + n * step) % ids.len()]).find(|id| !hidden(id));
                if let Some(next) = next {
                    self.select(id, next);
                }
            }
            Shortcut::Tab(n) => {
                if let Some(tab) = ids.get(n) {
                    self.select(id, *tab);
                }
            }
            Shortcut::LastTab => self.select(id, ids[ids.len() - 1]),
            Shortcut::MoveTabLeft => self.command(id, Command::MoveTab { id: ids[at], to: at.saturating_sub(1), group: None }),
            Shortcut::MoveTabRight => self.command(id, Command::MoveTab { id: ids[at], to: at + 1, group: None }),
            Shortcut::NewWindow => self.report(|app| app.open_window(false)),
            Shortcut::CloseWindow => self.close_window(id),
            Shortcut::SearchTabs => self.search_tabs(id, None),
            Shortcut::SplitView => self.split_or_not(id),
            // The page of the toolbar knows where its button is.
            Shortcut::Menu => w.send(&json!({ "type": "open_menu" })),
            Shortcut::Reader => {
                if w.tab().is_some_and(|t| t.view == View::Reader) {
                    return self.close_view(id);
                }
                if let Some(t) = w.tab().filter(|t| t.is_web()) && let Some(core) = &t.core {
                    let _ = engine::read_article(core, t.id, true);
                }
            }
            Shortcut::FocusMode => {
                self.switch_focus(id);
            }
            Shortcut::FullScreen => {
                let whole = std::mem::take(&mut w.wants_fullscreen);
                // Leaving the full screen of the window asks the page only when a video of it has the screen as well.
                if whole && !w.tab().is_some_and(|t| t.wants_fullscreen()) {
                    return;
                }
                // The engine gives the screen only to a page that has the keyboard, which may be in the toolbar or a menu.
                if !window::in_background() && let Some(controller) = w.tab().filter(|t| t.is_web()).and_then(|t| t.controller.as_ref()) {
                    let _ = unsafe { controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
                }
                let asked = w.tab().filter(|t| t.is_web()).and_then(|t| t.core.as_ref().map(|core| engine::film_screen(core, t.id)));
                if !matches!(asked, Some(Ok(()))) {
                    w.wants_fullscreen = !whole;
                }
            }
            Shortcut::FocusAddress | Shortcut::Search => w.focus_ui("address"),
            Shortcut::Home => {
                self.show(id, View::Start);
                if let Some(w) = self.window(id) {
                    w.focus_ui("address");
                }
            }
            Shortcut::HardReload => {
                let active = w.tab().is_some_and(|t| t.is_web() && t.core.is_some());
                if !active {
                    return self.command(id, Command::Reload);
                }
                self.page(id, |_, core| {
                    let _ = engine::hard_reload(core);
                });
            }
            Shortcut::Stop => {
                if w.tab().is_some_and(|t| t.is_web() && t.loading) {
                    self.command(id, Command::Stop);
                }
            }
            Shortcut::Print => self.web_page(id, |core| {
                let _ = engine::print(core);
            }),
            Shortcut::SavePage => {
                let tab = self.window(id).map(|w| w.active).unwrap_or_default();
                self.web_page(id, |core| {
                    if engine::save_page(core, tab).is_err() {
                        post(Event::SaveFailed(tab));
                    }
                });
            }
            Shortcut::DevTools => self.toggle_tools(id),
            Shortcut::Favorites => self.show(id, View::Favorites),
            Shortcut::Settings => self.show(id, View::Settings),
            Shortcut::Help => self.show(id, View::Shortcuts),
            Shortcut::ClearData => self.settings_at(id, "clear"),
            Shortcut::Reload => self.command(id, Command::Reload),
            Shortcut::Back => self.history_step(id, true),
            Shortcut::Forward => self.history_step(id, false),
            Shortcut::Find => {
                if w.tab().is_some_and(|t| t.is_web() && t.core.is_some()) {
                    w.find.get_or_insert_default();
                    w.focus_ui("find-text");
                }
            }
            Shortcut::FindNext => self.command(id, Command::FindNext),
            Shortcut::FindPrevious => self.command(id, Command::FindPrevious),
            Shortcut::Favorite if w.private => self.notice(id, &tr("Private windows save nothing, so there are no bookmarks here.")),
            Shortcut::Favorite => {
                if let Some((url, title)) = w.tab().filter(|t| t.is_web()).and_then(|t| Some((t.page()?.clone(), t.label()))) {
                    let saved = self.favorites.toggle(entry(&url, title));
                    self.check(saved);
                    self.send_bookmarks();
                }
            }
            Shortcut::History => self.show(id, View::History),
            Shortcut::Downloads => self.show(id, View::Downloads),
            Shortcut::TaskManager => self.command(id, Command::Panel { name: Some(Panel::Tasks) }),
            Shortcut::PrivateWindow => self.report(|app| app.open_window(true)),
            Shortcut::NextProfile | Shortcut::Profile(_) => {
                self.reload_profiles();
                let list = &self.profiles.list;
                let at = match shortcut {
                    Shortcut::Profile(n) => n,
                    _ => list.iter().position(|p| p.id == self.person).map_or(0, |at| (at + 1) % list.len()),
                };
                if let Some(person) = list.get(at).map(|p| p.id.clone()) {
                    self.switch_profile(id, &person, None, None);
                }
            }
            Shortcut::ZoomIn => self.zoom(id, 1.1),
            Shortcut::ZoomOut => self.zoom(id, 1.0 / 1.1),
            Shortcut::ZoomReset => self.zoom(id, 0.0),
        }
    }

    fn zoom(&mut self, window: WindowId, factor: f64) {
        let usual = self.settings.zoom();
        let Some(w) = self.window(window) else { return };
        let private = w.private;
        // In a new tab the size may be changed before its first page is there.
        let Some((page, controller)) = w.tab().and_then(|t| Some((t.committed.clone().filter(|p| zoomed_as(p).is_some()).or_else(|| t.pending.clone()), t.controller.clone()?))) else { return };
        let mut now = 1.0;
        let _ = unsafe { controller.ZoomFactor(&mut now) };
        let size = step(now, factor, usual);
        let _ = unsafe { controller.SetZoomFactor(f64::from(size.unwrap_or(usual)) / 100.0) };
        // A private window leaves nothing behind.
        let Some(page) = page.filter(|p| !private && zoomed_as(p).is_some()) else { return };
        let saved = self.zooms.set(&page, size);
        self.check(saved);
        // The other tabs of the site follow.
        for t in self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs).filter(|t| t.committed.as_ref().and_then(zoomed_as) == zoomed_as(&page)) {
            t.set_zoom(size.unwrap_or(usual));
        }
    }

    /// Gives a page the size that its site has, when the tab came from another site.
    fn zoom_arrived(&mut self, tab: TabId) {
        let Some(t) = self.find_tab(tab) else { return };
        let Some(page) = t.committed.clone() else { return };
        let site = zoomed_as(&page).map(str::to_owned);
        if t.zoomed == site {
            return;
        }
        t.zoomed = site;
        let size = self.zooms.of(Some(&page)).unwrap_or(self.settings.zoom());
        if let Some(t) = self.find_tab(tab) {
            t.set_zoom(size);
        }
    }

    /// Opens the popup in the colours of its window.
    fn open_popup(&mut self, window: WindowId, anchor: Anchor, kind: Kind, mut content: serde_json::Value) {
        let Some(w) = self.window(window) else { return };
        let (hwnd, private) = (w.hwnd, w.private);
        self.paint(&mut content, private);
        self.popup.show(window, hwnd, anchor, kind, content);
    }

    fn popup(&mut self, command: PopupCommand) {
        match command {
            PopupCommand::Ready => {
                self.popup.loaded();
                if self.waiting.is_some() { self.popup.rest(true); }
                if self.waiting.is_some() {
                    self.popup.rest(true);
                }
            }
            PopupCommand::Drawn { turn } => self.popup.drawn(turn),
            PopupCommand::Size { turn, width, height, shape } => self.popup.measured(turn, width.clamp(1, 4000), height.clamp(1, 4000), shape),
            PopupCommand::Left => self.popup.left(),
            PopupCommand::Close => {
                self.popup.close();
            }
            PopupCommand::CloseTab { turn, id } => {
                let Some((window, anchor)) = self.popup.current(turn).filter(|o| matches!(o.kind, Kind::Tabs(_))).map(|o| (o.window, o.anchor)) else { return };
                let last = self.window(window).is_some_and(|w| w.in_row() == 1 && w.tabs.iter().any(|t| t.id == id));
                self.close_tab(id);
                if !last {
                    self.search_tabs(window, Some(anchor));
                }
            }
            PopupCommand::File { turn, id, act } => self.file_pressed(turn, id, &act),
            PopupCommand::Crashed => {
                problems::tell(What::Window, "popup", 0);
                self.popup.start_again();
            }
            PopupCommand::Problem { place, ms } => problems::from_page(&place, ms),
            PopupCommand::Edit { turn, name, color } => self.edited(turn, name, color),
            PopupCommand::FormRemove {turn,id} => self.form_remove(turn,id),
            PopupCommand::SavePassword { turn, user, allow, never } => {
                if let Some(open) = self.popup.chosen(turn) {
                    if let Kind::SavePassword {tab, prompt, mut typed} = open.kind {
                        let Some(t) = self.find_tab(tab) else { return };
                        if !t.prompts.iter().any(|(id, _)| *id == prompt) { return; }
                        t.prompts.retain(|(id, _)| *id != prompt);
                        typed.user = user.chars().take(200).collect();
                        self.keep_password(open.window, typed, allow, never);
                    }
                }
            }
            PopupCommand::Focus { turn, goal, minutes, stay, hush, plain, rounds } => {
                if let Some(open) = self.popup.chosen(turn).filter(|o| matches!(o.kind, Kind::Focus)) {
                    self.start_focus(open.window, &goal, minutes, stay, hush, plain, rounds);
                    if let Some(w) = self.window(open.window) {
                        w.focus_page();
                    }
                }
            }
            PopupCommand::Choose { turn, id } => {
                if self.switched_in_site(turn, id) || self.pressed_in_focus(turn, id) {
                    return;
                }
                // Zooming keeps the menu open, to press it again.
                if let Some((window, anchor)) = self.popup.open().filter(|o| matches!(o.kind, Kind::Main(_)) && (6..=8).contains(&id)).map(|o| (o.window, o.anchor)) {
                    self.menu_chosen(window, id, &[], anchor);
                    return self.menu(window, anchor);
                }
                // Pins can be set one after the other.
                if self.pinned_in_menu(id) {
                    return;
                }
                let Some(open) = self.popup.chosen(turn) else { return };
                // Back to the page, unless what was chosen wants it elsewhere. Copy and paste need it there first.
                if let Some(w) = self.window(open.window).filter(|_| !matches!((&open.kind, id), (Kind::Suggestions(..), _) | (Kind::Main(_), 4 | 11))) {
                    w.focus_page();
                    if matches!((&open.kind, id), (Kind::Page(_), _) | (Kind::Main(_), 45..=48)) {
                        w.move_focus();
                    }
                }
                match open.kind {
                    // Its buttons say themselves what they do.
                    Kind::Files { .. } => {}
                    Kind::Main(links) => self.menu_chosen(open.window, id, &links, open.anchor),
                    Kind::Tab(tab) => self.tab_menu_chosen(open.window, tab, id, open.anchor),
                    Kind::Group(group) => self.group_menu_chosen(open.window, group, id, open.anchor),
                    Kind::Carry(which, copy) => self.carry_chosen(open.window, which, (if copy { 30_000 } else { 20_000 }) + id, open.anchor),
                    Kind::Kept(group) => self.kept_menu_chosen(open.window, group, id, open.anchor),
                    Kind::Peek(picks) | Kind::Groups(picks) => self.kept_chosen(open.window, &picks, id),
                    Kind::Bookmark(url) => self.favorite_menu_chosen(open.window, url, id),
                    Kind::More(names) => {
                        if let (Some(w), Some(name)) = (self.window(open.window), names.get(id)) {
                            w.send(&json!({ "type": "press", "name": name }));
                        }
                    }
                    Kind::Other(person) => self.person_menu_chosen(open.window, &person, id),
                    Kind::Person => self.menu_chosen(open.window, id, &[], open.anchor),
                    Kind::Page(menu) => self.page_menu_chosen(open.window, *menu, id),
                    Kind::Code(url) => self.copy_link(open.window, Some(url)),
                    Kind::Extensions(list) => self.extensions_menu_chosen(open.window, &list, id, open.anchor),
                    Kind::Button(name) => self.button_menu_chosen(open.window, &name, id, open.anchor),
                    Kind::Buttons | Kind::Extension => {}
                    Kind::Site(tab, site) => self.site_chosen(open.window, tab, &site, id),
                    Kind::Focus => if id == 1 {
                        self.leave_focus(open.window);
                    },
                    Kind::Accounts { tab, context, site } => self.account_chosen(open.window, tab, context, &site, id),
                    Kind::FormFill {tab, context, site, key} => self.form_chosen(tab, context, &site, &key, id),
                    Kind::SavePassword { .. } => {},
                    Kind::Suggestions(typed, found) => self.pick(open.window, &typed, &found, id),
                    Kind::Tabs(closed) => self.tab_list_chosen(open.window, &closed, id),
                    Kind::Question => {}
                    Kind::Frame => self.frame_chosen(open.window, id, open.anchor),
                    Kind::WindowName => {}
                    Kind::Tile(url) => self.tile_chosen(open.window, url, id),
                }
            }
        }
    }

    fn keys_changed(&mut self) {
        let saved = crate::shortcuts::save(&self.data_dir);
        self.check(saved);
        let keys = crate::shortcuts::describe();
        self.windows.iter().filter(|w| w.ready).for_each(|w| w.send(&keys));
    }

    fn paint(&self, content: &mut serde_json::Value, private: bool) {
        content["dark"] = self.dark(private).into();
        content["private"] = private.into();
        content["colors"] = json!(self.colors(private));
        content["hints"] = crate::shortcuts::describe()["hints"].clone();
        content["corners"] = self.look.style.corners.into();
        let motion = self.motion();
        content["light"] = (motion != Motion::Full).into();
        content["bare"] = (motion == Motion::Bare).into();
        content["font"] = self.look.style.font.as_str().into();
    }

    fn ask(&mut self, owner: HWND, question: &str, yes: &str) -> bool {
        let private = self.windows.iter().any(|w| w.hwnd == owner && w.private);
        let mut content = json!({});
        self.paint(&mut content, private);
        self.popup.ask(owner, content, &tr(question), &tr(yes))
    }

    fn go_to_tab(&mut self, tab: TabId) {
        let Some((window, hwnd)) = self.window_of(tab).map(|w| (w.id, w.hwnd)) else { return };
        self.select(window, tab);
        if !window::in_background() {
            window::bring_forward(hwnd);
        }
    }

    /// The tabs that may be offered in a window: private and normal windows never show each other's.
    fn tabs_for(&self, window: WindowId) -> Vec<&Tab> {
        let Some(w) = self.windows.iter().find(|w| w.id == window) else { return Vec::new() };
        self.windows.iter().filter(|other| other.private == w.private && w.only.is_none()).flat_map(|w| &w.tabs).collect()
    }

    fn search_tabs(&mut self, window: WindowId, below: Option<Anchor>) {
        let Some(w) = self.windows.iter().find(|w| w.id == window) else { return };
        let anchor = below.unwrap_or(Anchor { x: window::client_size(w.hwnd).0 / 2, y: w.chrome_height + window::top_strip(w.hwnd) + window::scaled(w.hwnd, 8), side: Side::Center });
        let active = w.active;
        let tabs: Vec<_> = self.tabs_for(window).into_iter().map(|t| json!({
            "id": t.id, "title": t.label(), "detail": t.page().map(display_host), "image": t.icon(), "active": t.id == active,
        })).collect();
        let closed: Vec<_> = if w.private || w.only.is_some() { Vec::new() } else { self.closed.newest().take(8).collect() };
        let rows: Vec<_> = closed.iter().map(|c| json!({ "title": c.title, "image": self.icon_for(&c.url), "detail": Url::parse(&c.url).map(|u| display_host(&u)).unwrap_or_default(),
            "at": c.at.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) })).collect();
        let urls = closed.iter().map(|c| c.url.clone()).collect();
        let content = json!({ "type": "tabs", "tabs": tabs, "closed": rows, "side": self.look.side_tabs, "twice": w.twice().len(), "sites": w.of_one_site().len(), "tidy": w.only.is_none() });
        self.open_popup(window, anchor, Kind::Tabs(urls), content);
    }

    fn tab_list_chosen(&mut self, window: WindowId, closed: &[String], id: usize) {
        match id {
            TURN_TABS => {
                self.look.side_tabs = !self.look.side_tabs;
                // Where the lines begin, for a language that is written from the right.
                self.look.tabs_right |= from_right();
                self.save_look();
            }
            GROUP_TABS => self.group_by_site(window),
            CLOSE_TWICE => {
                let twice = self.window(window).map(|w| w.twice()).unwrap_or_default();
                twice.into_iter().for_each(|tab| self.close_tab(tab));
            }
            CLOSED_TABS.. => if let Some(url) = closed.get(id - CLOSED_TABS) && !self.refuses(window) && let Ok(page) = Url::parse(url) {
                self.closed.take(url);
                self.new_tab(window, Some(page));
            },
            tab => self.go_to_tab(tab),
        }
    }

    /// Puts tabs of the same site into a group with its name.
    fn group_by_site(&mut self, window: WindowId) {
        for (site, tabs) in self.window(window).map(|w| w.of_one_site()).unwrap_or_default() {
            let new = self.id();
            let Some(w) = self.window(window) else { return };
            let group = w.groups.iter().find(|(_, g)| g.name == site).map(|(id, _)| *id).unwrap_or_else(|| {
                let color = GROUP_COLORS.iter().skip(1).find(|c| !w.groups.iter().any(|(_, g)| g.color == **c)).unwrap_or(&GROUP_COLORS[0]);
                w.groups.push((new, Group::new(&site, color)));
                new
            });
            tabs.into_iter().for_each(|tab| self.set_group(tab, Some(group)));
        }
    }

    /// Puts tabs to sleep that nobody has used for a while. Pinned ones, and ones with sound or a download, stay awake.
    fn nap(&mut self) {
        self.open_for_news();
        if !self.settings.sleep_tabs() {
            return;
        }
        let after = self.rests().0;
        // A page that sleeps cannot tell anything.
        let awake = self.waiting_for_news();
        let crowd = self.too_many();
        for t in self.windows.iter().flat_map(|w| &w.tabs) {
            if !awake.contains(&t.id) && !t.asleep && !t.pinned && !t.playing && !t.loading && (crowd.contains(&t.id) || t.hidden.is_some_and(|since| since.elapsed() >= after))
                && !self.downloads.iter().any(|d| d.tab == t.id && d.active())
                && let Some(core) = &t.core
            {
                let _ = engine::sleep(core, t.id);
            }
        }
        self.close_sleeping();
    }

    /// How many pages may be open at the same time, by the memory this computer has. More tabs than that are fine: their pages open when somebody looks.
    fn most_pages(&self) -> usize {
        if let Some(most) = window::test_setting("BROWSER_TEST_PAGES") {
            return most as usize;
        }
        let most = (window::memory_built() * 3).clamp(10, 64) as usize;
        match self.motion() {
            Motion::Bare => 6,
            _ if self.light() => most.min(16),
            _ if self.settings.power() == Power::Full => most * 2,
            _ => most,
        }
    }

    /// The pages above that number, those first that nobody has seen for the longest time.
    fn too_many(&self) -> HashSet<TabId> {
        let most = self.most_pages();
        let open: Vec<_> = self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs).filter(|t| t.core.is_some()).collect();
        if open.len() <= most {
            return HashSet::new();
        }
        // It takes a moment until they are asleep and then closed, and loading ones have to arrive first.
        crate::events::wake_once(crate::events::CROWD_TIMER, if window::in_background() { 500 } else { 15_000 });
        let just_now = if window::in_background() { Duration::from_millis(500) } else { SEEN_JUST_NOW };
        let mut unseen: Vec<_> = open.iter().filter(|t| !t.pinned).filter_map(|t| Some((t.hidden?, t.id))).filter(|(since, _)| since.elapsed() >= just_now).collect();
        unseen.sort();
        unseen.into_iter().take(open.len() - most).map(|(_, id)| id).collect()
    }

    /// How long a page is out of sight before it sleeps, and before it is closed. The less memory there is, the sooner.
    fn rests(&self) -> (Duration, Duration) {
        // Somebody pressed the button. The pages need a moment to fall asleep.
        if self.freeing.is_some_and(|since| since.elapsed() < Duration::from_secs(15)) {
            return (Duration::ZERO, Duration::ZERO);
        }
        let minutes = |n: u64| Duration::from_secs(n * 60);
        let chosen = minutes(self.settings.sleep_after().into());
        let (sleep, away) = match self.motion() {
            Motion::Bare => (chosen.min(minutes(1)), minutes(2)),
            _ if self.light() => (chosen.min(minutes(3)), minutes(8)),
            _ if self.settings.power() == Power::Full => (chosen, minutes(120)),
            _ => (chosen, PUT_AWAY_AFTER),
        };
        // Behind another profile none of the tabs is about to be opened.
        let sleep = if self.is_behind() { sleep.min(minutes(1)) } else { sleep };
        let (sleep, away) = match () {
            _ if window::in_background() => (sleep, away),
            _ if window::memory_is_critical() => (sleep.min(Duration::from_secs(20)), away.min(Duration::from_secs(30))),
            _ if window::memory_is_short() => (sleep.min(minutes(1)), away.min(HURRIED)),
            _ => (sleep, away),
        };
        (window::test_setting("BROWSER_TEST_SLEEP_MS").map_or(sleep, Duration::from_millis), window::test_setting("BROWSER_TEST_PUT_AWAY_MS").map_or(away, Duration::from_millis))
    }

    /// The tabs whose pages may be closed now. A sleeping page still keeps nearly all of its memory, so after a while it goes,
    /// but only if nothing is lost by it. The engine forgets a private visit as soon as no page of it is left, so private ones stay.
    fn leaving_pages(&self) -> Vec<TabId> {
        let after = self.rests().1;
        let crowd = if self.settings.sleep_tabs() { self.too_many() } else { HashSet::new() };
        self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs)
            .filter(|t| !t.pinned && t.loses_nothing() && (crowd.contains(&t.id) || t.hidden.is_some_and(|since| since.elapsed() >= after)) && !self.downloads.iter().any(|d| d.tab == t.id && d.active()))
            .map(|t| t.id).collect()
    }

    /// Closes pages that slept for long, once the engine has said how much each of them takes.
    fn close_sleeping(&mut self) {
        if self.weighing.is_some_and(|since| since.elapsed() < Duration::from_secs(10)) || self.leaving_pages().is_empty() {
            return;
        }
        self.weighing = Some(Instant::now());
        if engine::weigh(&self.environment, |weights| post(Event::Weighed(weights))).is_err() {
            self.weighed(&Weights::default());
        }
    }

    fn weighed(&mut self, weights: &Weights) {
        self.weighing = None;
        // One may have been opened meanwhile, so they are looked for again.
        for tab in self.leaving_pages() {
            if let Some(t) = self.find_tab(tab) {
                t.put_away(weights);
            }
        }
    }

    /// Tells the settings how much memory Dust takes, and how much its closed pages freed.
    fn say_memory(&mut self, window: WindowId) {
        let Some(core) = self.window(window).and_then(|w| w.ui.as_ref().map(|(_, core)| core.clone())) else { return };
        let away: Vec<u64> = self.windows.iter().flat_map(|w| &w.tabs).filter(|t| t.put_away.is_some()).map(|t| t.freed).collect();
        let (closed, freed) = (away.len(), away.iter().sum::<u64>());
        let _ = engine::weigh(&self.environment, move |weights| {
            let said = json!({ "type": "memory", "used": weights.all >> 20, "closed": closed, "freed": freed >> 20 });
            let _ = unsafe { core.PostWebMessageAsJson(&HSTRING::from(said.to_string())) };
        });
    }

    fn article(&mut self, tab: TabId, article: Option<Article>, show: bool) {
        let Some(t) = self.find_tab(tab) else { return };
        t.readable = article.is_some();
        if !show || !t.is_web() {
            return;
        }
        t.article = article;
        let found = t.article.is_some();
        let Some(id) = self.window_of(tab).filter(|w| w.active == tab).map(|w| w.id) else { return };
        if found { self.show(id, View::Reader) } else { self.notice(id, "This page has no article to show in the reader view.") }
    }

    fn command(&mut self, id: WindowId, command: Command) {
        let environment = self.environment.clone();
        if let Command::Answer { id: held, allow, .. } = command && self.held.iter().any(|h| h.id == held) {
            return self.answer_held(held, allow);
        }
        if let Some(next) = self.waiting.as_mut().filter(|n| n.id == id) {
            if matches!(command, Command::Ready) {
                next.loaded = Some(Instant::now());
                if let Some(((controller, _), _)) = &next.ui {
                    unsafe {
                        let _ = controller.SetIsVisible(false);
                    }
                }
            }
            return;
        }
        let Some(w) = self.window(id) else { return };
        let hwnd = w.hwnd;
        match command {
            Command::Problem { place, ms } => problems::from_page(&place, ms),
            Command::Ready => {
                // The page starts again when the language changes. The window itself stays as it is then.
                crate::update::started();
                if let Some(began) = self.began.take() {
                    problems::started(began);
                }
                let Some(w) = self.window(id) else { return };
                if let Some((_, page)) = &w.ui {
                    crate::guard::learn_name(page);
                }
                let again = std::mem::replace(&mut w.ready, true);
                window::started(hwnd);
                w.last_state.clear();
                w.last_layout = None;
                let (active, maximize) = (w.active, w.maximize);
                let tabs: Vec<TabId> = w.tabs.iter().map(|t| t.id).collect();
                self.refresh();
                tabs.into_iter().for_each(|tab| self.send_icon(tab));
                self.popup.prepare(&environment);
                self.send_bookmarks();
                self.window(id).into_iter().for_each(|w| w.send(&crate::shortcuts::describe()));
                self.send_extension_pictures();
                if !again {
                    let arrival = if self.windows.iter().any(|w| w.id == id && !w.private) { self.arriving.take() } else { None };
                    match &arrival {
                        Some(Arrival { beside: Some(at), from, .. }) => window::show_beside(hwnd, *from, *at),
                        Some(a) => window::show_instead(hwnd, maximize, a.from),
                        // Without another profile's window to replace, it has been showing since it was made.
                        None => {}
                    }
                    self.select(id, active);
                    if let Some(a) = arrival {
                        self.open_arrived(id, a.url);
                        if a.group {
                            self.group_arrived(id);
                        }
                        window::say_taken(a.from, a.beside.is_some());
                    }
                    self.show_news_once(id);
                    self.bring_as_asked(id);
                    // The housekeeping timer runs once a minute. Prepare the most
                    // recently used profile as soon as the first interface is ready,
                    // while still respecting stay-ready and memory limits.
                    crate::warm_profiles_soon();
                }
            }
            Command::TabList { x, y } => if !self.popup.just_left() {
                self.search_tabs(id, Some(Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start }));
            },
            Command::ProfileCarry { x, y } => self.carry_profile(id, x, y),
            Command::ChromeHeight { height, panel, side, rest } => {
                w.side_width = side.clamp(0, 1000);
                w.side_rest = rest.unwrap_or(side).clamp(0, w.side_width);
                w.chrome_height = height.clamp(0, 1000);
                w.panel_width = panel.clamp(0, 4000);
            }
            Command::SetLook { look } => self.set_look(*look),
            Command::SetBackground { picture } => self.set_background(picture),
            Command::SaveTheme { name } => self.save_theme(&name),
            Command::WearTheme { name } => self.wear_theme(&name),
            Command::SharpIcon { host, picture } => self.keep_sharp(host, picture),
            Command::Background => self.send_background(id),
            Command::Panel { name } => {
                let name = name.filter(|_| w.panel != name);
                self.set_panel(id, name);
            }
            Command::ShowView { name } => {
                self.reload_profiles();
                self.show(id, match name { OwnView::Extensions => View::Extensions, OwnView::Profiles => View::Profiles, OwnView::Passwords => View::Passwords, OwnView::Time => View::Time });
            }
            Command::CopyLink => self.copy_link(id, None),
            Command::NoticeDone => w.notice.clear(),
            Command::OpenBehind { url } => {
                let new = self.id();
                if self.refuses(id) {
                    return;
                }
                let url = Url::parse(&url).ok().filter(|u| matches!(u.scheme(), "http" | "https"));
                if let (Some(url), Some(w)) = (url, self.window(id)) {
                    w.tabs.push(Tab::new(new, Some(url), w.policy.for_another_tab()));
                    self.wake(id, new);
                }
            }
            Command::RenameFavorite { url, title } => self.rename_favorite(&url, &title),
            Command::FavoriteMenu { url, x, y } => self.favorite_menu(id, url, x, y + window::top_strip(hwnd)),
            Command::KeptPress { group } => self.press_group(id, group),
            Command::KeptPeek { group, x, y } => self.peek_group(id, group, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start }),
            Command::KeptPeekEnd => self.popup.peek_over(),
            Command::KeptList { x, y } => if !self.popup.just_left() {
                self.list_groups(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start });
            },
            Command::KeptMenu { group, x, y } => self.kept_menu(id, group, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start }),
            Command::KeptTake { group, id: tab } => self.take_tab(group, tab),
            Command::FoldGroup { group } => self.fold_group(id, group),
            Command::GroupMenu { group, x, y } => self.group_menu(id, group, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start }),
            Command::Media => self.ask_media(id),
            Command::MediaAction { id: tab, action, value } => self.media_action(id, tab, action, value),
            Command::GoToTab { id: tab } => {
                if self.tabs_for(id).iter().any(|t| t.id == tab) {
                    self.go_to_tab(tab);
                }
            }
            Command::SetPasswords { on } => {
                let saved = self.settings.set_save_passwords(on);
                self.check(saved);
            }
            Command::SetAutofill { on } => {
                let saved = self.settings.set_autofill(on);
                self.check(saved);
                self.apply_keeps();
            }
            Command::ForgetPasswords => {
                if self.ask(hwnd, "Delete all saved passwords? This can't be undone.", "Delete passwords") {
                    let saved = self.passwords.clear();
                    self.check(saved);
                    // Older versions of Dust left them to the engine.
                    self.forget(Cleared::Passwords);
                    self.send_passwords(id);
                }
            }
            Command::KeyListen { on } => crate::shortcuts::listen(on),
            Command::KeySet { name, key, ctrl, shift, alt, take } => match crate::shortcuts::give(&name, (key, ctrl, shift, alt), take) {
                Given::Yes => self.keys_changed(),
                Given::Taken { keys, by } => w.send(&json!({ "type": "key_refused", "name": name, "keys": keys, "by": tr(by) })),
                Given::No(why) => w.send(&json!({ "type": "key_refused", "name": name, "why": why })),
            },
            Command::KeyClear { name } => {
                crate::shortcuts::clear(&name);
                self.keys_changed();
            }
            Command::KeyReset { name } => {
                crate::shortcuts::reset(name.as_deref());
                self.keys_changed();
            }
            Command::Keys => w.send(&crate::shortcuts::describe()),
            Command::Passwords => self.send_passwords(id),
            Command::PasswordReview => self.review_password(id),
            Command::PasswordShow { id: login } => self.wish(id, keeper::Wish::Show(login)),
            Command::PasswordCopy { id: login } => self.wish(id, keeper::Wish::Copy(login)),
            Command::PasswordRemove { id: login } => self.forget_password(id, login),
            Command::PasswordsImport => self.import_passwords(id),
            Command::PasswordsChromePath => if let Some(hwnd) = self.window(id).map(|w| w.hwnd) {
                if window::copy_text(hwnd, "chrome://password-manager/settings") {
                    self.notice(id, "Address copied. Paste it into Chrome's address bar, not Dust's.");
                }
            },
            Command::BringLook => self.bring_look(),
            Command::Bring(wanted) => self.bring_in_from(wanted),
            Command::BringFile => self.bring_file(id),
            Command::BringPasswords { source, apart, leave_out } => self.bring_passwords(id, source, apart, &leave_out),
            Command::BringUndo { at, from } => self.bring_undo(id, at, &from),
            Command::PasswordUser { id: login } => if let Some(user) = self.passwords.get(login).map(|l| l.user.clone()) {
                if window::copy_text(hwnd, &user) {
                    self.notice(id, "Name copied.");
                }
            },
            Command::PasswordPut { id: login, site, user, secret } => self.put_password(id, login, &site, user.trim(), secret.as_deref().filter(|s| !s.is_empty())),
            Command::PasswordMake { length, digits, signs } => {
                let made = browser_core::passwords::make(length, digits, signs, crate::seal::random);
                w.send(&json!({ "type": "made", "text": made }));
            }
            Command::PasswordsCheck => self.wish(id, keeper::Wish::Check),
            Command::PasswordsLeaks => self.wish(id, keeper::Wish::Leaks),
            Command::PasswordsExport { secret } => self.wish(id, keeper::Wish::Export(secret)),
            Command::PasswordsUnlock { secret } => self.unlock_passwords(id, &secret),
            Command::PasswordVisit { id: login } => if let Some(url) = self.passwords.get(login).and_then(|l| Url::parse(&l.site).ok()) {
                self.new_tab(id, Some(url));
            },
            Command::SetFillAsks { on } => {
                let saved = self.settings.set_fill_asks(on);
                self.check(saved);
            }
            Command::PasskeysOpen => window::passkeys(hwnd),
            Command::PasswordsAgain { site } => {
                let saved = self.passwords.set_never(&site, false);
                self.check(saved);
                self.send_passwords(id);
            }
            Command::ShieldUpdate => self.prepare_shield(true),
            Command::Update(command) => self.update_command(id, command),
            Command::AdsFree { site } => self.free_address(id, &site),
            Command::Filters => self.send_filters(id),
            Command::SetFilters { text } => self.set_filters(id, &text),
            Command::AdsOff { host } => {
                let saved = self.settings.set_ads_on(&host, false);
                self.check(saved);
                self.set_guard();
            }
            Command::ForgetAutofill => {
                if self.ask(hwnd, "Delete the names, addresses and other form entries Dust has saved? This can't be undone.", "Delete entries") {
                    let result = self.forms.clear();
                    if result.is_ok() { self.forget(Cleared::Autofill); }
                    self.check(result);
                }
            }
            Command::ExtensionAdd { folder } => self.add_extension(id, folder),
            Command::StoreAdd => self.add_from_store(id, None),
            Command::ExtensionUpdate { id: extension } => self.add_from_store(id, Some(extension)),
            Command::OpenStore => self.new_tab(id, Url::parse("https://chromewebstore.google.com/category/extensions").ok()),
            Command::ExtensionsMenu { x, y } => {
                if !self.popup.just_left() {
                    self.extensions_menu(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::End });
                }
            }
            Command::ToolbarMenu { name, x, y } => {
                let anchor = Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start };
                match name {
                    Some(name) => self.button_menu(id, name, anchor),
                    None => self.buttons_menu(id, anchor),
                }
            }
            Command::PinButton { name, on } => {
                if on && self.is_off(&name) {
                    return self.notice(id, &tr("Switch the extension on first. One that is off can't be in the toolbar."));
                }
                self.look.pin(&name, on);
                self.save_look();
            }
            Command::PlaceButton { name, to } => {
                let mut look = self.look.clone();
                look.place(&name, to);
                self.set_look(look);
            }
            Command::Parts(command) => self.parts_command(id, command),
            Command::ToolsSize { size } => self.size_tools(id, size),
            Command::PageWidth { width } => {
                if let Some(t) = w.tab().filter(|t| t.tools.is_some()) {
                    t.page_width = width.map(|w| w.clamp(240, 4000));
                }
            }
            Command::ToolsSide { side } => self.place_tools(id, side),
            Command::ToolsClose => {
                if let Some(tools) = w.tab().and_then(|t| t.tools.as_ref()) {
                    tools.close();
                }
            }
            Command::ExtensionSites { id: extension, sites } => self.limit_extension(id, &extension, &sites),
            Command::ExtensionOn { id: extension, on } => self.switch_extension(extension, on),
            Command::ExtensionRemove { id: extension } => self.remove_extension(id, extension),
            Command::ExtensionOpen { id: extension, page, x, y } => {
                let anchor = x.zip(y).map(|(x, y)| Anchor { x, y, side: Side::End });
                self.open_extension(id, &extension, page, anchor);
            },
            Command::ProfileMenu { x, y } => {
                if !self.popup.just_left() {
                    self.profile_menu(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::End });
                }
            }
            Command::ProfileAdd { name, color, open } => self.add_profile(id, &name, &color, open),
            Command::ProfileEdit { id: person, name, color } => self.edit_profile(&person, &name, &color),
            Command::ProfileOpen { id: person } => self.open_profile(id, &person),
            Command::ProfileClose { id: person } => self.close_profile(id, &person),
            Command::ProfileSwitch { id: person } => self.switch_profile(id, &person, None, None),
            Command::ProfilePlace { id: person, to } => {
                self.change_profiles(|p| p.place(&person, to));
                self.fill_taskbar();
            }
            Command::ProfileTear { id: person, x, y } => self.tear_profile(id, &person, x, y),
            Command::ProfileOver { id: person, at } => self.profile_over(id, &person, at),
            Command::ProfileCopy { from, parts } => self.copy_from_profile(id, &from, &parts),
            Command::NoticeTry => self.try_notice(),
            Command::NoticeHear { tune } => if let Some(tune) = browser_core::tunes::chosen(true, self.settings.notice_tune(), &tune) {
                window::chime(tune);
            },
            Command::FilesMenu { x, y, asked } => self.files_menu(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::End }, asked),
            Command::MoreMenu { names, labels, x, y } => {
                if !self.popup.just_left() {
                    let lines: Vec<_> = names.iter().zip(&labels).enumerate().map(|(i, (name, label))| json!({ "id": i, "icon": button_icon(name), "label": label })).collect();
                    self.open_popup(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::End }, Kind::More(names), json!({ "type": "menu", "groups": [lines] }));
                }
            }
            Command::PersonMenu { id: person, x, y } => self.person_menu(id, &person, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start }),
            Command::ProfileStart { id: person } => self.start_with(person),
            Command::ProfileShortcut { id: person, pictures } => self.profile_shortcut(id, &person, &pictures),
            Command::ProfileWarm { id: person } => self.warm(&person),
            Command::WithWindows { on } => self.start_with_windows(id, on),
            Command::ProfileDelete { id: person } => self.delete_profile(id, &person),
            Command::Go { new_tab: true, .. } if w.only.is_some() => {
                self.refuses(id);
            }
            Command::Go { text, new_tab } => {
                let private = w.private;
                if let Some((page, part)) = address::own_page(&text) {
                    if new_tab {
                        self.new_tab(id, None);
                    }
                    return self.open_own(id, page, &part);
                }
                let (url, fallback) = address::resolve_typed(&text, &self.search_start(private));
                if new_tab {
                    self.new_tab(id, None);
                }
                self.navigate(id, url);
                if let Some(t) = self.window(id).and_then(Window::tab) {
                    t.set_upgrade(fallback.map(|original| Upgrade { original, guessed: true, started: None }));
                }
            }
            Command::Open { url } => {
                if let Some(url) = Url::parse(&url).ok().filter(|u| matches!(u.scheme(), "http" | "https")) {
                    self.navigate(id, url);
                }
            }
            Command::Trap { keep } => self.trap_answered(id, keep),
            #[cfg(debug_assertions)]
            Command::TestCopied { text } => {
                let tab = w.active;
                self.catch_trap(tab, &text);
            }
            Command::Back => self.history_step(id, true),
            Command::Forward => self.history_step(id, false),
            Command::Reload => {
                let active = w.active;
                let Some(t) = w.tab().filter(|t| t.is_page() || t.view == View::Crashed) else { return };
                if t.view == View::Crashed {
                    t.view = View::Web;
                }
                if t.core.is_none() {
                    return self.select(id, active);
                }
                self.page(id, |_, core| unsafe {
                    let _ = core.Reload();
                });
            }
            Command::Stop => {
                if let Some(t) = w.tab() {
                    t.settle();
                }
                self.page(id, |_, core| unsafe {
                    let _ = core.Stop();
                });
            }
            Command::FocusPage => w.focus_page(),
            Command::SiteMenu { x, y } => {
                if !self.popup.just_left() {
                    self.site_menu(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start });
                }
            }
            Command::Rules { change } => self.change_rules(id, change),
            Command::Choose { choice } => self.choose(choice),
            Command::Memory => self.say_memory(id),
            Command::Tasks => self.ask_tasks(id),
            Command::EndTask { id: tab } => self.end_task(tab),
            Command::Fonts => w.send(&json!({ "type": "fonts", "names": window::fonts() })),
            Command::Assist { ask } => self.assist(id, ask),
            Command::Account { ask } => self.account_command(id, ask),
            Command::FreeMemory => {
                self.freeing = Some(Instant::now());
                self.nap();
            }
            Command::Pace { smooth } => self.paced(smooth),
            Command::HardFilms { hard } => self.hard_films(&hard),
            Command::DownloadFolder { change } => self.choose_download_folder(id, change),
            Command::ClearSome { what } => self.clear_some(id, what),
            Command::ResetSettings => self.reset_settings(id),
            Command::FocusMenu { x, y } => {
                if !self.popup.just_left() {
                    self.focus_card(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start });
                }
            }
            Command::FocusPause => self.pause_focus(id),
            Command::Time(command) => self.time_command(id, command),
            Command::FocusMore { minutes } => self.more_focus(id, minutes),
            Command::FocusStray { answer } => self.stray_answered(id, answer),
            Command::NewTab => self.new_tab(id, None),
            Command::CloseTab { id: tab } => self.close_tab(tab),
            Command::SelectTab { id: tab } => {
                if w.tabs.iter().any(|t| t.id == tab) {
                    self.select(id, tab);
                }
            }
            Command::TearTab { id: tab, x, y } => self.report(|app| app.tear_tab(id, tab, x.clamp(0, 2000), y.clamp(0, 200))),
            Command::TearGroup { group, x, y } => self.report(|app| app.tear_group(id, group, x.clamp(0, 2000), y.clamp(0, 200))),
            Command::MoveGroup { group, to } => {
                let (own, mut rest): (Vec<Tab>, Vec<Tab>) = std::mem::take(&mut w.tabs).into_iter().partition(|t| t.group == Some(group));
                let mut to = to.clamp(pinned(&rest).min(rest.len()), rest.len());
                // Never into the middle of another group.
                while to > 0 && to < rest.len() && rest[to].group.is_some() && rest[to].group == rest[to - 1].group {
                    to += 1;
                }
                rest.splice(to..to, own);
                w.tabs = rest;
            }
            Command::MoveTab { id: tab, to, group } => {
                if let Some(from) = w.tabs.iter().position(|t| t.id == tab) {
                    let tab = w.tabs.remove(from);
                    // Pinned tabs stay together at the start.
                    let edge = pinned(&w.tabs);
                    let to = if tab.pinned { to.min(edge) } else { to.clamp(edge, w.in_row().max(edge)) };
                    w.tabs.insert(to, tab);
                    let groups: Vec<_> = w.tabs.iter().map(|t| t.group).collect();
                    w.tabs[to].group = match group {
                        _ if w.tabs[to].pinned => None,
                        Some(wanted) => usize::try_from(wanted).ok().filter(|wanted| w.groups.iter().any(|(id, _)| id == wanted)),
                        None => after_move(&groups, to),
                    };
                    // The tab that is showing keeps its group open.
                    if w.tabs[to].id == w.active {
                        let joined = w.tabs[to].group;
                        w.groups.iter_mut().filter(|(id, _)| Some(*id) == joined).for_each(|(_, g)| g.folded = false);
                    }
                }
            }
            Command::Menu { x, y } => {
                let y = y + window::top_strip(hwnd);
                if !self.popup.just_left() {
                    self.menu(id, Anchor { x, y, side: Side::End });
                }
            }
            Command::TabMenu { id: tab, x, y } => self.tab_menu(tab, x, y + window::top_strip(hwnd)),
            Command::Suggest { text, x, y, width } => self.suggest(id, text, x, y, width),
            Command::SuggestMark { index } => if self.popup.shows_suggestions() {
                self.typing.marked = index != 0;
                self.popup.send(&json!({ "type": "mark", "index": index }));
            },
            Command::SuggestPick { index } => {
                if self.popup.shows_suggestions()
                    && let Some(Kind::Suggestions(typed, found)) = self.popup.close().map(|o| o.kind)
                {
                    self.pick(id, &typed, &found, index);
                }
            }
            Command::SuggestClose => self.close_suggestions(),
            Command::Article => {
                if let Some(article) = w.tab().and_then(|t| t.article.clone()) {
                    w.send(&json!({ "type": "article", "article": article }));
                }
            }
            Command::Source => {
                let content=w.tab().and_then(|t|t.source.as_ref()).map(|(url,text)|json!({"type":"source","url":url,"text":text}));
                if let Some(content)=content { w.send(&content); }
            }
            Command::SetSleep { on } => {
                let saved = self.settings.set_sleep_tabs(on);
                self.check(saved);
            }
            Command::SetLiveSearch { on } => {
                let saved = self.settings.set_live_search(on);
                self.check(saved);
                self.forget_guesses();
            }
            Command::SetPrivateSearch { name } => {
                let prefix = name.and_then(|name| ENGINES.iter().find(|(n, _)| *n == name)).map(|(_, prefix)| *prefix);
                let saved = self.settings.set_private_prefix(prefix);
                self.check(saved);
            }
            Command::SearchElsewhere { name } => self.search_elsewhere(id, &name),
            Command::SitePut { old, name, url } => {
                let (page, _) = address::resolve_typed(&url, "about:blank#");
                match self.sites.put(old.as_deref(), &name, &page) {
                    Ok(saved) => {
                        self.check(saved);
                        self.send_home(id);
                    }
                    Err(why) => if let Some(w) = self.window(id) {
                        w.send(&json!({ "type": "site_refused", "why": tr(why) }));
                    },
                }
            }
            Command::SiteRemove { url } => {
                let saved = self.sites.remove(&url);
                self.check(saved);
                self.send_home(id);
            }
            Command::SitePlace { url, to } => {
                let saved = self.sites.place(&url, to);
                self.check(saved);
                self.send_home(id);
            }
            Command::SitePicture { url, picture } => match self.sites.picture(&url, picture) {
                Ok(true) => self.send_home(id),
                Ok(false) => self.notice(id, "This picture couldn't be read. Try a JPG, PNG or WebP file."),
                Err(e) => self.check(Err(e)),
            },
            Command::TileMenu { url, x, y } => self.tile_menu(id, url, x, y),
            Command::TabAction { id: tab, action } => self.tab_action(tab, action),
            Command::Shortcut { name } => self.shortcut(id, name),
            Command::Home => self.send_home(id),
            Command::CloseView => self.close_view(id),
            Command::FailedDetails => if let Some(t) = w.tab().filter(|t| matches!(t.view, View::Failed { .. })) {
                t.view = View::Web;
            },
            Command::FrameMenu { x, y } => self.frame_menu(id, x, y + window::top_strip(hwnd)),
            Command::InsecureBack => {
                let step = w.tab().is_some_and(|t| matches!(t.view, View::Insecure { after_error: true, .. }));
                if let Some(t) = w.tab().filter(|_| step) {
                    let can = t.can_back();
                    t.view = if can { View::Web } else { View::Start };
                    if !can {
                        t.committed = None;
                    }
                    if can {
                        t.step(true);
                    }
                } else {
                    self.close_view(id);
                }
            }
            Command::InsecureContinue { url: shown } => {
                if let Some(View::Insecure { url, .. }) = w.tab().map(|t| &t.view)
                    && url.as_str() == shown
                {
                    let url = url.clone();
                    w.policy.allow_insecure(url.host_str().unwrap_or_default());
                    self.navigate(id, url);
                }
            }
            Command::Answer { id: prompt, allow, always, text, secret } => {
                // Only the question that was on screen can be answered.
                let Some(t) = w.tab().filter(|t| t.prompts.front().is_some_and(|(id, _)| *id == prompt)) else { return };
                match t.prompts.pop_front().map(|(_, p)| p) {
                    Some(Prompt::Dialog(request)) => {
                        t.quiet |= always;
                        if allow && !always {
                            request.accept(&text);
                        }
                        w.focus_page();
                    }
                    Some(Prompt::SignIn(request)) => if allow {
                        request.answer(&text, &secret);
                    },
                    Some(Prompt::Permission(request)) => {
                        let tab = t.id;
                        w.focus_page();
                        self.permission_answered(id, tab, request, allow, always);
                    }
                    Some(Prompt::News { site }) => {
                        w.focus_page();
                        self.news_answered(&site, allow);
                    }
                    Some(Prompt::Popup { url, moved: false, .. }) if allow && always => {
                        if let (false, Some(site)) = (w.private, w.tab().and_then(|t| t.committed.as_ref()).and_then(browser_core::site_rules::site_of)) {
                            let saved = self.rules.set(&site, "Popups", Some(true));
                            self.check(saved);
                        }
                        self.new_tab(id, Some(url));
                    }
                    Some(Prompt::Popup { url, moved: true, .. }) if allow => self.navigate(id, url),
                    Some(Prompt::Popup { url, .. }) if allow => self.new_tab(id, Some(url)),
                    Some(Prompt::Password { mut typed, new }) => {
                        if new && allow && !always {
                            typed.user = text.trim().chars().take(200).collect();
                        }
                        self.keep_password(id, typed, allow && !always, always);
                    }
                    _ => {}
                }
            }
            Command::Find { text } => {
                w.find = Some(text.clone());
                let Some(t) = w.tab() else { return };
                if t.find.is_none() {
                    t.find = t.core.as_ref().and_then(|c| engine::finder(c).ok());
                }
                if let Some(find) = &t.find {
                    unsafe {
                        let _ = find.Stop();
                    }
                    if !text.is_empty() {
                        let _ = engine::start_find(&environment, find, &text);
                    }
                }
            }
            Command::FindNext | Command::FindPrevious => {
                if w.find.is_some() && let Some(find) = w.tab().and_then(|t| t.find.as_ref()) {
                    unsafe {
                        let _ = if matches!(command, Command::FindNext) { find.FindNext() } else { find.FindPrevious() };
                    }
                }
            }
            Command::FindClose => {
                Self::close_find(w);
                w.focus_page();
            }
            Command::Library { kind, query } => {
                let private = self.window(id).is_none_or(|w| w.private);
                let mut items = match kind {
                    _ if private => Vec::new(),
                    ListKind::History => self.history.search(&query),
                    ListKind::Favorites => self.favorites.search(&query),
                };
                items.truncate(if kind == ListKind::History { LIST_LIMIT } else { 5000 });
                let message = json!({ "type": "list", "kind": kind, "query": query, "items": items });
                if let Some(w) = self.window(id) {
                    w.send(&message);
                }
            }
            Command::Remove { kind, entry } => {
                let saved = match kind {
                    ListKind::History => self.history.remove(&entry),
                    ListKind::Favorites if self.favorites.contains(&entry.url) => self.favorites.toggle(entry),
                    ListKind::Favorites => Ok(()),
                };
                self.check(saved);
                if kind == ListKind::Favorites {
                    self.send_bookmarks();
                }
                self.command(id, Command::Library { kind, query: String::new() });
            }
            Command::ClearHistory => {
                if self.ask(hwnd, "Clear all history? This can't be undone.", "Clear history") {
                    let saved = self.history.clear();
                    self.closed = ClosedTabs::default();
                    self.forget_guesses();
                    self.check(saved);
                    self.forget_icons();
                    self.command(id, Command::Library { kind: ListKind::History, query: String::new() });
                }
            }
            Command::SetSearch { name } => {
                if let Some((_, prefix)) = ENGINES.iter().find(|(n, _)| *n == name) {
                    let saved = self.settings.set_search_prefix(prefix);
                    self.check(saved);
                }
            }
            Command::SetTheme { theme } => {
                let saved = self.settings.set_theme(theme);
                self.check(saved);
                self.apply_theme();
            }
            Command::SetRestore { on } => {
                let saved = self.settings.set_restore_tabs(on);
                self.check(saved);
            }
            Command::SetFrequent { on } => {
                let saved = self.settings.set_show_frequent(on);
                self.check(saved);
            }
            Command::ClearData => {
                if self.ask(hwnd, "Clear history, conversations, cookies and saved website files? You'll be signed out of websites.", "Clear data") {
                    self.clear_data();
                }
            }
            Command::ShowDownloads => self.show(id, View::Downloads),
            Command::DownloadCancel { id: download } => {
                self.answer_held(download, false);
                if let Some(d) = self.downloads.iter().find(|d| d.id == download) {
                    unsafe {
                        let _ = d.operation.Cancel();
                    }
                }
            }
            Command::DownloadKeep { id: download, keep } => self.answer_held(download, keep),
            Command::DownloadOpen { id: download } => {
                let Some((name, path, from)) = self.finished_file(download) else { return };
                let question = format!("{}\n\n{}", say!("\"{0}\" from {1} can run programs on this computer. Open it only if you trust where it came from.", name, from), tr("Open it?"));
                if (!is_risky(&name) || self.ask(hwnd, &question, "Open file")) && !window::open_file(hwnd, &path) {
                    self.notice(id, "The file couldn't be opened. It may have been moved or deleted.");
                }
            }
            Command::DownloadShow { id: download } => {
                if let Some((_, path, _)) = self.finished_file(download) {
                    window::show_in_folder(hwnd, &path);
                }
            }
            Command::DownloadPause { id: download } => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == download && d.active()) {
                    d.pause_or_go_on();
                    post(Event::DownloadChanged);
                }
            }
            Command::DownloadRemove { id: download } => self.forget_download(download),
            Command::DownloadsClear => self.clear_downloads(id),
            Command::DownloadsFolder => {
                if let Some(folder) = self.download_folder() {
                    window::open_folder(hwnd, &folder);
                }
            },
            Command::Minimize => unsafe {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            },
            Command::Maximize => unsafe {
                let _ = ShowWindow(hwnd, if window::is_maximized(hwnd) { SW_RESTORE } else { SW_MAXIMIZE });
            },
            Command::Close => self.close_window(id),
        }
    }

    fn notice(&mut self, window: WindowId, text: &str) {
        if let Some(w) = self.window(window) {
            w.notice = tr(text);
        }
    }

    fn clear_data(&mut self) {
        let saved = self.history.clear();
        self.closed = ClosedTabs::default();
        self.forget_guesses();
        self.downloads.retain(Download::active);
        self.check(saved);
        let saved = self.log.clear();
        self.check(saved);
        self.clear_talks(0);
        self.forget_mended();
        self.forget_icons();
        self.forget(Cleared::Browsing);
    }

    fn apply_theme(&mut self) {
        let (normal, darken) = (self.dark(false), self.settings.dark_sites());
        let bars = [false, true].map(|private| self.colors(private)["strip"].clone());
        for w in &mut self.windows {
            let dark = w.private || normal;
            window::set_look(w.hwnd, dark, &bars[usize::from(w.private)]);
            w.last_layout = None;
            for core in w.tabs.iter().filter_map(|t| t.core.as_ref()) {
                engine::set_dark(core, dark);
                engine::darken(core, dark && darken);
            }
        }
    }

    /// The engine itself stopped, so every view is gone. Start over with the saved tabs.
    fn restart(&mut self) {
        if self.started.elapsed().as_secs() < 10 {
            window::tell(None, "The web engine stopped right after starting. Restart your computer, then try again.");
        } else if let Ok(program) = std::env::current_exe() {
            let _ = std::process::Command::new(program).arg("--data-dir").arg(&self.root).arg("--profile").arg(&self.person).arg("--restart").spawn();
        }
        std::process::exit(1);
    }

    /// Brings the screen and the saved session up to date with the state.
    fn refresh(&mut self) {
        self.count_time();
        self.windows.iter_mut().for_each(Self::settle_groups);
        self.windows.iter_mut().for_each(Window::settle_splits);
        for (window, tab) in self.windows.iter().filter(|w| w.ready && !w.aside).flat_map(|w| w.split().into_iter().flat_map(|s| &s.tabs).map(|t| (w.id, *t))).collect::<Vec<_>>() {
            self.wake(window, tab);
        }
        self.keep_groups();
        for i in 0..self.windows.len() {
            let private = self.windows[i].private;
            let (dark, colors) = (self.dark(private), self.colors(private));
            self.layout(i, &colors);
            self.send_state(i, dark, &colors);
            self.windows[i].move_focus();
        }
        self.save_session();
        if self.windows.is_empty() {
            self.wait_or_leave();
        } else {
            self.stop_waiting();
            self.swept = false;
        }
        self.follow_files();
        self.settle_notices();
        self.notices_later();
    }

    fn layout(&mut self, i: usize, colors: &browser_core::look::Palette) {
        let (color, place) = (engine::color(&colors["page"]), self.tools);
        let light = self.light();
        let tabs_right = self.look.tabs_right;
        let (floats, joined, corners) = (self.look.style.frame == "float", self.look.style.tabs == "joined", i32::from(self.look.style.corners));
        let w = &mut self.windows[i];
        // Nobody sees a minimized window, so its page may rest too. Sound goes on.
        if w.aside || window::is_minimized(w.hwnd) {
            if w.last_layout.take().is_some() {
                for controller in w.ui.iter().map(|(c, _)| c).chain(w.tabs.iter().filter_map(|t| t.controller.as_ref())) {
                    unsafe {
                        let _ = controller.SetIsVisible(false);
                    }
                }
                w.tabs.iter_mut().for_each(|t| t.hidden = t.hidden.or_else(|| Some(Instant::now())));
            }
            return;
        }
        let wants_fullscreen = w.wants_fullscreen || w.tab().is_some_and(|t| t.wants_fullscreen());
        match (&w.fullscreen, wants_fullscreen) {
            (None, true) => w.fullscreen = Some(window::enter_fullscreen(w.hwnd)),
            (Some(before), false) => {
                window::leave_fullscreen(w.hwnd, before);
                w.fullscreen = None;
            }
            _ => {}
        }
        let (width, height) = window::client_size(w.hwnd);
        // A page that is faster than the interface waits until there is a toolbar above it.
        let web = w.tab().is_some_and(|t| t.is_web()) && (w.chrome_height > 0 || w.fullscreen.is_some());
        let (top, chrome) = if w.fullscreen.is_some() { (0, 0) } else { (window::top_strip(w.hwnd), w.chrome_height) };
        let split = (top + chrome).min(height);
        // The interface needs the whole window until it has measured its own toolbar.
        let panel = if w.panel.is_some() && w.fullscreen.is_none() { w.panel_width.min(width / 2) } else { 0 };
        // The panel is at the end of the lines, so at the left in Arabic.
        // In a frame that floats the page has some of it around, see `#middle` in ui.css.
        let gap = if floats && w.fullscreen.is_none() { window::scaled(w.hwnd, 8) } else { 0 };
        let beside = if panel > 0 { panel + 2 * gap } else { gap };
        let docked = web && w.fullscreen.is_none() && w.tab().and_then(|t| t.tools.as_ref()).is_some_and(Tools::is_docked);
        // Tabs that grow under the pointer push the page along instead of making it narrower, so nothing in it moves about.
        let grows = panel == 0 && !docked && w.fullscreen.is_none() && w.split().is_none() && w.edge.is_none();
        let side = if w.fullscreen.is_some() { 0 } else if grows { w.side_rest.min(width / 2) } else { w.side_width.min(width / 2) };
        let push = if grows { (w.side_width - w.side_rest).max(0) * if tabs_right { -1 } else { 1 } } else { 0 };
        let (mut from, mut until) = if from_right() { (beside, width - gap) } else { (gap, width - beside) };
        if side > 0 && tabs_right { until -= side + gap } else if side > 0 { from += side + gap }
        let (from, until) = (from + push, until + push);
        let bottom = height - gap;
        // The page always keeps some room of its own.
        let tools = docked.then(|| match place.side {
            ToolsSide::Bottom => {
                let size = window::scaled(w.hwnd, place.height).min(bottom - split - window::scaled(w.hwnd, 120)).max(window::scaled(w.hwnd, 120));
                RECT { left: from, top: (bottom - size).max(split), right: until, bottom }
            }
            _ => {
                let size = window::scaled(w.hwnd, place.width).min(width - panel - side - window::scaled(w.hwnd, 220)).max(window::scaled(w.hwnd, 200));
                RECT { left: (until - size).max(from), top: split, right: until, bottom }
            }
        });
        // It lies behind the website, so with a side panel or tools it can fill the window.
        let divided = w.fullscreen.is_none() && (w.split().is_some() || w.edge.is_some());
        let ui_bottom = if web && w.chrome_height > 0 && panel == 0 && side == 0 && tools.is_none() && !divided && gap == 0 { split } else { height };
        let ui = RECT { left: 0, top, right: width, bottom: ui_bottom };
        let site = match (tools, place.side) {
            (Some(t), ToolsSide::Bottom) => RECT { left: from, top: split, right: until, bottom: t.top },
            (Some(t), _) => RECT { left: from, top: split, right: t.left, bottom },
            _ => RECT { left: from, top: split, right: until, bottom },
        };
        // Narrower than its room, the page stands in the middle of it.
        let site = match w.tab().and_then(|t| t.page_width).map(|width| window::scaled(w.hwnd, width)).filter(|width| tools.is_some() && *width < site.right - site.left) {
            Some(narrow) => RECT { left: (site.left + site.right - narrow) / 2, right: (site.left + site.right + narrow) / 2, ..site },
            None => site,
        };
        let parts = if divided { w.divide(site, from_right()) } else { Vec::new() };
        w.room = Some(site);
        let site = parts.iter().find(|p| p.tab == w.active).map_or(site, |p| p.page);
        w.tools = tools.map(|t| RECT { top: t.top - top, bottom: t.bottom - top, ..t });
        let layout = (ui, site, w.active, web, tools);
        if w.last_layout == Some(layout) && w.parts == parts || width == 0 {
            return;
        }
        // Pages beside each other have a line of ours above them, and joined tabs have the toolbar.
        let rounded: Vec<_> = if gap == 0 || !web { Vec::new() } else if parts.is_empty() { vec![(site, !joined && tools.is_none())] } else { parts.iter().map(|p| (p.page, false)).collect() };
        let ends = [&colors["strip"], &colors["strip-end"]].map(|c| { let c = engine::color(c); [c.R, c.G, c.B] });
        w.parts = parts;
        w.last_layout = Some(layout);
        unsafe {
            use windows::core::Interface;
            if let Some((controller, _)) = &w.ui {
                if let Ok(controller) = controller.cast::<ICoreWebView2Controller2>() {
                    let _ = controller.SetDefaultBackgroundColor(color);
                }
                let _ = controller.SetBounds(ui);
                let _ = controller.SetIsVisible(w.fullscreen.is_none() || !web);
            }
            // The engine puts every new view behind the others, but ours must stay the last.
            if let Some(ui) = w.ui_window {
                window::send_behind(ui);
            }
            let (head, edge) = (window::scaled(w.hwnd, HEAD), window::scaled(w.hwnd, EDGE));
            let inside = tools.map(|t| if place.side == ToolsSide::Bottom { RECT { top: t.top + edge + head, ..t } } else { RECT { left: t.left + edge, top: t.top + head, ..t } });
            for t in &mut w.tabs {
                if let Some(tools) = &t.tools {
                    tools.show(inside.filter(|_| t.id == w.active));
                }
                if let Some(controller) = &t.controller {
                    let part = w.parts.iter().find(|p| p.tab == t.id).map(|p| p.page).filter(|_| t.view == View::Web || t.id != w.active);
                    let front = if t.id == w.active { web } else { part.is_some() && t.view == View::Web };
                    if front {
                        let _ = controller.SetBounds(part.unwrap_or(site));
                    }
                    let _ = controller.SetIsVisible(front);
                    if light && let Some(core) = &t.core {
                        engine::keep_less(core, !front);
                    }
                    // Showing a sleeping page wakes it.
                    t.hidden = if front { None } else { t.hidden.or_else(|| Some(Instant::now())) };
                    t.asleep &= !front;
                    if front {
                        t.can_go = None;
                    }
                }
            }
        }
        let (hwnd, flip) = (w.hwnd, from_right());
        window::round_pages(hwnd, &rounded, window::scaled(hwnd, corners * 13 / 10), |x| {
            let share = f64::from(if flip { width - x } else { x }) / f64::from(width.max(1));
            std::array::from_fn(|i| (f64::from(ends[0][i]) + (f64::from(ends[1][i]) - f64::from(ends[0][i])) * share).round() as u8)
        });
    }

    fn send_state(&mut self, i: usize, dark: bool, colors: &browser_core::look::Palette) {
        let w = &self.windows[i];
        let Some(t) = w.tabs.iter().find(|t| t.id == w.active) else { return };
        let motion = self.motion();
        let url = t.url();
        let security = site::security(w, t);
        // Shown in place of the host, and only on a connection that is known to lead to the search engine.
        let search = url.filter(|_| t.is_web() && security == "secure").and_then(|u| ENGINES.iter().find_map(|(name, prefix)| Some(json!({ "engine": name, "words": address::search_words(u, prefix)? }))));
        // A program that waits comes first, whatever its tab shows by now.
        let held = self.held.iter().find(|h| h.window == w.id).map(|h| json!({ "id": h.id, "kind": "program", "text": say!("{0} from {1} can run on this computer. Keep it only if you trust this site.", h.name, h.from), "allow": tr("Keep"), "deny": tr("Discard") }));
        let prompt = held.or_else(|| t.prompts.front().filter(|_| t.is_page()).map(|(id, p)| match p {
            Prompt::Permission(request) => {
                let wish = match request.kind {
                    "Camera" => "{0} wants to use your camera.",
                    "Microphone" => "{0} wants to use your microphone.",
                    "Geolocation" => "{0} wants to know your location.",
                    "Notifications" => "{0} wants to show notifications.",
                    "MultipleDownloads" => "{0} wants to download several files.",
                    _ => "{0} wants to see what you have copied.",
                };
                json!({ "text": say!(wish, display_host(&request.origin)), "id": id, "deny": tr("Don't allow"),
                    "allow": if Self::may_always(w.private, t, request) { tr("Allow this time") } else { tr("Allow") }, "always": Self::may_always(w.private, t, request).then(|| tr("Always allow")) })
            }
            Prompt::Popup { from, url, moved: true } => json!({ "text": say!("Dust kept {0} from sending you to {1}.", from, display_host(url)), "id": id, "allow": tr("Go there"), "deny": tr("Stay here") }),
            Prompt::Popup { from, url, .. } => json!({
                "text": say!("{0} tried to open a new window from {1}.", from, display_host(url)), "id": id, "allow": tr("Open"), "deny": tr("Ignore"),
                "always": (!w.private).then(|| tr("Always allow")) }),
            Prompt::Dialog(d) => {
                let wish = match d.kind {
                    DialogKind::Leave => tr("Leave this page? What you changed may not be saved."),
                    _ if d.text.trim().is_empty() => say!("{0} has a message without words.", d.from),
                    _ => d.text.clone(),
                };
                json!({ "id": id, "kind": "dialog", "from": say!("{0} says", d.from), "text": wish, "value": (d.kind == DialogKind::Ask).then_some(&d.value),
                    "allow": if d.kind == DialogKind::Leave { tr("Leave the page") } else { tr("OK") }, "deny": match d.kind { DialogKind::Say => String::new(), DialogKind::Leave => tr("Stay here"), _ => tr("Cancel") },
                    // A page that goes on asking can be silenced.
                    "always": (t.dialogs > 2 && d.kind != DialogKind::Leave).then(|| tr("No more messages from this page")) })
            }
            Prompt::News { site } => json!({ "id": id, "text": say!("Should Dust tell you when something new comes on {0}?", Url::parse(site).map(|u| display_host(&u)).unwrap_or_default()), "allow": tr("Tell me"), "deny": tr("No, thanks") }),
            Prompt::SignIn(s) => json!({ "id": id, "kind": "sign_in", "text": say!("{0} asks for a name and a password.", s.from), "value": "", "secret": true, "allow": tr("Sign in"), "deny": tr("Cancel") }),
            Prompt::Password { typed, new } => json!({ "id": id, "kind": "password", "site": Url::parse(&typed.site).map(|u| display_host(&u)).unwrap_or_default(), "value": typed.user, "new": new, "allow": if *new { tr("Save") } else { tr("Update") }, "deny": tr("Not now"), "always": tr("Never here"),
                "text": match (*new, typed.user.is_empty()) {
                    (true, true) => tr("Let Dust remember this password?"),
                    (true, false) => say!("Let Dust remember the password of {0}?", typed.user),
                    (false, _) => if typed.user.is_empty() { tr("Change the saved password of this site to the new one?") } else { say!("Change the saved password of {0} to the new one?", typed.user) },
                } }),
        }));
        let find = w.find.as_ref().map(|text| {
            let (mut count, mut index) = (0, 0);
            if let Some(find) = &t.find {
                unsafe {
                    let _ = find.MatchCount(&mut count);
                    let _ = find.ActiveMatchIndex(&mut index);
                }
            }
            json!({ "text": text, "count": count.max(0), "index": index.max(0) })
        });
        let focus = w.work.as_ref().map(|work| json!({ "goal": work.goal, "ends": work.ends, "minutes": work.minutes, "over": work.over, "paused": work.paused, "left": work.left(), "resting": work.resting, "round": work.round, "rounds": work.rounds,
                "plain": self.settings.focus_plain(), "sound": self.settings.focus_sound(),
            "later": work.later.len(), "strayed": work.strayed.as_ref().map(display_host) }));
        let blank = if t.is_web() && t.from_page { "about:blank" } else { "" };
        let engine = search::engine_name(self.search_prefix(w.private));
        // Only the first of them go along. The number says when any of them changed.
        let favorites_mark = self.favorites.search("").iter().fold(0u32, |sum, p| p.url.bytes().chain(p.title.bytes()).fold(sum, |sum, b| (sum ^ u32::from(b)).wrapping_mul(0x0100_0193)));
        let state = json!({
            "type": "state", "welcome": self.welcomes() && !w.private, "private": w.private, "dark": dark, "maximized": window::is_maximized(w.hwnd),
            "fullscreen": w.fullscreen.is_some(), "active": w.active, "view": t.view_name(),
            "focus": focus, "enough": self.enough(t), "panel": w.panel, "colors": colors, "look": self.look,
            "groups": w.groups.iter().filter(|_| w.only.is_none()).map(|(id, g)| json!({ "id": id, "name": g.name, "color": g.color, "folded": g.hidden(), "away": g.away })).collect::<Vec<_>>(),
            "saved": if w.private || w.only.is_some() { Vec::new() } else { self.describe_groups(w) },
            "profile": self.me(), "profiles": self.profiles.list, "row": self.row_of(w), "alone": w.alone, "light": motion != Motion::Full, "bare": motion == Motion::Bare, "paced": self.settings.power() == Power::Fitting && !window::in_background(), "start": self.profiles.start,
            "failed": match t.view { View::Failed { why, http } => Some(json!({ "why": why, "http": http, "name": t.error_name })), _ => None },
            "tools": w.tools.map(|r| json!({ "side": self.tools.side, "left": r.left, "top": r.top, "width": r.right - r.left, "height": r.bottom - r.top, "page": t.page_width })),
            "helper": self.helper_tab(w),
            "split": (!w.parts.is_empty()).then(|| {
                let top = if w.fullscreen.is_some() { 0 } else { window::top_strip(w.hwnd) };
                json!({ "stacked": w.edge.filter(|_| w.split().is_none()).map_or_else(|| w.split().is_some_and(|s| s.stacked), |e| e.stacked), "shares": w.split().map(|s| &s.shares), "line": w.parts[0].page.top - w.parts[0].place.top,
                    "parts": w.parts.iter().map(|p| json!({ "id": p.tab, "left": p.place.left, "top": p.place.top - top, "width": p.place.right - p.place.left, "height": p.place.bottom - p.place.top })).collect::<Vec<_>>() })
            }),
            "store": self.in_store(t).filter(|_| !w.private).map(|id| json!({ "added": self.extensions.iter().any(|e| e.id == id), "busy": self.fetching.is_some() || self.candidate.is_some() })),
            "updating": self.fetching.as_ref().map(|(_, id)| id),
            "playing": self.tabs_for(w.id).iter().any(|t| t.playing),
            "extensions": self.extensions.iter().map(|e| json!({ "id": e.id, "name": e.name, "version": e.version, "about": e.about, "powers": e.powers.iter().map(|p| power(p)).collect::<Vec<_>>(), "on": e.on, "pending": e.pending, "store": e.store, "sites": e.sites, "reaches": browser_core::extension::reach(&e.powers) != "No website access", "blocks": e.powers.iter().any(|p| p == "Block content on websites"), "options": !e.pending && e.options.is_some(), "popup": !e.pending && e.popup.is_some() })).collect::<Vec<_>>(),
            "log": if t.view == View::Downloads && !w.private { self.earlier(w.id).into_iter().map(describe_logged).collect() } else { Vec::new() },
            "tabs": w.tabs.iter().filter(|t| w.only.is_none_or(|only| only == t.id)).map(|t| json!({ "id": t.id, "title": t.label(), "view": t.view_name(), "loading": t.loading, "asleep": t.asleep,
                "pinned": t.pinned, "split": w.splits.iter().any(|s| s.has(t.id)), "group": t.group.filter(|_| w.only.is_none()), "asks": t.prompts.iter().any(|(_, p)| matches!(p, Prompt::Dialog(_) | Prompt::SignIn(_))), "playing": t.playing, "muted": t.muted, "web": t.is_web(), "private": w.private })).collect::<Vec<_>>(),
            "address": url.map_or(blank, Url::as_str),
            "host": url.map_or(blank.to_owned(), display_host),
            "search": search, "security": security, "loading": t.loading, "can_back": t.can_back() || !matches!(t.view, View::Web | View::Start | View::Failed { .. }) || (t.view == View::Start && t.committed.is_some()),
            "can_forward": t.can_forward(), "prompt": prompt, "find": find, "notice": w.notice, "readable": t.view == View::Reader || t.is_web() && t.readable,
            "favorites": self.favorites.search("").into_iter().take(100).collect::<Vec<_>>(), "favorites_mark": favorites_mark, "blocked": t.committed.as_ref().filter(|_| t.is_web()).and_then(address::blocked_search),
            "trap": crate::guard::trap(t.id).filter(|_| t.is_web()).map(|text| text.chars().take(300).collect::<String>()),
            "favorite": t.is_web() && t.page().is_some_and(|u| self.favorites.contains(u.as_str())),
            "can_favorite": t.is_web() && t.page().is_some() && !w.private,
            "update": self.describe_renewal(w),
            "downloads": self.files_of(w.id),
            "settings": { "engines": ENGINES.map(|(n, _)| n), "engine": search::engine_name(self.settings.search_prefix()), "used": engine, "live": self.settings.live_search(), "private_engine": self.settings.private_prefix().and_then(search::engine_name), "theme": self.settings.theme(),
                "language": self.settings.language(), "restore": self.settings.restore_tabs(), "frequent": self.settings.show_frequent(), "sleep": self.settings.sleep_tabs(), "passwords": self.settings.save_passwords(), "fill_asks": self.settings.fill_asks(), "autofill": self.settings.autofill(),
                "tracking": self.settings.tracking(), "folder": self.download_folder(), "own_folder": self.settings.download_folder().is_some(), "ask_download": self.settings.ask_download(),
                "sleep_after": self.settings.sleep_after(), "notice_sound": self.settings.notice_sound(), "notice_tune": self.settings.notice_tune(), "tunes": browser_core::tunes::TUNES, "notice_top": self.settings.notice_top(), "notice_text": self.settings.notice_text(), "notice_windows": self.settings.notice_windows(), "zoom": self.settings.zoom(), "focus_minutes": self.settings.focus_minutes(), "focus_stay": self.settings.focus_stay(), "focus_hush": self.settings.focus_hush(), "focus_plain": self.settings.focus_plain(), "focus_tell": self.settings.focus_tell(), "focus_rounds": self.settings.focus_rounds(), "focus_rest": self.settings.focus_rest(), "focus_sound": self.settings.focus_sound(), "count_time": self.settings.count_time(),
                "block_ads": self.settings.block_ads(), "ads_level": self.settings.ads_level(), "skip_between": self.settings.skip_between(), "films": self.settings.films(), "films_left_out": self.settings.films_left_out(), "power": self.settings.power(), "smooth": self.settings.smooth_scroll(), "ask_privacy": self.settings.ask_privacy(), "foreign_cookies": self.settings.foreign_cookies(), "graphics": self.settings.graphics(), "dark_sites": self.settings.dark_sites(), "on_close": self.settings.on_close(), "next_start": { "foreign_cookies": self.settings.foreign_cookies() != self.engine_has.foreign_cookies, "graphics": self.settings.graphics() != self.engine_has.graphics }, "site_font": self.settings.site_font().unwrap_or_default(), "search_ai": self.settings.search_ai(), "assistant": self.assistant_state(), "account": self.account_state(), "stay_ready": self.settings.stay_ready(), "with_windows": self.with_windows, "ads_on": self.settings.ads_on(), "shield_at": self.shield_at, "shield_busy": self.shield_busy,
                "swatches": SWATCHES, "buttons": BUTTONS, "version": env!("CARGO_PKG_VERSION"), "engine_version": self.engine_version },
        });
        let text = state.to_string();
        let title = if !w.name.is_empty() { w.name.clone() } else if w.private { "Dust (private)".to_owned() } else if self.profiles.list.len() > 1 || self.is_guest() {
            format!("{} - Dust ({})", t.label(), self.me().name)
        } else { format!("{} - Dust", t.label()) };
        let w = &mut self.windows[i];
        if w.ready && w.last_state != text {
            w.send_text(&text);
            w.last_state = text;
            unsafe {
                let _ = SetWindowTextW(w.hwnd, &HSTRING::from(title));
            }
        }
    }

    fn save_session(&mut self) {
        let session = if self.settings.restore_tabs() || self.keeps_tabs {
            let Some(w) = self.windows.iter().find(|w| !w.private) else { return };
            let mut kept: Vec<_> = w.tabs.iter().filter_map(|t| Some((t.id, kept_as(t)?))).collect();
            let mut grouped: Vec<_> = w.tabs.iter().filter(|t| kept_as(t).is_some()).map(|t| w.groups.iter().position(|(id, _)| t.group == Some(*id))).collect();
            // Links that wait for the end of a focus session are not lost when Dust closes before it.
            for url in w.work.iter().flat_map(|work| &work.later) {
                kept.push((0, url.to_string()));
                grouped.push(None);
            }
            Session {
                active: kept.iter().position(|(id, _)| *id == w.active).unwrap_or(0),
                pinned: w.tabs.iter().filter(|t| t.pinned && kept_as(t).is_some()).count(),
                groups: w.groups.iter().map(|(_, g)| g.clone()).collect(),
                splits: w.splits.iter().map(|s| {
                    let places = s.tabs.iter().map(|t| kept.iter().position(|(id, _)| id == t).unwrap_or(usize::MAX)).collect();
                    browser_core::split::Split { tabs: places, ..s.clone() }
                }).filter_map(|mut s| s.settle(|t| t != usize::MAX).then_some(s)).collect(),
                urls: kept.into_iter().map(|(_, url)| url).collect(),
                grouped,
            }
        } else {
            Session::default()
        };
        if session != self.saved_session {
            let saved = self.sessions.save(&session);
            if saved.is_ok() {
                self.saved_session = session;
            }
            self.check(saved);
        }
    }
}

/// What to remember of a tab for the next start: its page, or that it shows the homepage.
fn kept_as(tab: &Tab) -> Option<String> {
    if tab.view == View::Source { None }
    else if tab.view == View::Start { Some(HOME.to_owned()) }
    else if tab.view.is_own() { Some(format!("dust://{}", tab.view_name())) }
    else { tab.pending.as_ref().or_else(|| tab.page()).or_else(||tab.url()).filter(|u| matches!(u.scheme(), "http" | "https")).map(Url::to_string) }
}

/// How many tabs are pinned; they always come first.
/// One line of a menu. The keys that do the same come after a tab in the label.
/// Adds a pin to a line, which puts its button into the toolbar or takes it away.
fn with_pin(mut row: serde_json::Value, name: &str, shown: &[String]) -> serde_json::Value {
    if let Some(at) = browser_core::look::BUTTONS.iter().position(|b| *b == name) {
        row["pin"] = json!({ "id": 2000 + at, "on": shown.iter().any(|b| b == name) });
    }
    row
}

/// The sign in a menu for a button of the toolbar.
fn button_icon(name: &str) -> &str {
    match name {
        "bookmarks" => "favorites",
        "copy_link" => "copyLinkLocation",
        "devtools" => "code",
        "customize" => "paint",
        "profile" => "person",
        "private" | "history" | "media" | "downloads" | "find" | "print" | "focus" => name,
        _ => "extension",
    }
}

fn line(id: usize, icon: &str, label: &str) -> serde_json::Value {
    named(id, icon, &tr(label))
}

/// The same for what has a name of its own, such as a group, which is never translated.
fn named(id: usize, icon: &str, label: &str) -> serde_json::Value {
    let (label, keys) = label.split_once('\t').unwrap_or((label, ""));
    json!({ "id": id, "icon": icon, "label": label, "keys": crate::shortcuts::hint(keys) })
}

fn pinned(tabs: &[Tab]) -> usize {
    tabs.iter().filter(|t| t.pinned).count()
}

fn hosts(pages: &[PageEntry]) -> Vec<String> {
    pages.iter().filter_map(|p| Some(Url::parse(&p.url).ok()?.host_str()?.to_owned())).collect()
}

fn entry(url: &Url, title: String) -> PageEntry {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    PageEntry { url: url.to_string(), title, at, ..Default::default() }
}
