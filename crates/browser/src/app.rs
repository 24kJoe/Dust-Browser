//! All browser state, and what happens for each event.

use crate::{downloads::Download, engine::{self, Profile}, events::*, shortcuts::Shortcut, tab::*, window};
use browser_core::{
    Url,
    address::{self, display_host, is_local},
    closed_tabs::ClosedTabs,
    download_risk::is_risky,
    https_policy::HttpsPolicy,
    stores::*,
};
use serde_json::json;
use std::{cell::RefCell, collections::HashSet, path::PathBuf, rc::Rc, time::{Instant, SystemTime, UNIX_EPOCH}};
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

struct Window {
    id: WindowId,
    hwnd: HWND,
    private: bool,
    ui: Option<(ICoreWebView2Controller, ICoreWebView2)>,
    ready: bool,
    chrome_height: i32,
    tabs: Vec<Tab>,
    active: TabId,
    policy: Rc<RefCell<HttpsPolicy>>,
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

    fn focus_ui(&self, field: &str) {
        if window::in_background() {
            return;
        }
        if let Some((controller, _)) = &self.ui {
            unsafe {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        self.send(&json!({ "type": "focus", "id": field }));
    }

    fn focus_page(&mut self) {
        if window::in_background() {
            return;
        }
        if let Some(controller) = self.tab().filter(|t| t.is_web()).and_then(|t| t.controller.clone()) {
            unsafe {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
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
    finishing: Vec<(TabId, ICoreWebView2Controller)>,
    windows_dark: bool,
    clear_when_ready: bool,
    started: Instant,
}

impl App {
    pub fn new(data_dir: PathBuf) -> webview2_com::Result<Self> {
        let environment = engine::create_environment(&data_dir)?;
        let sessions = SessionStore::open(&data_dir);
        Ok(Self {
            engine_version: engine::text(|v| unsafe { environment.BrowserVersionString(v) }),
            environment,
            history: HistoryStore::open(&data_dir),
            favorites: FavoritesStore::open(&data_dir),
            settings: SettingsStore::open(&data_dir),
            saved_session: sessions.load(),
            sessions,
            closed: ClosedTabs::default(),
            windows: Vec::new(),
            next_id: 1,
            downloads: Vec::new(),
            finishing: Vec::new(),
            windows_dark: window::windows_is_dark(),
            clear_when_ready: false,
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
        let hwnd = window::create(id, self.dark(private))?;
        let mut urls = Vec::new();
        let mut selected = 0;
        if !private && self.settings.restore_tabs() {
            selected = self.saved_session.active;
            urls = self.saved_session.urls.iter().filter_map(|u| Url::parse(u).ok())
                .filter(|u| matches!(u.scheme(), "http" | "https")).collect();
        }
        let mut tabs: Vec<Tab> = urls.into_iter().map(|u| Tab::new(self.id(), Some(u))).collect();
        if tabs.is_empty() {
            tabs.push(Tab::new(self.id(), None));
        }
        let active = tabs[selected.min(tabs.len() - 1)].id;
        self.windows.push(Window {
            id, hwnd, private, ui: None, ready: false, chrome_height: 0, tabs, active, policy: Rc::default(),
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
                    let host = |u: &Option<Url>| u.as_ref().and_then(|u| u.host_str().map(str::to_owned));
                    if t.upgrade.is_some() && host(&t.upgrade) != host(&url) {
                        t.set_upgrade(None);
                    }
                }
            }
            Event::Upgrade { tab, url } => {
                if let Some(t) = self.find_tab(tab) {
                    let mut secure = url.clone();
                    if secure.set_scheme("https").is_ok() {
                        t.navigate(secure);
                        t.set_upgrade(Some(url));
                    }
                }
            }
            Event::UpgradeTimeout(tab) => {
                if let Some(url) = self.find_tab(tab).and_then(|t| t.upgrade.clone()) {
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
                    if !error_page {
                        t.set_upgrade(None);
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
                if let Some(t) = self.find_tab(tab) {
                    match t.decisions.get(&(request.origin.origin().ascii_serialization(), request.kind)) {
                        Some(true) => request.allow(),
                        Some(false) => {}
                        None => t.prompts.push_back(Prompt::Permission(request)),
                    }
                }
            }
            Event::NewWindow { tab, opener } => {
                let id = self.id();
                if let Some(w) = self.window_of(tab) {
                    let mut new = Tab::new(id, None);
                    new.view = View::Web;
                    new.opener = Some(opener);
                    let at = w.tabs.iter().position(|t| t.id == tab).map_or(w.tabs.len(), |i| i + 1);
                    w.tabs.insert(at, new);
                    let window = w.id;
                    self.select(window, id);
                }
            }
            Event::PopupBlocked { tab, url } => {
                if let (Some(t), Ok(url)) = (self.find_tab(tab), Url::parse(&url))
                    && matches!(url.scheme(), "http" | "https")
                    && !t.prompts.iter().any(|p| matches!(p, Prompt::Popup { .. }))
                {
                    let from = t.committed.as_ref().map(display_host).unwrap_or_default();
                    t.prompts.push_back(Prompt::Popup { from, url });
                }
            }
            Event::PageClosedItself(tab) => self.close_tab(tab),
            Event::Download { tab, operation, path } => {
                let id = self.id();
                let private = self.window_of(tab).is_some_and(|w| w.private);
                if let Some(t) = self.find_tab(tab) {
                    t.set_upgrade(None);
                    t.loading = false;
                    if t.committed.is_none() && t.is_web() {
                        t.pending = None;
                        t.view = View::Downloads;
                    }
                }
                self.downloads.insert(0, Download::new(id, tab, private, path, operation));
            }
            Event::DownloadChanged => {
                self.downloads.iter_mut().for_each(Download::update);
                let downloads = &self.downloads;
                self.finishing.retain(|(tab, controller)| {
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
            Event::DataCleared(ok) => {
                let notice = if ok { "Browsing data cleared." } else { "Some browsing data couldn't be cleared. Try again." };
                self.windows.iter_mut().filter(|w| !w.private).for_each(|w| w.notice = notice.into());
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
        let Some(w) = self.window(id) else { return };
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
        let (window, policy, private) = (w.id, w.policy.clone(), w.private);
        w.last_layout = None;
        let result = result.and_then(|controller| {
            let core = engine::setup_site(&environment, &controller, window, id, policy)?;
            Ok((controller, core))
        });
        let dark = self.dark(private);
        let mut clear = None;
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
                    clear = Some(core.clone());
                    t.core = Some(core);
                },
                Err(_) => {
                    t.opener = None;
                    t.view = View::Crashed;
                }
            }
        }
        if let (true, false, Some(core)) = (self.clear_when_ready, private, clear) {
            self.clear_when_ready = false;
            let _ = engine::clear_data(&core);
        }
        if let Some(w) = self.window(window).filter(|w| w.active == id) {
            w.focus_page();
        }
    }

    fn warn_insecure(&mut self, tab: TabId, url: Url, after_error: bool) {
        if let Some(w) = self.window_of(tab) {
            w.policy.borrow_mut().upgrade_failed(url.host_str().unwrap_or_default());
        }
        if let Some(t) = self.find_tab(tab) {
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
            t.loading = false;
            t.set_upgrade(None);
            let Some(url) = t.committed.clone() else { return };
            let title = t.title.clone();
            let Some(w) = self.window_of(tab) else { return };
            if url.scheme() == "https" {
                w.policy.borrow_mut().clear_upgrade(url.host_str().unwrap_or_default());
            }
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
                }
            }
            COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED | COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => {
                t.loading = false;
                let failed = t.upgrade.clone();
                t.set_upgrade(None);
                if let (Some(url), Some(w)) = (failed, self.window_of(tab)) {
                    w.policy.borrow_mut().clear_upgrade(url.host_str().unwrap_or_default());
                }
            }
            _ => {
                t.loading = false;
                if let Some(url) = t.upgrade.clone() {
                    self.warn_insecure(tab, url, true);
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
            w.tabs.push(Tab::new(id, url));
            self.select(window, id);
        }
    }

    fn close_tab(&mut self, id: TabId) {
        let Some(w) = self.window_of(id) else { return };
        let window = w.id;
        if w.tabs.len() == 1 {
            return self.close_window(window);
        }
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
                    self.finishing.push((id, controller));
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
        let busy = |d: &Download| d.active() && d.private == private;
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
        // Files stay; the private list of them does not.
        if private {
            self.downloads.retain(|d| !d.private);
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
            if !private {
                for (_, controller) in self.finishing.drain(..) {
                    let _ = controller.Close();
                }
            }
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
            if let Some((controller, _)) = &w.ui {
                unsafe {
                    let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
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
                    self.refresh();
                    if let Some(w) = self.window(id) {
                        w.focus_ui("find-text");
                    }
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
                let active = w.active;
                self.refresh();
                window::show(hwnd);
                self.select(id, active);
            }
            Command::ChromeHeight { height } => w.chrome_height = height.clamp(0, 1000),
            Command::Go { text } => {
                let url = address::resolve(&text, self.settings.search_prefix());
                self.navigate(id, url);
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
                    t.set_upgrade(None);
                    t.loading = false;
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
            Command::InsecureContinue => {
                if let Some(View::Insecure { url, .. }) = w.tab().map(|t| &t.view) {
                    let url = url.clone();
                    w.policy.borrow_mut().allow_insecure(url.host_str().unwrap_or_default());
                    self.navigate(id, url);
                }
            }
            Command::Answer { allow } => {
                let Some(t) = w.tab() else { return };
                match t.prompts.pop_front() {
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
        self.downloads.retain(|d| d.active() || d.private);
        self.check(saved);
        let normal = self.windows.iter().filter(|w| !w.private);
        if let Some(core) = normal.flat_map(|w| &w.tabs).find_map(|t| t.core.clone()) {
            if engine::clear_data(&core).is_err() {
                post(Event::DataCleared(false));
            }
            return;
        }
        // No website is open yet, so start the engine for one tab just to clear its data.
        let environment = self.environment.clone();
        if let Some(w) = self.windows.iter_mut().find(|w| !w.private) {
            let hwnd = w.hwnd;
            if let Some(t) = w.tab().filter(|t| !t.creating) {
                let id = t.id;
                t.creating = engine::create_view(&environment, hwnd, Profile::Normal, move |r| post(Event::TabReady(id, r))).is_ok();
            }
            self.clear_when_ready = true;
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
        let security = match url {
            None => "none",
            Some(u) if u.scheme() == "https" && !u.host_str().is_some_and(|h| w.bad_hosts.contains(h)) => "secure",
            Some(u) if is_local(u) => "local",
            Some(_) => "insecure",
        };
        let prompt = t.prompts.front().filter(|_| t.is_web()).map(|p| match p {
            Prompt::Permission(request) => {
                let wish = match request.kind {
                    "Camera" => "use your camera",
                    "Microphone" => "use your microphone",
                    "Geolocation" => "know your location",
                    "Notifications" => "show notifications",
                    "MultipleDownloads" => "download several files",
                    _ => "see what you have copied",
                };
                json!({ "text": format!("{} wants to {wish}.", display_host(&request.origin)), "allow": "Allow", "deny": "Don't allow" })
            }
            Prompt::Popup { from, url } => json!({
                "text": format!("{from} tried to open a new window from {}.", display_host(url)), "allow": "Open", "deny": "Ignore" }),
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
        let engine = ENGINES.iter().find(|(_, p)| *p == self.settings.search_prefix()).map(|(n, _)| *n);
        let state = json!({
            "type": "state", "private": w.private, "dark": dark, "maximized": window::is_maximized(w.hwnd),
            "fullscreen": w.fullscreen.is_some(), "active": w.active, "view": t.view_name(),
            "tabs": w.tabs.iter().map(|t| json!({ "id": t.id, "title": t.label(), "loading": t.loading })).collect::<Vec<_>>(),
            "address": url.map(Url::as_str).unwrap_or_default(),
            "host": url.map(display_host).unwrap_or_default(),
            "security": security, "loading": t.loading, "can_back": t.can_back() || !matches!(t.view, View::Web | View::Start),
            "can_forward": t.can_forward(), "prompt": prompt, "find": find, "notice": w.notice,
            "favorites": self.favorites.search(""),
            "downloads": self.downloads.iter().filter(|d| d.private == w.private).map(Download::describe).collect::<Vec<_>>(),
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
