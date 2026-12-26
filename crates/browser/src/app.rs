//! All browser state, and what happens for each event.

mod features;
mod frame;
mod home;
mod gate;
mod keeper;
mod kept;
mod others;
mod page_menu;
mod parts;
mod main_menu;
mod notices;
mod prefs;
mod renew;
mod search;
mod site;
mod time;
mod work;

pub use keeper::Typed;
pub use page_menu::PageMenu;
use crate::{downloads::{Download, describe_logged}, engine::{self, OwnPage, Profile}, events::*, popup::{Anchor, Kind, Popup, Side, from_right}, shortcuts::{Given, Shortcut}, tab::*, tools::{EDGE, HEAD, Place, Tools, ToolsSide}, window};
use base64::{Engine, engine::general_purpose::STANDARD};
use browser_core::connection::Connection;
use browser_core::{
    Url,
    address::{self, display_host, is_local},
    closed_tabs::ClosedTabs,
    download_log::DownloadLog,
    download_risk::is_risky,
    groups::{Group, after_move},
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
    say,
    suggest::{self, Found, Source},
    words::{self, Language, tr},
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
const SUGGESTIONS: usize = 7;
/// How long a page must have been out of sight before it is closed when memory is short.
const HURRIED: Duration = Duration::from_secs(5 * 60);
const PUT_AWAY_AFTER: Duration = Duration::from_secs(30 * 60);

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
    rules: SiteRules,
    passwords: Passwords,
    screen: browser_core::screen::ScreenTime,
    icons: IconStore,
    sites: SitesStore,
    sessions: SessionStore,
    session: Session,
    groups: SavedGroups,
    placement: Option<window::Placement>,
}

impl Data {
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
            rules: SiteRules::open(dir)?,
            passwords: { crate::shortcuts::load(dir)?; Passwords::open(dir)? },
            screen: browser_core::screen::ScreenTime::open(dir)?,
            icons: IconStore::open(dir)?,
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
    /// Where a tab that is held over this window would go.
    edge: Option<parts::Edge>,
    /// All the room for pages, and how it is divided.
    room: Option<RECT>,
    parts: Vec<parts::Part>,
}

impl Window {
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
    /// The window that waits for another profile to take its place.
    leaving: Option<others::Leaving>,
    /// What this Dust was started with: the window whose place it takes, and a page to open.
    arriving: Option<Arrival>,
    /// How often in a row nothing of any profile was to be seen.
    unseen: u32,
    /// The window being moved by its only tab.
    carried: Option<WindowId>,
    /// The window that shows where the carried tab would go.
    offering: Option<(WindowId, i32)>,
    /// The window at whose edge the carried tab is held.
    edging: Option<(WindowId, parts::Edge)>,
    /// The window of another profile that a window is carried over, to go back behind it.
    relative: Option<(WindowId, HWND)>,
    popup: Popup,
    environment: ICoreWebView2Environment,
    engine_version: String,
    history: HistoryStore,
    favorites: FavoritesStore,
    settings: SettingsStore,
    rules: SiteRules,
    screen: browser_core::screen::ScreenTime,
    watch: time::Watch,
    passwords: Passwords,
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
    sites: SitesStore,
    typing: search::Typing,
    sessions: SessionStore,
    saved_session: Session,
    saved_groups: SavedGroups,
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
}

impl App {
    pub fn new(data: Data, arriving: Option<Arrival>) -> webview2_com::Result<Self> {
        let environment = engine::create_environment(&data.dir)?;
        engine::ask_where(data.settings.ask_download());
        words::set(data.settings.language().unwrap_or_else(window::ui_language));
        window::set_root(crate::number_of(&data.root));
        let mut app = Self {
            leaving: None,
            arriving,
            unseen: 0,
            carried: None,
            offering: None,
            edging: None,
            relative: None,
            popup: Popup::new(&environment)?,
            engine_version: engine::text(|v| unsafe { environment.BrowserVersionString(v) }),
            environment,
            history: data.history,
            favorites: data.favorites,
            settings: data.settings,
            rules: data.rules,
            passwords: data.passwords,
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
            sites: data.sites,
            typing: search::Typing::default(),
            saved_session: data.session,
            saved_groups: data.groups,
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
            renewal: Default::default(),
            keeps_tabs: crate::update::brings_tabs_back(),
        };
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
        let id = self.id();
        // A second window starts empty and takes its own place.
        let first = !private && !self.windows.iter().any(|w| !w.private);
        let hwnd = window::create(id, self.dark(private), &self.colors(private)["strip"], self.placement.filter(|_| first))?;
        let taken = self.arriving.as_ref().filter(|_| first).and_then(|a| window::copy_place(hwnd, a.from));
        let policy = HttpsPolicy::default();
        let mut urls: Vec<(Url, Option<usize>)> = Vec::new();
        let mut groups = Vec::new();
        let mut selected = 0;
        if first && (self.settings.restore_tabs() || std::mem::take(&mut self.keeps_tabs)) {
            selected = self.saved_session.active;
            groups = self.saved_session.groups.clone().into_iter().map(|g| (self.id(), g)).collect();
            urls = self.saved_session.urls.iter().zip(&self.saved_session.grouped).filter_map(|(u, g)| Some((Url::parse(u).ok()?, *g)))
                .filter(|(u, _)| matches!(u.scheme(), "http" | "https") || u.as_str() == HOME).collect();
        }
        let mut tabs: Vec<Tab> = urls.into_iter().map(|(u, group)| {
            let mut tab = Tab::new(self.id(), Some(u).filter(|u| u.as_str() != HOME), policy.for_another_tab());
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
            id, hwnd, private, ui: None, ui_window: None, ready: false, chrome_height: 0, panel: None, panel_width: 0, groups, tabs, active, policy, focus: None,
            maximize: taken.unwrap_or(first && self.placement.is_some_and(|p| p.maximized)),
            bad_hosts: HashSet::new(), find: None, notice: String::new(), name: String::new(), fullscreen: None, wants_fullscreen: false, only: None, work: None, aside: false, last_state: String::new(),
            last_layout: None, tools: None, splits: Vec::new(), edge: None, room: None, parts: Vec::new(),
        });
        if first && let Some(w) = self.windows.last_mut().filter(|w| w.tabs.len() == self.saved_session.urls.len()) {
            w.splits = self.saved_session.splits.iter().map(|s| browser_core::split::Split { tabs: s.tabs.iter().map(|at| w.tabs[*at].id).collect(), ..s.clone() }).collect();
        }
        if first {
            self.bring_focus_back(id);
        }
        engine::create_view(&self.environment, hwnd, Profile::Interface, move |result| post(Event::UiReady(id, result)))
    }

