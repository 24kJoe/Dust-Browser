//! The window itself: the menu of its bar, its name, and what happens when a page can't be shown or wants to say something.

use super::*;

/// More at once would push everything else out of the row.
const DIALOGS_WAITING: usize = 20;

impl App {
    /// In place of the menu Windows has for every window. `x` and `y` are inside the window.
    pub(super) fn frame_menu(&mut self, window: WindowId, x: i32, y: i32) {
        let Some(w) = self.window(window) else { return };
        let (hwnd, private, focused) = (w.hwnd, w.private, w.only.is_some());
        let maximized = window::is_maximized(hwnd);
        let pages = w.tabs.iter().filter(|t| t.page().is_some()).count();
        let only_if = |mut row: serde_json::Value, possible: bool| { row["disabled"] = (!possible).into(); row };
        let mut groups = vec![vec![
            only_if(line(1, "restore", "Restore"), maximized), only_if(line(2, "move", "Move"), !maximized), only_if(line(3, "size", "Size"), !maximized),
            line(4, "minimize", "Minimize"), only_if(line(5, "maximize", "Maximize"), !maximized),
        ]];
        if !focused {
            let mut tabs = vec![line(10, "add", "New tab\tCtrl+T"), line(11, "window", "New window\tCtrl+N"), line(12, "private", "New private window\tCtrl+Shift+N")];
            if !private {
                tabs.push(only_if(line(13, "undo", "Reopen closed tab\tCtrl+Shift+T"), self.closed.newest().next().is_some()));
            }
            tabs.push(line(14, "search", "Search tabs\tCtrl+Shift+A"));
            groups.push(tabs);
            let mut more = Vec::new();
            if !private {
                more.push(only_if(line(15, "favorites", "Bookmark all tabs"), pages > 0));
            }
            more.push(line(16, "edit", "Name this window"));
            groups.push(more);
        }
        groups.push(vec![line(17, "paint", "Customize Dust"), line(18, "tasks", "Task manager")]);
        groups.push(vec![line(19, "close", "Close window\tAlt+F4")]);
        self.open_popup(window, Anchor { x, y, side: Side::Start }, Kind::Frame, json!({ "type": "menu", "groups": groups }));
    }

