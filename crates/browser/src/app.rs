//! All browser state, and what happens for each event.

use crate::{downloads::Download, engine::{self, Profile}, events::*, shortcuts::Shortcut, tab::*, window};
use browser_core::{
    Url,
    address::{self, display_host, is_local},
    closed_tabs::ClosedTabs,
    download_risk::is_risky,
    https_policy::HttpsPolicy,
    json_file,
    stores::*,
};
use serde_json::json;
use std::{collections::HashSet, path::PathBuf, time::{Instant, SystemTime, UNIX_EPOCH}};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::{Foundation::{HWND, RECT}, UI::WindowsAndMessaging::*};
use windows::core::{HSTRING, Result};

const ENGINES: [(&str, &str); 4] = [
    ("DuckDuckGo", DEFAULT_SEARCH),
    ("Google", "https://www.google.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
    ("Brave Search", "https://search.brave.com/search?q="),
];
const LIST_LIMIT: usize = 300;

/// What the browser remembers between runs.
pub struct Data {
    dir: PathBuf,
    history: HistoryStore,
    favorites: FavoritesStore,
    settings: SettingsStore,
    sessions: SessionStore,
    session: Session,
    placement: Option<window::Placement>,
}

impl Data {
    pub fn open(dir: &std::path::Path) -> std::io::Result<Self> {
        let sessions = SessionStore::open(dir);
        Ok(Self {
            history: HistoryStore::open(dir)?,
            favorites: FavoritesStore::open(dir)?,
            settings: SettingsStore::open(dir)?,
            session: sessions.load()?,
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
    ready: bool,
    chrome_height: i32,
    tabs: Vec<Tab>,
    active: TabId,
    policy: HttpsPolicy,
    maximize: bool,
    focus: Option<Focus>,
    /// Hosts whose certificate was bad; they never get a lock.
    bad_hosts: HashSet<String>,
    find: Option<String>,
    notice: String,
    fullscreen: Option<WINDOWPLACEMENT>,
    last_state: String,
    last_layout: Option<(RECT, RECT, TabId, bool)>,
}

impl Window {
    fn tab(&mut self) -> Option<&mut Tab> {
        let active = self.active;
        self.tabs.iter_mut().find(|t| t.id == active)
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
    environment: ICoreWebView2Environment,
    engine_version: String,
    history: HistoryStore,
    favorites: FavoritesStore,
    settings: SettingsStore,
    sessions: SessionStore,
    saved_session: Session,
    closed: ClosedTabs,
    windows: Vec<Window>,
    next_id: usize,
    downloads: Vec<Download>,
    /// Closed tabs kept alive, blank and hidden, until their downloads finish.
    finishing: Vec<(WindowId, TabId, ICoreWebView2Controller)>,
    /// A view that exists only while website data is being cleared.
    cleaner: Option<ICoreWebView2Controller>,
    data_dir: PathBuf,
    placement: Option<window::Placement>,
    windows_dark: bool,
    started: Instant,
}

impl App {
    pub fn new(data: Data) -> webview2_com::Result<Self> {
        let environment = engine::create_environment(&data.dir)?;
        Ok(Self {
            engine_version: engine::text(|v| unsafe { environment.BrowserVersionString(v) }),
            environment,
            history: data.history,
            favorites: data.favorites,
            settings: data.settings,
            saved_session: data.session,
            sessions: data.sessions,
            data_dir: data.dir,
            placement: data.placement,
            cleaner: None,
            closed: ClosedTabs::default(),
            windows: Vec::new(),
            next_id: 1,
            downloads: Vec::new(),
            finishing: Vec::new(),
            windows_dark: window::windows_is_dark(),
            started: Instant::now(),
        })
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
        let hwnd = window::create(id, self.dark(private), self.placement.filter(|_| !private))?;
        let policy = HttpsPolicy::default();
        let mut urls = Vec::new();
        let mut selected = 0;
        if !private && self.settings.restore_tabs() {
            selected = self.saved_session.active;
            urls = self.saved_session.urls.iter().filter_map(|u| Url::parse(u).ok())
                .filter(|u| matches!(u.scheme(), "http" | "https")).collect();
        }
        let mut tabs: Vec<Tab> = urls.into_iter().map(|u| Tab::new(self.id(), Some(u), policy.for_another_tab())).collect();
        if tabs.is_empty() {
            tabs.push(Tab::new(self.id(), None, policy.for_another_tab()));
        }
        let active = tabs[selected.min(tabs.len() - 1)].id;
        self.windows.push(Window {
            id, hwnd, private, ui: None, ready: false, chrome_height: 0, tabs, active, policy, focus: None,
            maximize: !private && self.placement.is_some_and(|p| p.maximized),
            bad_hosts: HashSet::new(), find: None, notice: String::new(), fullscreen: None, last_state: String::new(),
            last_layout: None,
        });
        engine::create_view(&self.environment, hwnd, Profile::Interface, move |result| post(Event::UiReady(id, result)))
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
            Event::SecondLaunch { private: true } => self.report(|app| app.open_window(true)),
            Event::SecondLaunch { private: false } => match self.windows.iter().find(|w| !w.private) {
                Some(w) => unsafe {
                    if IsIconic(w.hwnd).as_bool() {
                        let _ = ShowWindow(w.hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(w.hwnd);
                },
                None => self.report(|app| app.open_window(false)),
            },
            Event::ThemeChanged => {
                self.windows_dark = window::windows_is_dark();
                self.apply_theme();
            }
            Event::Resized(id) => {
                if let Some(w) = self.window(id) {
                    for controller in w.ui.iter().map(|u| &u.0).chain(w.tabs.iter().filter_map(|t| t.controller.as_ref())) {
                        unsafe {
                            let _ = controller.NotifyParentWindowPositionChanged();
                        }
                    }
                }
            }
            Event::Focused(id) => {
                if let Some(w) = self.window(id) {
                    w.focus_page();
                }
            }
            Event::CloseWindow(id) => self.close_window(id),
            Event::Shortcut(id, shortcut) => self.shortcut(id, shortcut),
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
            Event::Started { tab, url } => {
                if let Some(t) = self.find_tab(tab) {
                    t.loading = true;
                    t.prompts.clear();
                    let host = |u: Option<&Url>| u.and_then(|u| u.host_str().map(str::to_owned));
                    if t.upgrade.is_some() && host(t.upgrade.as_ref().map(|u| &u.original)) != host(url.as_ref()) {
                        t.set_upgrade(None);
                    }
                }
            }
            Event::Upgrade { tab, url } => {
                if let Some(t) = self.find_tab(tab) {
                    let mut secure = url.clone();
                    if secure.set_scheme("https").is_ok() {
                        t.load(&secure);
                        t.set_upgrade(Some(Upgrade { original: url, guessed: false }));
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
            Event::Loaded { tab, error_page } => {
                if let Some(t) = self.find_tab(tab) {
                    t.sync();
                    t.error_page = error_page;
                    if !error_page {
                        t.set_upgrade(None);
                        t.policy.borrow_mut().settle();
                    }
                }
            }
            Event::Finished { tab, ok, status } => self.finished(tab, ok, status),
            Event::Changed(tab) => {
                if let Some(t) = self.find_tab(tab) {
                    t.sync();
                }
            }
            Event::BadCertificate { tab, host } => {
                if let Some(w) = self.window_of(tab) {
                    w.bad_hosts.insert(host);
                }
            }
            Event::Permission { tab, request } => {
                let id = self.id();
                if let Some(t) = self.find_tab(tab) {
                    match t.decisions.get(&(request.origin.origin().ascii_serialization(), request.kind)) {
                        Some(true) => request.allow(),
                        Some(false) => {}
                        None => t.prompts.push_back((id, Prompt::Permission(request))),
                    }
                }
            }
            Event::NewWindow { tab, opener } => {
                let id = self.id();
                if let Some(w) = self.window_of(tab) {
                    let mut new = Tab::new(id, None, w.policy.for_another_tab());
                    new.view = View::Web;
                    new.from_page = true;
                    new.opener = Some(opener);
                    let at = w.tabs.iter().position(|t| t.id == tab).map_or(w.tabs.len(), |i| i + 1);
                    w.tabs.insert(at, new);
                    let window = w.id;
                    self.select(window, id);
                }
            }
            Event::PopupBlocked { tab, url } => {
                let id = self.id();
                if let (Some(t), Ok(url)) = (self.find_tab(tab), Url::parse(&url))
                    && matches!(url.scheme(), "http" | "https")
                    && !t.prompts.iter().any(|(_, p)| matches!(p, Prompt::Popup { .. }))
                {
                    let from = t.committed.as_ref().map(display_host).unwrap_or_default();
                    t.prompts.push_back((id, Prompt::Popup { from, url }));
                }
            }
            Event::PageClosedItself(tab) => {
                // The engine also asks this of a tab that only held a download.
                if self.downloads.iter().any(|d| d.tab == tab && d.needs_answer()) {
                    if let Some(t) = self.find_tab(tab) {
                        t.closes_when_answered = true;
                    }
                } else {
                    self.close_tab(tab);
                }
            }
            Event::Download { tab, operation, path } => {
                let id = self.id();
                let window = self.window_of(tab).map_or(0, |w| w.id);
                let download = Download::new(id, tab, window, path, operation);
                if let Some(t) = self.find_tab(tab) {
                    t.settle();
                    // The engine's prompt belongs to the page's view, so that must stay visible for it.
                    if t.committed.is_none() && t.is_web() && !download.needs_answer() {
                        t.view = View::Downloads;
                    }
                }
                self.downloads.insert(0, download);
            }
            Event::DownloadChanged => {
                self.downloads.iter_mut().for_each(Download::update);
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
                let answered: Vec<TabId> = self.windows.iter()
                    .filter(|w| w.tabs.len() > 1)
                    .flat_map(|w| &w.tabs)
                    .filter(|t| t.closes_when_answered && !self.downloads.iter().any(|d| d.tab == t.id && d.needs_answer()))
                    .map(|t| t.id)
                    .collect();
                for tab in answered {
                    self.close_tab(tab);
                }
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
            Event::CleanerReady(result) => {
                let started = result.and_then(|controller| {
                    let core = unsafe { controller.CoreWebView2()? };
                    self.cleaner = Some(controller);
                    engine::clear_data(&core)
                });
                if started.is_err() {
                    post(Event::DataCleared(false));
                }
            }
            Event::DataCleared(ok) => {
                if let Some(controller) = self.cleaner.take() {
                    unsafe {
                        let _ = controller.Close();
                    }
                }
                let notice = if ok { "Browsing data cleared." } else { "Some browsing data couldn't be cleared. Try again." };
                self.windows.iter_mut().for_each(|w| w.notice = notice.into());
            }
        }
        self.refresh();
    }

    fn report(&mut self, action: impl FnOnce(&mut Self) -> Result<()>) {
        if let Err(error) = action(self) {
            window::tell(None, &format!("The browser window couldn't be opened. {}", error.message()));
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
        match result.and_then(|c| engine::setup_interface(&environment, &c, id).map(|core| (c, core))) {
            Ok(ui) => w.ui = Some(ui),
            Err(error) => {
                window::tell(Some(w.hwnd), &format!("The browser window couldn't be opened. {}", error.message()));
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
        let (window, private) = (w.id, w.private);
        w.last_layout = None;
        let Some(policy) = w.tabs.iter().find(|t| t.id == id).map(|t| t.policy.clone()) else { return };
        let result = result.and_then(|controller| {
            let core = engine::setup_site(&environment, &controller, window, id, policy)?;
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

    fn finished(&mut self, tab: TabId, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS) {
        let Some(t) = self.find_tab(tab) else { return };
        t.sync();
        if ok {
            t.settle();
            let Some(url) = t.committed.clone() else { return };
            let title = t.title.clone();
            let Some(w) = self.window_of(tab) else { return };
            let private = w.private;
            if !private && matches!(url.scheme(), "http" | "https")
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
            self.windows.iter_mut().for_each(|w| w.notice = format!("Changes couldn't be saved: {error}"));
        }
    }

    fn select(&mut self, window: WindowId, tab: TabId) {
        let environment = self.environment.clone();
        let Some(w) = self.window(window) else { return };
        if w.active != tab {
            Self::close_find(w);
        }
        w.active = tab;
        let (hwnd, private) = (w.hwnd, w.private);
        let Some(t) = w.tab() else { return };
        if t.is_web() && t.core.is_none() && !t.creating {
            t.creating = true;
            t.loading = t.pending.is_some();
            let profile = if private { Profile::Private } else { Profile::Normal };
            if engine::create_view(&environment, hwnd, profile, move |r| post(Event::TabReady(tab, r))).is_err() {
                t.creating = false;
                t.view = View::Crashed;
            }
        }
        if t.view == View::Start { w.focus_ui("address") } else { w.focus_page() }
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
        let id = self.id();
        if let Some(w) = self.window(window) {
            w.tabs.push(Tab::new(id, url, w.policy.for_another_tab()));
            self.select(window, id);
        }
    }

    fn close_tab(&mut self, id: TabId) {
        let Some(w) = self.window_of(id) else { return };
        let (window, hwnd) = (w.id, w.hwnd);
        if w.tabs.len() == 1 {
            return self.close_window(window);
        }
        // Its prompt would be gone with the tab, so the download could never finish.
        if self.downloads.iter().any(|d| d.tab == id && d.needs_answer()) {
            if !window::confirm(hwnd, "A download in this tab is waiting for your answer. Close the tab and cancel the download?") {
                return;
            }
            for download in self.downloads.iter().filter(|d| d.tab == id && d.needs_answer()) {
                unsafe {
                    let _ = download.operation.Cancel();
                }
            }
            self.downloads.iter_mut().for_each(Download::update);
        }
        let Some(w) = self.window(window) else { return };
        let private = w.private;
        let Some(at) = w.tabs.iter().position(|t| t.id == id) else { return };
        let mut tab = w.tabs.remove(at);
        let next = w.tabs[at.min(w.tabs.len() - 1)].id;
        let was_active = w.active == id;
        tab.set_upgrade(None);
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
    }

    fn close_window(&mut self, id: WindowId) {
        let Some(w) = self.windows.iter().find(|w| w.id == id) else { return };
        let (hwnd, private) = (w.hwnd, w.private);
        let busy = |d: &Download| d.active() && d.window == id;
        if self.downloads.iter().any(busy)
            && !window::confirm(hwnd, "A download hasn't finished. Close the window and stop the download?")
        {
            return;
        }
        for download in self.downloads.iter().filter(|d| busy(d)) {
            unsafe {
                let _ = download.operation.Cancel();
            }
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
        let waiting: Vec<TabId> = self.downloads.iter().filter(|d| d.needs_answer()).map(|d| d.tab).collect();
        let Some(w) = self.window(window) else { return };
        w.notice.clear();
        let id = w.active;
        if let Some(t) = w.tab() {
            t.view = if t.committed.is_some() || t.pending.is_some() || waiting.contains(&t.id) { View::Web } else { View::Start };
        }
        self.select(window, id);
    }

    fn history_step(&mut self, window: WindowId, back: bool) {
        let covered = self.window(window).and_then(Window::tab).is_some_and(|t| !t.is_web() && t.view != View::Start);
        if back && covered {
            return self.command(window, Command::InsecureBack);
        }
        if let Some(t) = self.window(window).and_then(Window::tab).filter(|t| t.core.is_some()) {
            t.view = View::Web;
        }
        self.page(window, |_, core| unsafe {
            let _ = if back { core.GoBack() } else { core.GoForward() };
        });
    }

    fn shortcut(&mut self, id: WindowId, shortcut: Shortcut) {
        let Some(w) = self.window(id) else { return };
        let ids: Vec<TabId> = w.tabs.iter().map(|t| t.id).collect();
        let at = ids.iter().position(|t| *t == w.active).unwrap_or(0);
        match shortcut {
            Shortcut::NewTab => self.new_tab(id, None),
            Shortcut::CloseTab => self.close_tab(ids[at]),
            Shortcut::ReopenTab => {
                if !w.private && let Some(url) = self.closed.pop().and_then(|u| Url::parse(&u).ok()) {
                    self.new_tab(id, Some(url));
                }
            }
            Shortcut::NextTab => self.select(id, ids[(at + 1) % ids.len()]),
            Shortcut::PreviousTab => self.select(id, ids[(at + ids.len() - 1) % ids.len()]),
            Shortcut::Tab(n) => {
                if let Some(tab) = ids.get(n) {
                    self.select(id, *tab);
                }
            }
            Shortcut::LastTab => self.select(id, ids[ids.len() - 1]),
            Shortcut::FocusAddress => w.focus_ui("address"),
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
                }
            }
            Shortcut::History => self.show(id, View::History),
            Shortcut::Downloads => self.show(id, View::Downloads),
            Shortcut::PrivateWindow => self.report(|app| app.open_window(true)),
            Shortcut::ZoomIn => self.zoom(id, 1.1),
            Shortcut::ZoomOut => self.zoom(id, 1.0 / 1.1),
            Shortcut::ZoomReset => self.zoom(id, 0.0),
        }
    }

    fn zoom(&mut self, window: WindowId, factor: f64) {
        self.page(window, |controller, _| unsafe {
            let mut now = 1.0;
            let _ = controller.ZoomFactor(&mut now);
            let _ = controller.SetZoomFactor(if factor == 0.0 { 1.0 } else { (now * factor).clamp(0.25, 5.0) });
        });
    }

    fn menu(&mut self, id: WindowId, x: i32, y: i32) {
        let mut zoom = 1.0;
        self.page(id, |controller, _| unsafe {
            let _ = controller.ZoomFactor(&mut zoom);
        });
        let Some(w) = self.window(id) else { return };
        let hwnd = w.hwnd;
        let y = y + window::top_strip(hwnd);
        let page = w.tab().filter(|t| t.is_web()).and_then(|t| t.page()).map(Url::to_string);
        let mut items: Vec<(usize, String)> = Vec::new();
        if let Some(url) = &page {
            let label = if self.favorites.contains(url) { "Remove from favorites" } else { "Add to favorites" };
            items.push((1, format!("{label}\tCtrl+D")));
        }
        items.push((2, "Favorites".into()));
        items.push((3, "History\tCtrl+H".into()));
        items.push((0, String::new()));
        items.push((4, "New private window\tCtrl+Shift+N".into()));
        if page.is_some() {
            items.push((0, String::new()));
            items.push((5, "Find in page\tCtrl+F".into()));
            items.push((6, "Zoom in\tCtrl+Plus".into()));
            items.push((7, "Zoom out\tCtrl+Minus".into()));
            items.push((8, format!("Actual size ({:.0}% now)\tCtrl+0", zoom * 100.0)));
        }
        items.push((0, String::new()));
        items.push((9, "Settings".into()));
        match window::menu(hwnd, x, y, &items) {
            1 => self.shortcut(id, Shortcut::Favorite),
            2 => self.show(id, View::Favorites),
            3 => self.show(id, View::History),
            4 => self.shortcut(id, Shortcut::PrivateWindow),
            5 => self.shortcut(id, Shortcut::Find),
            6 => self.shortcut(id, Shortcut::ZoomIn),
            7 => self.shortcut(id, Shortcut::ZoomOut),
            8 => self.shortcut(id, Shortcut::ZoomReset),
            9 => self.show(id, View::Settings),
            _ => {}
        }
    }

    fn command(&mut self, id: WindowId, command: Command) {
        let environment = self.environment.clone();
        let Some(w) = self.window(id) else { return };
        let hwnd = w.hwnd;
        match command {
            Command::Ready => {
                w.ready = true;
                w.last_state.clear();
                w.last_layout = None;
                let (active, maximize) = (w.active, w.maximize);
                self.refresh();
                window::show(hwnd, maximize);
                self.select(id, active);
            }
            Command::ChromeHeight { height } => w.chrome_height = height.clamp(0, 1000),
            Command::Go { text } => {
                let (url, fallback) = address::resolve_typed(&text, self.settings.search_prefix());
                self.navigate(id, url);
                if let Some(t) = self.window(id).and_then(Window::tab) {
                    t.set_upgrade(fallback.map(|original| Upgrade { original, guessed: true }));
                }
            }
            Command::Open { url } => {
                if let Some(url) = Url::parse(&url).ok().filter(|u| matches!(u.scheme(), "http" | "https")) {
                    self.navigate(id, url);
                }
            }
            Command::Back => self.history_step(id, true),
            Command::Forward => self.history_step(id, false),
            Command::Reload => {
                let active = w.active;
                let Some(t) = w.tab().filter(|t| t.is_web() || t.view == View::Crashed) else { return };
                t.view = View::Web;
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
            Command::NewTab => self.new_tab(id, None),
            Command::CloseTab { id: tab } => self.close_tab(tab),
            Command::SelectTab { id: tab } => {
                if w.tabs.iter().any(|t| t.id == tab) {
                    self.select(id, tab);
                }
            }
            Command::MoveTab { id: tab, to } => {
                if let Some(from) = w.tabs.iter().position(|t| t.id == tab) {
                    let tab = w.tabs.remove(from);
                    w.tabs.insert(to.min(w.tabs.len()), tab);
                }
            }
            Command::Menu { x, y } => self.menu(id, x, y),
            Command::CloseView => self.close_view(id),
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
            Command::Answer { id: prompt, allow } => {
                // Only the question that was on screen can be answered.
                let Some(t) = w.tab().filter(|t| t.prompts.front().is_some_and(|(id, _)| *id == prompt)) else { return };
                match t.prompts.pop_front().map(|(_, p)| p) {
                    Some(Prompt::Permission(request)) => {
                        t.decisions.insert((request.origin.origin().ascii_serialization(), request.kind), allow);
                        if allow {
                            request.allow();
                        }
                        w.focus_page();
                    }
                    Some(Prompt::Popup { url, .. }) if allow => self.new_tab(id, Some(url)),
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
                let message = json!({ "type": "list", "kind": kind, "items": items });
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
                self.command(id, Command::Library { kind, query: String::new() });
            }
            Command::ClearHistory => {
                if window::confirm(hwnd, "Clear all history? This can't be undone.") {
                    let saved = self.history.clear();
                    self.closed = ClosedTabs::default();
                    self.check(saved);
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
            Command::ClearData => {
                if window::confirm(hwnd, "Clear history, cookies and saved website files? You'll be signed out of websites.") {
                    self.clear_data();
                }
            }
            Command::ShowDownloads => self.show(id, View::Downloads),
            Command::DownloadCancel { id: download } => {
                if let Some(d) = self.downloads.iter().find(|d| d.id == download) {
                    unsafe {
                        let _ = d.operation.Cancel();
                    }
                }
            }
            Command::DownloadReview { id: download } => {
                let Some(tab) = self.downloads.iter().find(|d| d.id == download && d.needs_answer()).map(|d| d.tab) else { return };
                if let Some(t) = self.find_tab(tab) {
                    t.view = View::Web;
                    self.select(id, tab);
                    // The prompt can only open on a view that is showing.
                    self.refresh();
                    self.page(id, |_, core| unsafe {
                        use windows::core::Interface;
                        let _ = core.cast::<ICoreWebView2_9>().and_then(|c| c.OpenDefaultDownloadDialog());
                    });
                }
            }
            Command::DownloadOpen { id: download } => {
                let Some(d) = self.downloads.iter().find(|d| d.id == download && d.done()) else { return };
                let name = d.name();
                let question = format!("\"{name}\" from {} can run programs on this computer. Open it only if you trust where it came from.\n\nOpen it?", d.from);
                if (!is_risky(&name) || window::confirm(hwnd, &question)) && !window::open_file(hwnd, &d.path) {
                    self.notice(id, "The file couldn't be opened. It may have been moved or deleted.");
                }
            }
            Command::DownloadShow { id: download } => {
                if let Some(d) = self.downloads.iter().find(|d| d.id == download && d.done()) {
                    window::show_in_folder(hwnd, &d.path);
                }
            }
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
            w.notice = text.into();
        }
    }

    fn clear_data(&mut self) {
        let saved = self.history.clear();
        self.closed = ClosedTabs::default();
        self.downloads.retain(Download::active);
        self.check(saved);
        let normal = self.windows.iter().filter(|w| !w.private);
        if let Some(core) = normal.flat_map(|w| &w.tabs).find_map(|t| t.core.clone()) {
            if engine::clear_data(&core).is_err() {
                post(Event::DataCleared(false));
            }
            return;
        }
        // No normal page is open, so make a hidden view just to clear the data.
        if let Some(w) = self.windows.first()
            && engine::create_view(&self.environment, w.hwnd, Profile::Normal, |r| post(Event::CleanerReady(r))).is_err()
        {
            post(Event::DataCleared(false));
        }
    }

    fn apply_theme(&mut self) {
        let normal = self.dark(false);
        for w in &self.windows {
            let dark = w.private || normal;
            window::set_dark(w.hwnd, dark);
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
            let _ = std::process::Command::new(program).args(std::env::args_os().skip(1)).arg("--restart").spawn();
        }
        std::process::exit(1);
    }

    /// Brings the screen and the saved session up to date with the state.
    fn refresh(&mut self) {
        for i in 0..self.windows.len() {
            let dark = self.dark(self.windows[i].private);
            self.layout(i, dark);
            self.send_state(i, dark);
            self.windows[i].move_focus();
        }
        self.save_session();
        if self.windows.is_empty() {
            unsafe { PostQuitMessage(0) };
        }
    }

    fn layout(&mut self, i: usize, dark: bool) {
        let w = &mut self.windows[i];
        let wants_fullscreen = w.tab().is_some_and(|t| t.wants_fullscreen());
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
        let ui_bottom = if web && (w.chrome_height > 0) { split } else { height };
        let ui = RECT { left: 0, top, right: width, bottom: ui_bottom };
        let site = RECT { left: 0, top: split, right: width, bottom: height };
        let layout = (ui, site, w.active, web);
        if w.last_layout == Some(layout) || width == 0 {
            return;
        }
        w.last_layout = Some(layout);
        let color = if dark { COREWEBVIEW2_COLOR { A: 255, R: 0x1d, G: 0x1d, B: 0x1f } } else { COREWEBVIEW2_COLOR { A: 255, R: 255, G: 255, B: 255 } };
        unsafe {
            use windows::core::Interface;
            if let Some((controller, _)) = &w.ui {
                if let Ok(controller) = controller.cast::<ICoreWebView2Controller2>() {
                    let _ = controller.SetDefaultBackgroundColor(color);
                }
                let _ = controller.SetBounds(ui);
                let _ = controller.SetIsVisible(w.fullscreen.is_none());
            }
            for t in &w.tabs {
                if let Some(controller) = &t.controller {
                    let front = web && t.id == w.active;
                    if front {
                        let _ = controller.SetBounds(site);
                    }
                    let _ = controller.SetIsVisible(front);
                }
            }
        }
    }

    fn send_state(&mut self, i: usize, dark: bool) {
        let w = &self.windows[i];
        let Some(t) = w.tabs.iter().find(|t| t.id == w.active) else { return };
        let url = t.url();
        let loaded = t.committed.is_some() && !t.error_page;
        let security = match url {
            None => "none",
            Some(u) if u.host_str().is_some_and(|h| w.bad_hosts.contains(h)) => "insecure",
            // The lock is only for a secure page that has really loaded.
            Some(u) if u.scheme() == "https" => if loaded { "secure" } else { "none" },
            Some(u) if is_local(u) => "local",
            Some(_) => "insecure",
        };
        let prompt = t.prompts.front().filter(|_| t.is_web()).map(|(id, p)| match p {
            Prompt::Permission(request) => {
                let wish = match request.kind {
                    "Camera" => "use your camera",
                    "Microphone" => "use your microphone",
                    "Geolocation" => "know your location",
                    "Notifications" => "show notifications",
                    "MultipleDownloads" => "download several files",
                    _ => "see what you have copied",
                };
                json!({ "text": format!("{} wants to {wish}.", display_host(&request.origin)), "id": id, "allow": "Allow", "deny": "Don't allow" })
            }
            Prompt::Popup { from, url } => json!({
                "text": format!("{from} tried to open a new window from {}.", display_host(url)), "id": id, "allow": "Open", "deny": "Ignore" }),
        });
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
        let blank = if t.is_web() && t.from_page { "about:blank" } else { "" };
        let engine = ENGINES.iter().find(|(_, p)| *p == self.settings.search_prefix()).map(|(n, _)| *n);
        let state = json!({
            "type": "state", "private": w.private, "dark": dark, "maximized": window::is_maximized(w.hwnd),
            "fullscreen": w.fullscreen.is_some(), "active": w.active, "view": t.view_name(),
            "tabs": w.tabs.iter().map(|t| json!({ "id": t.id, "title": t.label(), "loading": t.loading })).collect::<Vec<_>>(),
            "address": url.map_or(blank, Url::as_str),
            "host": url.map_or(blank.to_owned(), display_host),
            "security": security, "loading": t.loading, "can_back": t.can_back() || !matches!(t.view, View::Web | View::Start),
            "can_forward": t.can_forward(), "prompt": prompt, "find": find, "notice": w.notice,
            "favorites": self.favorites.search(""),
            "downloads": self.downloads.iter().filter(|d| d.window == w.id).map(Download::describe).collect::<Vec<_>>(),
            "settings": { "engines": ENGINES.map(|(n, _)| n), "engine": engine, "theme": self.settings.theme(),
                "restore": self.settings.restore_tabs(), "version": env!("CARGO_PKG_VERSION"), "engine_version": self.engine_version },
        });
        let text = state.to_string();
        let title = if w.private { "Browser (private)".to_owned() } else { format!("{} - Browser", t.label()) };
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
        let session = if self.settings.restore_tabs() {
            let Some(w) = self.windows.iter().find(|w| !w.private) else { return };
            let kept: Vec<_> = w.tabs.iter().filter_map(|t| Some((t.id, t.page()?.to_string()))).collect();
            Session {
                active: kept.iter().position(|(id, _)| *id == w.active).unwrap_or(0),
                urls: kept.into_iter().map(|(_, url)| url).collect(),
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

fn entry(url: &Url, title: String) -> PageEntry {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    PageEntry { url: url.to_string(), title, at }
}