    /// Gives a tab that was pulled out of the row its own window, and lets the mouse carry that window.
    fn tear_tab(&mut self, window: WindowId, id: TabId, x: i32, y: i32) -> Result<()> {
        let Some(w) = self.window(window).filter(|w| w.tabs.iter().any(|t| t.id == id)) else { return Ok(()) };
        let (old, private) = (w.hwnd, w.private);
        let group = w.tabs.iter().find(|t| t.id == id).and_then(|t| t.group).and_then(|g| w.groups.iter().find(|(key, _)| *key == g).map(|(_, value)| value.clone()));
        if w.in_row() == 1 || w.only.is_some() {
            self.carried = w.only.is_none().then_some(window);
            window::drag(old, x, y);
            return Ok(());
        }
        let new = self.id();
        let hwnd = window::create(new, self.dark(private), &self.colors(private)["strip"], window::placement(old))?;
        let Some(w) = self.window(window) else { return Ok(()) };
        let window_like_it = Window {
            id: new, hwnd, private, ui: None, ui_window: None, ready: false, chrome_height: w.chrome_height, panel: None, panel_width: 0, groups: Vec::new(), tabs: Vec::new(), active: id, policy: HttpsPolicy::default(),
            focus: None, maximize: false, bad_hosts: HashSet::new(), find: None, notice: String::new(), name: String::new(), fullscreen: None, wants_fullscreen: false,
            only: None, work: None, aside: false, last_state: String::new(), last_layout: None, tools: None, splits: Vec::new(), edge: None, room: None, parts: Vec::new(),
        };
        self.windows.push(window_like_it);
        self.hand_over(id, new);
        if let Some(mut group) = group {
            let group_id = self.id();
            group.folded = false;
            group.away = false;
            group.saved = None;
            if let Some(w) = self.window(new) {
                w.groups.push((group_id, group));
                if let Some(tab) = w.tabs.iter_mut().find(|t| t.id == id) {
                    tab.group = Some(group_id);
                }
            }
        }
        self.carried = Some(new);
        self.refresh();
        window::drag(hwnd, x, y);
        engine::create_view(&self.environment, hwnd, Profile::Interface, move |result| post(Event::UiReady(new, result)))
    }