    pub(super) fn frame_chosen(&mut self, window: WindowId, id: usize, anchor: Anchor) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        match id {
            1 | 5 => self.command(window, Command::Maximize),
            2 => window::begin(hwnd, SC_MOVE),
            3 => window::begin(hwnd, SC_SIZE),
            4 => self.command(window, Command::Minimize),
            10 => self.shortcut(window, Shortcut::NewTab),
            11 => self.shortcut(window, Shortcut::NewWindow),
            12 => self.shortcut(window, Shortcut::PrivateWindow),
            13 => self.shortcut(window, Shortcut::ReopenTab),
            14 => self.shortcut(window, Shortcut::SearchTabs),
            15 => self.bookmark_all(window),
            16 => {
                let name = self.window(window).map(|w| w.name.clone()).unwrap_or_default();
                self.open_popup(window, anchor, Kind::WindowName, json!({ "type": "form", "label": tr("Name of this window"), "name": name, "groups": [] }));
            }
            17 => self.set_panel(window, Some(Panel::Customize)),
            18 => self.menu_chosen(window, 50, &[], anchor),
            19 => self.close_window(window),
            _ => {}
        }
    }

    fn bookmark_all(&mut self, window: WindowId) {
        let Some(w) = self.window(window).filter(|w| !w.private) else { return };
        let pages: Vec<PageEntry> = w.tabs.iter().filter_map(|t| Some(entry(t.page()?, t.label()))).collect();
        let mut added = 0;
        for page in pages {
            if !self.favorites.contains(&page.url) {
                added += 1;
                let saved = self.favorites.toggle(page);
                self.check(saved);
            }
        }
        self.send_bookmarks();
        let text = match added {
            0 => tr("All of these tabs are bookmarked already."),
            1 => tr("One tab was bookmarked."),
            _ => say!("{0} tabs were bookmarked.", added),
        };
        if let Some(w) = self.window(window) {
            w.notice = text;
        }
    }

    /// Dust's own page takes the place of the engine's when something went wrong. The engine's stays below it, with its more careful ways past a bad certificate.
    pub(super) fn explain(&mut self, tab: TabId, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS, http: i32) {
        let Some(t) = self.find_tab(tab) else { return };
        let failed = matches!(t.view, View::Failed { .. });
        if ok || status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED || status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED {
            // A download, or an attempt that was stopped, leaves the page that was there.
            if failed && !t.loading {
                t.view = if t.error_page && !ok { View::Failed { why: "stopped", http: 0 } } else { View::Web };
            }
            return;
        }
        if !t.is_page() || !t.error_page || t.loading {
            return;
        }
        let why = match status {
            COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "name",
            COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "offline",
            COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "slow",
            COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "refused",
            COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "broken",
            COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "circle",
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
                | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS => "certificate",
            COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => "answer",
            _ if http >= 400 => "answer",
            _ => "other",
        };
        t.view = View::Failed { why, http };
        t.error_name.clear();
        if let Some(core) = &t.core {
            let _ = engine::error_name(core, tab);
        }
    }

    pub(super) fn error_named(&mut self, tab: TabId, name: String) {
        let Some(t) = self.find_tab(tab) else { return };
        let View::Failed { why, .. } = &mut t.view else { return };
        if *why == "other" {
            *why = match name.as_str() {
                "ERR_CONNECTION_REFUSED" | "ERR_ADDRESS_UNREACHABLE" | "ERR_CONNECTION_FAILED" => "refused",
                "ERR_CONNECTION_RESET" | "ERR_CONNECTION_CLOSED" | "ERR_CONNECTION_ABORTED" => "broken",
                "ERR_TOO_MANY_REDIRECTS" => "circle",
                "ERR_INTERNET_DISCONNECTED" | "ERR_NETWORK_CHANGED" => "offline",
                "ERR_TIMED_OUT" | "ERR_CONNECTION_TIMED_OUT" => "slow",
                "ERR_EMPTY_RESPONSE" | "ERR_INVALID_HTTP_RESPONSE" => "answer",
                n if n.starts_with("ERR_CERT") || n.starts_with("ERR_SSL") => "certificate",
                n if n.starts_with("DNS_") || n == "ERR_NAME_NOT_RESOLVED" => "name",
                _ => "other",
            };
        }
        if !matches!(t.view, View::Failed { why: "", .. }) {
            t.error_name = name;
        }
    }

    pub(super) fn dialog_opened(&mut self, tab: TabId, request: DialogRequest) {
        let id = self.id();
        let Some(t) = self.find_tab(tab) else { return };
        t.dialogs += 1;
        // Leaving is never held back by a page that was told to be quiet.
        if t.quiet || t.prompts.len() > DIALOGS_WAITING {
            if request.kind == DialogKind::Leave {
                request.accept("");
            }
            return;
        }
        // The page stands still for this one, so it goes before what can wait.
        t.prompts.push_front((id, Prompt::Dialog(request)));
    }

    // The taskbar, and other programs

    /// The lines that a right click on Dust in the taskbar shows.
    pub fn fill_taskbar(&self) {
        if self.is_guest() || window::in_background() && window::test_setting("BROWSER_TEST_TASKBAR").is_none() {
            return;
        }
        let mut tasks = vec![(tr("New tab"), "--new-tab".to_owned()), (tr("New window"), "--new-window".to_owned()), (tr("New private window"), "--private".to_owned())];
        if self.profiles.list.len() > 1 {
            tasks.extend(self.profiles.list.iter().take(6).map(|p| (say!("Profile: {0}", p.name), format!("--profile {}", p.id))));
        }
        let made = crate::jump::fill(&tasks);
        #[cfg(debug_assertions)]
        if window::test_setting("BROWSER_TEST_TASKBAR").is_some() {
            let _ = std::fs::write(self.root.join("taskbar.txt"), format!("{made:?} {tasks:?}"));
        }
        let _ = made;
    }

    pub(super) fn launched(&mut self, launch: Launch) {
        let Some((id, hwnd)) = self.windows.iter().filter(|w| !w.private).min_by_key(|w| w.aside).map(|w| (w.id, w.hwnd)) else {
            return self.report(|app| app.open_window(false));
        };
        if launch == Launch::Window && self.window(id).is_some_and(|w| w.only.is_none()) {
            return self.report(|app| app.open_window(false));
        }
        self.come_back(id);
        window::bring_forward(hwnd);
        self.shortcut(id, Shortcut::NewTab);
    }

    /// Another program opened a link with Dust.
    pub(super) fn link_arrived(&mut self, arrival: Arrival) {
        let Some(id) = self.windows.iter().filter(|w| !w.private && w.ready).min_by_key(|w| w.aside).map(|w| w.id) else {
            self.arriving = Some(arrival);
            if !self.windows.iter().any(|w| !w.private) {
                self.report(|app| app.open_window(false));
            }
            return;
        };
        self.come_back(id);
        let link = arrival.url.as_deref().and_then(|u| Url::parse(u).ok()).filter(|u| matches!(u.scheme(), "http" | "https"));
        match (self.window(id).is_some_and(|w| w.only.is_some()), link) {
            (true, Some(url)) => self.keep_for_later(id, url),
            _ => self.open_arrived(id, arrival.url),
        }
    }
}