    /// Moves a tab with its living page to the end of another window's row.
    fn hand_over(&mut self, id: TabId, to: WindowId) {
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
        self.select(to, id);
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
            self.hand_over(tab, to);
            self.close_window(id);
            self.join(to, tab, edge);
            if let Some(w) = self.window(to) {
                unsafe {
                    let _ = SetForegroundWindow(w.hwnd);
                }
            }
            return;
        }
        let Some((to, x)) = target else { return };
        let Some(tab) = self.window(id).map(|w| w.active) else { return };
        self.hand_over(tab, to);
        self.close_window(id);
        self.refresh();
        if let Some(w) = self.window(to) {
            w.send(&json!({ "type": "place_tab", "id": tab, "x": x }));
            unsafe {
                let _ = SetForegroundWindow(w.hwnd);
            }
        }
    }

    /// The window whose tabs a carried window is over, if it can join them, and how far along the row.
    fn row_under(&self, id: WindowId, mouse: POINT) -> Option<(WindowId, i32)> {
        let carried = self.windows.iter().find(|w| w.id == id && w.in_row() == 1)?;
        let (behind, x) = window::tabs_behind(carried.hwnd, mouse)?;
        let target = self.windows.iter().find(|w| w.hwnd == behind && w.private == carried.private && w.ready && w.fullscreen.is_none() && w.only.is_none())?;
        Some((target.id, x))
    }

    /// Opens a gap for the carried tab in the row it is over, and closes it when it moves on.
    fn offer_place(&mut self, id: WindowId, target: Option<(WindowId, i32)>) {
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
        let Some((to, x)) = target else { return };
        let Some(t) = self.window(id).and_then(Window::tab) else { return };
        let message = json!({ "type": "incoming", "x": x, "title": t.label(), "icon": t.icon().filter(|_| t.is_web()), "web": t.is_web() });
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
            Event::Popup(command) => self.popup(command),
            Event::PageMenu { tab, request, items, under, x, y } => self.page_menu(tab, request, &items, under, x, y),
            Event::Article { tab, article, show } => self.article(tab, article, show),
            Event::Nap => {
                self.nap();
                self.notices_later();
                self.rest_notices();
                self.look_around();
                self.freshen_shield();
                self.renew_sometimes();
                self.save_totals();
            }
            Event::Arrival(arrival) => self.arrive(arrival),
            Event::Taken { window, stays } => self.taken(window, stays),
            Event::OthersGone => self.others_gone(),
            Event::Copied => self.copied(),
            Event::ComeBack(id) => self.come_back(id),
            Event::MenuTick => return self.popup.look(),
            Event::Slept(tab) => {
                if let Some(t) = self.find_tab(tab).filter(|t| t.hidden.is_some()) {
                    t.asleep = true;
                }
            }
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
            Event::CloseWindow(id) => self.close_window(id),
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
            Event::GuestNear(id, near) => if let Some(w) = self.window(id) {
                w.send(&json!({ "type": "guest", "near": near }));
            },
            Event::UiReady(id, result) => self.ui_ready(id, result),
            Event::UiCrashed(id) => {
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
                self.restore_site_zoom(tab);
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
                self.finished(tab, id, ok, status);
                self.explain(tab, ok, status, http);
            }
            Event::Changed(tab) => {
                if let Some(t) = self.find_tab(tab) {
                    t.sync();
                }
            }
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
            Event::Cookies { tab, count } => self.cookies_counted(tab, count),
            Event::SiteCleared { tab, ok } => self.site_cleared(tab, ok),
            Event::Strayed { tab, url } => self.strayed(tab, url),
            Event::FocusTick => self.focus_tick(),
            Event::Look => {
                self.look_at_default();
                self.count_time();
            }
            Event::DownloadPlace { tab, request } => self.place_download(tab, request, false),
            Event::Astray { tab, url, ask } => self.astray(tab, url, ask),
            Event::Login { tab, site, user, secret } => self.signed_in(tab, site, user, secret),
            Event::Calm(tab) => self.calmed(tab),
            Event::Field { tab, context, site, place, fresh } => self.field_clicked(tab, context, site, place, fresh),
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
            Event::PopupBlocked { tab, .. } if self.window_of(tab).is_some_and(|w| w.only.is_some()) => {}
            Event::NewWindow { tab, opener, behind } => self.window_wanted(tab, opener, behind),
            Event::PopupBlocked { tab, url } => {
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
                if let Some(t) = self.find_tab(tab) {
                    t.loading = false;
                    t.prompts.clear();
                    t.view = View::Crashed;
                }
            }
            Event::EngineExited => self.restart(),
            Event::FindChanged => {}
            Event::HelperReady(result) => self.helper_ready(result),
            Event::Cleared { ok, what } => self.cleared(ok, what),
            Event::Media { tab, media } => self.media_answer(tab, media),
            Event::ExtensionAdded(result) => self.extension_added(result),
            Event::ExtensionRemoved { id, ok } => self.extension_removed(&id, ok),
            Event::StorePressed(tab) => {
                if let Some(w) = self.window_of(tab).filter(|w| w.active == tab) {
                    let window = w.id;
                    self.add_from_store(window, None);
                }
            }
            Event::Distant(Distant::Fetched(result)) => self.fetched(result),
            Event::Distant(Distant::Leaked(found)) => self.leaks_known(found),
            Event::Distant(Distant::Owner(answer)) => self.owner_known(answer),
            Event::Distant(Distant::Shield { shield, at }) => {
                self.shield_busy = false;
                self.shield_at = at.or(self.shield_at);
                if let Some(shield) = shield {
                    crate::guard::arm(shield);
                    self.films_changed();
                }
            }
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
        let Some(w) = self.window(id) else {
            if let Ok(controller) = result {
                unsafe {
                    let _ = controller.Close();
                }
            }
            return;
        };
        match result.and_then(|c| engine::setup_interface(&environment, &c, OwnPage::Window(id)).map(|core| (c, core))) {
            Ok(ui) => {
                // Behind the websites, so that a side panel can show next to them.
                const UNUSUAL: (i32, i32) = (37, 23);
                unsafe {
                    let _ = ui.0.SetBounds(RECT { left: 0, top: 0, right: UNUSUAL.0, bottom: UNUSUAL.1 });
                }
                w.ui_window = window::child_of_size(w.hwnd, UNUSUAL);
                w.last_layout = None;
                w.ui = Some(ui);
            }
            Err(error) => {
                window::tell(Some(w.hwnd), &say!("The browser window couldn't be opened. {0}", error.message()));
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
        let (keeps, blocks_ads) = (self.keeps(private), self.settings.block_ads());
        let (tracking, folder, zoom) = (self.settings.tracking(), self.download_folder(), self.settings.zoom());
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
            let core = engine::setup_site(&environment, &controller, id, policy, keeps, blocks_ads, opened)?;
            engine::set_profile(&core, tracking, folder.as_deref())?;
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
        if let Some(t) = self.find_tab(id) {
            t.creating = false;
            match result {
                Ok((controller, core)) => unsafe {
                    engine::set_dark(&core, dark);
                    if let Some(opener) = t.opener.take() {
                        let _ = opener.args.SetNewWindow(&core);
                    } else if let Some(url) = &t.pending {
                        crate::guard::asked(id, url);
                        let _ = core.Navigate(&HSTRING::from(url.as_str()));
                    }
                    t.controller = Some(controller);
                    t.core = Some(core);
                },
                Err(_) => {
                    t.opener = None;
                    t.view = View::Crashed;
                }
            }
        }
        if let Some(w) = self.window(window).filter(|w| w.active == id) {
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
            if let (Some(place), Some(core)) = (again, &t.core) {
                let _ = engine::scroll_to(core, place);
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
        let favorites: Vec<PageEntry> = self.favorites.search("").into_iter().cloned().collect();
        let mut hosts = hosts(&favorites);
        hosts.extend(self.sites.all().iter().filter_map(|s| Some(Url::parse(&s.url).ok()?.host_str()?.to_owned())));
        let private = self.window(window).is_none_or(|w| w.private);
        let frequent = if private || !self.settings.show_frequent() { Vec::new() } else { self.history.frequent(8, &hosts) };
        let tile = |p: &PageEntry| json!({ "entry": p, "icon": self.icon_for(&p.url) });
        let sites: Vec<_> = self.sites.all().iter().map(|s| json!({ "entry": { "url": s.url, "title": s.name }, "picture": s.picture, "icon": if s.picture.is_empty() { self.icon_for(&s.url) } else { Some(s.picture.clone()) } })).collect();
        let message = json!({ "type": "home", "sites": sites, "room": self.sites.all().len() < SITES_LIMIT, "favorites": favorites.iter().map(tile).collect::<Vec<_>>(), "ideas": self.home_ideas(window),
            "frequent": frequent.iter().map(tile).collect::<Vec<_>>() });
        if let Some(w) = self.window(window) {
            w.send(&message);
        }
    }

    /// Icons tell where someone has been, so only those of favorites and of the homepage stay.
    fn forget_icons(&mut self) {
        let keep: Vec<PageEntry> = self.favorites.search("").into_iter().cloned().collect();
        let mut keep = hosts(&keep);
        keep.extend(self.sites.all().iter().filter_map(|s| Some(Url::parse(&s.url).ok()?.host_str()?.to_owned())));
        let saved = self.icons.keep_only(&keep);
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
            w.tabs.push(Tab::new(id, url, w.policy.for_another_tab()));
            self.select(window, id);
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
        Self::drop_tools(&mut tab);
        if let (false, Some(url)) = (private, tab.page()) {
            self.closed.push(url.to_string());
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
        if !private && !window::in_background() && let Some(now) = window::placement(hwnd) {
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
        if let Some(w) = self.window(window) {
            w.notice.clear();
            Self::close_find(w);
            if let Some(t) = w.tab() {
                t.view = view;
            }
            w.focus_ui("");
        }
    }

    /// Leaves one of our own pages for the website underneath, or the start page.
    fn close_view(&mut self, window: WindowId) {
        let Some(w) = self.window(window) else { return };
        w.notice.clear();
        let id = w.active;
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
        self.page(window, |_, core| unsafe {
            let _ = if back { core.GoBack() } else { core.GoForward() };
        });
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
            Shortcut::SearchTabs => self.search_tabs(id),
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
            Shortcut::FullScreen => w.wants_fullscreen = !w.wants_fullscreen,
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
            Shortcut::Favorite => {
                if let Some((url, title)) = w.tab().filter(|t| t.is_web()).and_then(|t| Some((t.page()?.clone(), t.label()))) {
                    let saved = self.favorites.toggle(entry(&url, title));
                    self.check(saved);
                    self.send_bookmarks();
                }
            }
            Shortcut::History => self.show(id, View::History),
            Shortcut::Downloads => self.show(id, View::Downloads),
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

    fn restore_site_zoom(&mut self, tab: TabId) {
        let private = self.window_of(tab).is_none_or(|w| w.private);
        let sites: std::collections::HashMap<String, f64> = if private { Default::default() }
            else { json_file::load(&self.data_dir.join("site-zoom.json")).unwrap_or_default() };
        let usual = f64::from(self.settings.zoom()) / 100.0;
        if let Some(t) = self.find_tab(tab) {
            let zoom = t.page().and_then(|u| u.host_str()).and_then(|h| sites.get(h)).copied().unwrap_or(usual).clamp(0.25, 5.0);
            if let Some(controller) = &t.controller {
                unsafe { let _ = controller.SetZoomFactor(zoom); }
            }
        }
    }

    fn zoom(&mut self, window: WindowId, factor: f64) {
        let usual = f64::from(self.settings.zoom()) / 100.0;
        let site = self.window(window).filter(|w| !w.private).and_then(|w| w.tab()).and_then(|t| t.page()).and_then(|u| u.host_str()).map(str::to_owned);
        let mut changed = None;
        self.page(window, |controller, _| unsafe {
            let mut now = 1.0;
            let _ = controller.ZoomFactor(&mut now);
            let next = if factor == 0.0 { usual } else { (now * factor).clamp(0.25, 5.0) };
            if controller.SetZoomFactor(next).is_ok() { changed = Some(next); }
        });
        if let (Some(host), Some(zoom)) = (site, changed) {
            let path = self.data_dir.join("site-zoom.json");
            let mut sites: std::collections::HashMap<String, f64> = match json_file::load(&path) { Ok(s) => s, Err(_) => return };
            if factor == 0.0 { sites.remove(&host); } else { sites.insert(host, zoom); }
            let saved = json_file::save(&path, &sites);
            self.check(saved);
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
            PopupCommand::Ready => self.popup.loaded(),
            PopupCommand::Size { turn, width, height, shape } => self.popup.measured(turn, width.clamp(1, 4000), height.clamp(1, 4000), shape),
            PopupCommand::Left => self.popup.left(),
            PopupCommand::Close => {
                self.popup.close();
            }
            PopupCommand::File { turn, id, act } => self.file_pressed(turn, id, &act),
            PopupCommand::Crashed => self.popup.start_again(),
            PopupCommand::Edit { turn, name, color } => self.edited(turn, name, color),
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
                    Kind::Group(group) => self.group_menu_chosen(open.window, group, id),
                    Kind::Kept(group) => self.kept_menu_chosen(open.window, group, id),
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
                    Kind::Extensions(list) => self.extensions_menu_chosen(open.window, &list, id),
                    Kind::Button(name) => self.button_menu_chosen(open.window, &name, id, open.anchor),
                    Kind::Buttons => {}
                    Kind::Site(tab, site) => self.site_chosen(open.window, tab, &site, id),
                    Kind::Focus => if id == 1 {
                        self.leave_focus(open.window);
                    },
                    Kind::Accounts { tab, context, site } => self.account_chosen(open.window, tab, context, &site, id),
                    Kind::Suggestions(typed, found) => self.pick(open.window, &typed, &found, id),
                    Kind::Tabs(closed) => {
                        if let Some(url) = id.checked_sub(1_000_000_000).and_then(|i| closed.get(i)) {
                            if !self.refuses(open.window) && let Ok(page) = Url::parse(url) {
                                self.closed.take(url);
                                self.new_tab(open.window, Some(page));
                            }
                        } else {
                            self.go_to_tab(id);
                        }
                    }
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

    fn search_tabs(&mut self, window: WindowId) {
        let Some(w) = self.windows.iter().find(|w| w.id == window) else { return };
        let anchor = Anchor { x: window::client_size(w.hwnd).0 / 2, y: w.chrome_height + window::top_strip(w.hwnd) + window::scaled(w.hwnd, 8), side: Side::Center };
        self.search_tabs_at(window, anchor);
    }

    fn search_tabs_at(&mut self, window: WindowId, anchor: Anchor) {
        let Some(w) = self.windows.iter().find(|w| w.id == window) else { return };
        let active = w.active;
        let tabs: Vec<_> = self.tabs_for(window).into_iter().map(|t| json!({
            "id": t.id, "title": t.label(), "detail": t.page().map(display_host), "image": t.icon(), "active": t.id == active,
        })).collect();
        let closed: Vec<String> = if w.private { Vec::new() } else { self.closed.newest().take(20).cloned().collect() };
        let recent: Vec<_> = closed.iter().enumerate().map(|(i, url)| {
            let title = self.history.all().find(|p| p.url == *url).map_or(url.as_str(), |p| p.title.as_str());
            json!({ "id": 1_000_000_000 + i, "title": title, "detail": Url::parse(url).ok().map(|u| display_host(&u)), "image": self.icon_for(url) })
        }).collect();
        self.open_popup(window, anchor, Kind::Tabs(closed), json!({ "type": "tabs", "tabs": tabs, "recent": recent }));
    }

    /// Puts tabs to sleep that nobody has used for a while. Pinned ones, and ones with sound or a download, stay awake.
    fn nap(&mut self) {
        if !self.settings.sleep_tabs() {
            return;
        }
        let after = window::test_setting("BROWSER_TEST_SLEEP_MS").map_or(Duration::from_secs(u64::from(self.settings.sleep_after()) * 60), Duration::from_millis);
        // A page that sleeps cannot tell anything.
        let awake = self.waiting_for_news();
        for t in self.windows.iter().flat_map(|w| &w.tabs) {
            if !awake.contains(&t.id) && !t.asleep && !t.pinned && !t.playing && !t.loading && t.hidden.is_some_and(|since| since.elapsed() >= after)
                && !self.downloads.iter().any(|d| d.tab == t.id && d.active())
                && let Some(core) = &t.core
            {
                let _ = engine::sleep(core, t.id);
            }
        }
        // A sleeping page still keeps nearly all of its memory. After a long time, or when there is little left, it is closed,
        // but only if nothing is lost: nothing typed, no way back or forward, and no other page that talks to it.
        let after = window::test_setting("BROWSER_TEST_PUT_AWAY_MS").map(Duration::from_millis).unwrap_or(if !window::in_background() && window::memory_is_short() { HURRIED } else { PUT_AWAY_AFTER });
        // The engine forgets a private visit as soon as no page of it is left, so private ones stay.
        for t in self.windows.iter_mut().filter(|w| !w.private).flat_map(|w| &mut w.tabs) {
            if t.asleep && t.can_go.is_some() && t.is_web() && !t.pinned && !t.heard && !t.muted && !t.from_page && !t.error_page && t.tools.is_none() && t.prompts.is_empty()
                && t.hidden.is_some_and(|since| since.elapsed() >= after) && !t.can_back() && !t.can_forward()
                && t.committed.as_ref().is_some_and(|u| matches!(u.scheme(), "http" | "https"))
                && !self.downloads.iter().any(|d| d.tab == t.id && d.active())
            {
                t.put_away();
            }
        }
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
        let Some(w) = self.window(id) else { return };
        let hwnd = w.hwnd;
        match command {
            Command::Ready => {
                // The page starts again when the language changes. The window itself stays as it is then.
                crate::update::started();
                let again = std::mem::replace(&mut w.ready, true);
                w.last_state.clear();
                w.last_layout = None;
                let (active, maximize) = (w.active, w.maximize);
                let tabs: Vec<TabId> = w.tabs.iter().map(|t| t.id).collect();
                self.refresh();
                tabs.into_iter().for_each(|tab| self.send_icon(tab));
                self.send_bookmarks();
                self.window(id).into_iter().for_each(|w| w.send(&crate::shortcuts::describe()));
                self.send_extension_pictures();
                if !again {
                    let arrival = if self.windows.iter().any(|w| w.id == id && !w.private) { self.arriving.take() } else { None };
                    match &arrival {
                        Some(Arrival { beside: Some(at), from, .. }) => window::show_beside(hwnd, *from, *at),
                        Some(a) => window::show_instead(hwnd, maximize, a.from),
                        None => window::show(hwnd, maximize),
                    }
                    self.select(id, active);
                    if let Some(a) = arrival {
                        self.open_arrived(id, a.url);
                        window::say_taken(a.from, a.beside.is_some());
                    }
                }
            }
            Command::ChromeHeight { height, panel } => {
                w.chrome_height = height.clamp(0, 1000);
                w.panel_width = panel.clamp(0, 4000);
            }
            Command::SetLook { look } => self.set_look(*look),
            Command::SetBackground { picture } => self.set_background(picture),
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
            Command::GroupDrop { group, target, x: _, y: _ } => {
                if let Some(target) = target.filter(|t| *t != group) {
                    if let Some(w) = self.window(id) && w.groups.iter().any(|(g, _)| *g == target) {
                        for tab in &mut w.tabs { if tab.group == Some(group) { tab.group = Some(target); } }
                        w.groups.retain(|(g, _)| *g != group);
                        Self::settle_groups(w);
                    }
                } else {
                    self.group_menu_chosen(id, group, 1);
                }
            }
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
            Command::PasswordShow { id: login } => self.wish(id, keeper::Wish::Show(login)),
            Command::PasswordCopy { id: login } => self.wish(id, keeper::Wish::Copy(login)),
            Command::PasswordRemove { id: login } => self.forget_password(id, login),
            Command::PasswordsImport => self.import_passwords(id),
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
                    self.forget(Cleared::Autofill);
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
            Command::ExtensionOpen { id: extension, page } => self.open_extension(id, &extension, page),
            Command::ProfileMenu { x, y } => {
                if !self.popup.just_left() {
                    self.profile_menu(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::End });
                }
            }
            Command::ProfileAdd { name, color, open } => self.add_profile(id, &name, &color, open),
            Command::ProfileEdit { id: person, name, color } => self.edit_profile(&person, &name, &color),
            Command::ProfileOpen { id: person } => self.open_profile(id, &person),
            Command::ProfileSwitch { id: person } => self.switch_profile(id, &person, None, None),
            Command::TabsMenu { x, y } => {
                self.search_tabs_at(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start });
            }
            Command::ProfilePlace { id: person, to } => {
                self.change_profiles(|p| p.place(&person, to));
                self.fill_taskbar();
            }
            Command::ProfileDrop { id: person, x, y } => {
                if let Some(w) = self.window(id) {
                    let hwnd = w.hwnd;
                    let at = window::to_screen(hwnd, (x, y));
                    if person == self.person && let Some(relative) = window::relative_behind(hwnd, POINT { x: at.0, y: at.1 }) {
                        self.join_relative(id, relative);
                    } else {
                        self.tear_profile(id, &person, x, y);
                    }
                }
            }
            Command::ProfileTear { id: person, x, y } => self.tear_profile(id, &person, x, y),
            Command::ProfileCopy { from, parts } => self.copy_from_profile(id, &from, &parts),
            Command::NoticeTry => self.try_notice(),
            Command::FilesMenu { x, y, asked } => self.files_menu(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::End }, asked),
            Command::MoreMenu { names, labels, x, y } => {
                if !self.popup.just_left() {
                    let lines: Vec<_> = names.iter().zip(&labels).enumerate().map(|(i, (name, label))| json!({ "id": i, "icon": button_icon(name), "label": label })).collect();
                    self.open_popup(id, Anchor { x, y: y + window::top_strip(hwnd), side: Side::End }, Kind::More(names), json!({ "type": "menu", "groups": [lines] }));
                }
            }
            Command::PersonMenu { id: person, x, y } => self.person_menu(id, &person, Anchor { x, y: y + window::top_strip(hwnd), side: Side::Start }),
            Command::ProfileStart { id: person } => self.start_with(person),
            Command::ProfileShortcut { id: person } => self.profile_shortcut(id, &person),
            Command::ProfileDelete { id: person } => self.delete_profile(id, &person),
            Command::Go { new_tab: true, .. } if w.only.is_some() => {
                self.refuses(id);
            }
            Command::Go { text, new_tab } => {
                let private = w.private;
                let (url, fallback) = address::resolve_typed(&text, self.search_prefix(private));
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
                    self.page(id, |_, core| unsafe {
                        if can {
                            let _ = core.GoBack();
                        }
                    });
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
                let mut items = match kind {
                    ListKind::History => self.history.search(&query),
                    ListKind::Favorites => self.favorites.search(&query),
                };
                items.truncate(LIST_LIMIT);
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
                if self.ask(hwnd, "Clear history, cookies and saved website files? You'll be signed out of websites.", "Clear data") {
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
        self.forget_icons();
        self.forget(Cleared::Browsing);
    }

    fn apply_theme(&mut self) {
        let normal = self.dark(false);
        let bars = [false, true].map(|private| self.colors(private)["strip"].clone());
        for w in &mut self.windows {
            let dark = w.private || normal;
            window::set_look(w.hwnd, dark, &bars[usize::from(w.private)]);
            w.last_layout = None;
            for core in w.tabs.iter().filter_map(|t| t.core.as_ref()) {
                engine::set_dark(core, dark);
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
            self.layout(i, engine::color(&colors["page"]));
            self.send_state(i, dark, &colors);
            self.windows[i].move_focus();
        }
        self.save_session();
        if self.windows.is_empty() {
            unsafe { PostQuitMessage(0) };
        }
        self.follow_files();
        self.settle_notices();
        self.notices_later();
    }

    fn layout(&mut self, i: usize, color: COREWEBVIEW2_COLOR) {
        let place = self.tools;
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
        let web = w.tab().is_some_and(|t| t.is_web());
        let (top, chrome) = if w.fullscreen.is_some() { (0, 0) } else { (window::top_strip(w.hwnd), w.chrome_height) };
        let split = (top + chrome).min(height);
        // The interface needs the whole window until it has measured its own toolbar.
        let panel = if w.panel.is_some() && w.fullscreen.is_none() { w.panel_width.min(width / 2) } else { 0 };
        // The panel is at the end of the lines, so at the left in Arabic.
        let (from, until) = if from_right() { (panel, width) } else { (0, width - panel) };
        let docked = web && w.fullscreen.is_none() && w.tab().and_then(|t| t.tools.as_ref()).is_some_and(Tools::is_docked);
        // The page always keeps some room of its own.
        let tools = docked.then(|| match place.side {
            ToolsSide::Bottom => {
                let size = window::scaled(w.hwnd, place.height).min(height - split - window::scaled(w.hwnd, 120)).max(window::scaled(w.hwnd, 120));
                RECT { left: from, top: (height - size).max(split), right: until, bottom: height }
            }
            _ => {
                let size = window::scaled(w.hwnd, place.width).min(width - panel - window::scaled(w.hwnd, 220)).max(window::scaled(w.hwnd, 200));
                RECT { left: (until - size).max(from), top: split, right: until, bottom: height }
            }
        });
        // It lies behind the website, so with a side panel or tools it can fill the window.
        let divided = w.fullscreen.is_none() && (w.split().is_some() || w.edge.is_some());
        let ui_bottom = if web && w.chrome_height > 0 && panel == 0 && tools.is_none() && !divided { split } else { height };
        let ui = RECT { left: 0, top, right: width, bottom: ui_bottom };
        let site = match (tools, place.side) {
            (Some(t), ToolsSide::Bottom) => RECT { left: from, top: split, right: until, bottom: t.top },
            (Some(t), _) => RECT { left: from, top: split, right: t.left, bottom: height },
            _ => RECT { left: from, top: split, right: until, bottom: height },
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
                    // Showing a sleeping page wakes it.
                    t.hidden = if front { None } else { t.hidden.or_else(|| Some(Instant::now())) };
                    t.asleep &= !front;
                    if front {
                        t.can_go = None;
                    }
                }
            }
        }
    }

    fn send_state(&mut self, i: usize, dark: bool, colors: &browser_core::look::Palette) {
        let w = &self.windows[i];
        let Some(t) = w.tabs.iter().find(|t| t.id == w.active) else { return };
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
        let state = json!({
            "type": "state", "private": w.private, "dark": dark, "maximized": window::is_maximized(w.hwnd),
            "fullscreen": w.fullscreen.is_some(), "active": w.active, "view": t.view_name(),
            "focus": focus, "enough": self.enough(t), "panel": w.panel, "colors": colors, "look": self.look,
            "groups": w.groups.iter().filter(|_| w.only.is_none()).map(|(id, g)| json!({ "id": id, "name": g.name, "color": g.color, "folded": g.hidden(), "away": g.away })).collect::<Vec<_>>(),
            "saved": if w.private || w.only.is_some() { Vec::new() } else { self.describe_groups(w) },
            "profile": self.me(), "profiles": self.profiles.list.iter().filter(|p| p.id == self.person || !self.profiles.separate.iter().any(|id| id == &self.person || id == &p.id)).collect::<Vec<_>>(), "start": self.profiles.start,
            "failed": match t.view { View::Failed { why, http } => Some(json!({ "why": why, "http": http, "name": t.error_name })), _ => None },
            "tools": w.tools.map(|r| json!({ "side": self.tools.side, "left": r.left, "top": r.top, "width": r.right - r.left, "height": r.bottom - r.top, "page": t.page_width })),
            "split": (!w.parts.is_empty()).then(|| {
                let top = if w.fullscreen.is_some() { 0 } else { window::top_strip(w.hwnd) };
                json!({ "stacked": w.edge.filter(|_| w.split().is_none()).map_or_else(|| w.split().is_some_and(|s| s.stacked), |e| e.stacked), "shares": w.split().map(|s| &s.shares), "line": w.parts[0].page.top - w.parts[0].place.top,
                    "parts": w.parts.iter().map(|p| json!({ "id": p.tab, "left": p.place.left, "top": p.place.top - top, "width": p.place.right - p.place.left, "height": p.place.bottom - p.place.top })).collect::<Vec<_>>() })
            }),
            "store": self.in_store(t).filter(|_| !w.private).map(|id| json!({ "added": self.extensions.iter().any(|e| e.id == id), "busy": self.fetching.is_some() || self.candidate.is_some() })),
            "updating": self.fetching.as_ref().map(|(_, id)| id),
            "playing": self.tabs_for(w.id).iter().any(|t| t.playing),
            "extensions": self.extensions.iter().map(|e| json!({ "id": e.id, "name": e.name, "version": e.version, "about": e.about, "powers": e.powers.iter().map(|p| power(p)).collect::<Vec<_>>(), "on": e.on, "store": e.store, "sites": e.sites, "reaches": browser_core::extension::reach(&e.powers) != "No website access", "blocks": e.powers.iter().any(|p| p == "Block content on websites"), "options": e.options.is_some(), "popup": e.popup.is_some() })).collect::<Vec<_>>(),
            "log": if t.view == View::Downloads && !w.private { self.earlier(w.id).into_iter().map(describe_logged).collect() } else { Vec::new() },
            "tabs": w.tabs.iter().filter(|t| w.only.is_none_or(|only| only == t.id)).map(|t| json!({ "id": t.id, "title": t.label(), "view": t.view_name(), "loading": t.loading, "asleep": t.asleep,
                "pinned": t.pinned, "split": w.splits.iter().any(|s| s.has(t.id)), "group": t.group.filter(|_| w.only.is_none()), "asks": t.prompts.iter().any(|(_, p)| matches!(p, Prompt::Dialog(_) | Prompt::SignIn(_))), "playing": t.playing, "muted": t.muted, "web": t.is_web(), "private": w.private })).collect::<Vec<_>>(),
            "address": url.map_or(blank, Url::as_str),
            "host": url.map_or(blank.to_owned(), display_host),
            "search": search, "security": security, "loading": t.loading, "can_back": t.can_back() || !matches!(t.view, View::Web | View::Start | View::Failed { .. }) || (t.view == View::Start && t.committed.is_some()),
            "can_forward": t.can_forward(), "prompt": prompt, "find": find, "notice": w.notice, "readable": t.view == View::Reader || t.is_web() && t.readable,
            "favorites": self.favorites.search(""), "blocked": t.committed.as_ref().filter(|_| t.is_web()).and_then(address::blocked_search),
            "trap": crate::guard::trap(t.id).filter(|_| t.is_web()).map(|text| text.chars().take(300).collect::<String>()),
            "favorite": t.is_web() && t.page().is_some_and(|u| self.favorites.contains(u.as_str())),
            "can_favorite": t.is_web() && t.page().is_some(),
            "update": self.describe_renewal(w),
            "downloads": self.files_of(w.id),
            "settings": { "engines": ENGINES.map(|(n, _)| n), "engine": search::engine_name(self.settings.search_prefix()), "used": engine, "live": self.settings.live_search(), "private_engine": self.settings.private_prefix().and_then(search::engine_name), "theme": self.settings.theme(),
                "language": self.settings.language(), "restore": self.settings.restore_tabs(), "frequent": self.settings.show_frequent(), "sleep": self.settings.sleep_tabs(), "passwords": self.settings.save_passwords(), "fill_asks": self.settings.fill_asks(), "autofill": self.settings.autofill(),
                "tracking": self.settings.tracking(), "folder": self.download_folder(), "own_folder": self.settings.download_folder().is_some(), "ask_download": self.settings.ask_download(),
                "sleep_after": self.settings.sleep_after(), "notice_sound": self.settings.notice_sound(), "notice_top": self.settings.notice_top(), "notice_text": self.settings.notice_text(), "zoom": self.settings.zoom(), "focus_minutes": self.settings.focus_minutes(), "focus_stay": self.settings.focus_stay(), "focus_hush": self.settings.focus_hush(), "focus_plain": self.settings.focus_plain(), "focus_tell": self.settings.focus_tell(), "focus_rounds": self.settings.focus_rounds(), "focus_rest": self.settings.focus_rest(), "focus_sound": self.settings.focus_sound(), "count_time": self.settings.count_time(),
                "block_ads": self.settings.block_ads(), "ads_level": self.settings.ads_level(), "skip_between": self.settings.skip_between(), "light_films": self.settings.light_films(), "ads_on": self.settings.ads_on(), "shield_at": self.shield_at, "shield_busy": self.shield_busy,
                "swatches": SWATCHES, "buttons": BUTTONS, "version": env!("CARGO_PKG_VERSION"), "engine_version": self.engine_version },
        });
        let text = state.to_string();
        let title = if !w.name.is_empty() { w.name.clone() } else if w.private { "Dust (private)".to_owned() } else if self.profiles.list.len() > 1 || self.is_guest() {
            format!("{} - Dust ({})", t.label(), self.me().name)
        } else { format!("{} - Dust", t.label()) };
        let w = &mut self.windows[i];
        if w.ready && w.last_state != text {
            w.send(&state);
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
            self.saved_session = session;
            self.check(saved);
        }
    }
}

/// What to remember of a tab for the next start: its page, or that it shows the homepage.
fn kept_as(tab: &Tab) -> Option<String> {
    if tab.view == View::Start { Some(HOME.to_owned()) } else { tab.page().map(Url::to_string) }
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
    PageEntry { url: url.to_string(), title, at }
}
