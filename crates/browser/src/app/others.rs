//! The other profiles. Each is a Dust of its own, and they take each other's place, so that it looks like one window.

use super::*;
use browser_core::profiles::GUEST;

/// A window that asked for another profile in its place. It stays until that one is really showing.
pub(super) struct Leaving {
    window: WindowId,
    /// The tab that went with it. It is closed here once it has arrived there.
    tab: Option<TabId>,
    since: Instant,
}

const PATIENCE: Duration = Duration::from_secs(30);

impl App {
    /// Shows another profile where this window is, and takes a tab there if one is given.
    pub(super) fn switch_profile(&mut self, window: WindowId, person: &str, tab: Option<TabId>) {
        self.reload_profiles();
        if self.refuses(window) || person == self.person && self.window(window).is_some_and(|w| !w.private) {
            return;
        }
        let Some(folder) = self.profiles.folder(&self.root, person) else { return self.notice(window, "The profile couldn't be opened.") };
        let Some(w) = self.window(window) else { return };
        if w.private {
            // A private window belongs to nobody's row of tabs, so it stays as it is.
            let person = person.to_owned();
            return self.open_profile(window, &person);
        }
        if w.fullscreen.is_some() {
            return self.notice(window, "Profiles are switched outside full screen.");
        }
        let url = match tab {
            None => None,
            Some(tab) => match w.tabs.iter().find(|t| t.id == tab).and_then(|t| t.page()) {
                Some(url) => Some(url.to_string()),
                None => return,
            },
        };
        let from = w.hwnd.0 as isize;
        // Pressed twice, it must not start twice.
        if self.leaving.as_ref().is_some_and(|l| l.window == window && l.since.elapsed() < Duration::from_millis(400)) {
            return;
        }
        self.popup.close();
        let arrival = Arrival { from, url };
        let started = crate::call(&folder, &arrival) || {
            let start = || {
                let mut program = std::process::Command::new(std::env::current_exe()?);
                program.arg("--data-dir").arg(&self.root).arg("--profile").arg(person).arg("--instead-of").arg(from.to_string());
                if let Some(url) = &arrival.url {
                    program.arg("--open").arg(url);
                }
                // Two engines can't share the port of the tests.
                #[cfg(debug_assertions)]
                if let Some((port, rest)) = std::env::var("BROWSER_TEST_ARGUMENTS").ok().as_deref().and_then(|a| a.strip_prefix("--remote-debugging-port=")?.split_once(' '))
                    && let Ok(port) = port.parse::<u16>()
                {
                    program.env("BROWSER_TEST_ARGUMENTS", format!("--remote-debugging-port={} {rest}", port + 50));
                }
                window::let_others_forward();
                program.spawn()
            };
            start().is_ok()
        };
        if !started {
            return self.notice(window, "The profile couldn't be opened.");
        }
        self.leaving = Some(Leaving { window, tab, since: Instant::now() });
    }

    /// Another profile wants this one in the place of its window.
    pub(super) fn arrive(&mut self, arrival: Arrival) {
        self.reload_profiles(); // some may be new since this one stepped aside
        let waiting = self.windows.iter().find(|w| w.aside && !w.private).map(|w| (w.id, w.hwnd));
        // One that is open somewhere else stays where the person put it.
        let open = self.windows.iter().find(|w| !w.private && w.ready).map(|w| (w.id, w.hwnd));
        match (waiting, open) {
            (Some((id, hwnd)), _) => {
                if let Some(w) = self.window(id) {
                    w.aside = false;
                }
                window::show_instead(hwnd, false, arrival.from);
                self.open_arrived(id, arrival.url);
                self.refresh();
                window::say_taken(arrival.from, false);
            }
            (None, Some((id, hwnd))) => {
                window::bring_forward(hwnd);
                self.open_arrived(id, arrival.url);
                window::say_taken(arrival.from, true);
            }
            // Only private windows, or one that is just starting.
            (None, None) => {
                self.arriving = Some(arrival);
                if !self.windows.iter().any(|w| !w.private) {
                    self.report(|app| app.open_window(false));
                }
            }
        }
    }

    pub(super) fn open_arrived(&mut self, window: WindowId, url: Option<String>) {
        let Some(url) = url.and_then(|u| Url::parse(&u).ok()).filter(|u| matches!(u.scheme(), "http" | "https")) else { return };
        if self.window(window).and_then(Window::tab).is_some_and(|t| t.view == View::Start && t.committed.is_none()) {
            self.navigate(window, url);
        } else {
            self.new_tab(window, Some(url));
        }
    }

    /// The other profile is showing now.
    pub(super) fn taken(&mut self, window: WindowId, stays: bool) {
        let Some(leaving) = self.leaving.take_if(|l| l.window == window && l.since.elapsed() < PATIENCE) else { return };
        let Some(w) = self.window(window) else { return };
        let hwnd = w.hwnd;
        if !stays {
            w.aside = true;
            window::step_aside(hwnd);
        }
        if let Some(tab) = leaving.tab {
            let only_one = w.in_row() == 1;
            // The window of this profile stays, also when that was its only tab.
            if only_one {
                self.new_tab(window, None);
            }
            self.close_tab(tab);
        }
    }

    pub(super) fn come_back(&mut self, id: WindowId) {
        let Some(w) = self.window(id) else { return };
        let hwnd = w.hwnd;
        if std::mem::take(&mut w.aside) {
            window::step_forward(hwnd);
        }
        window::bring_forward(hwnd);
    }

    pub(super) fn tell_others_gone(&mut self) {
        let own = self.profiles.list.iter().filter_map(|p| self.profiles.folder(&self.root, &p.id));
        for folder in own.chain((self.person == GUEST).then(|| self.data_dir.clone())) {
            if let Some(other) = crate::dispatcher_of(&folder) {
                unsafe {
                    let _ = PostMessageW(Some(other), WM_OTHERS_GONE, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(0));
                }
            }
        }
    }

    /// The person closed the one window they saw, so what waits behind it is closed too. Its tabs come back next time.
    pub(super) fn others_gone(&mut self) {
        let waiting: Vec<WindowId> = self.windows.iter().filter(|w| w.aside).map(|w| w.id).collect();
        if waiting.is_empty() || window::any_seen() {
            return;
        }
        for id in waiting {
            // A download, or a question about one, needs a window that can be seen.
            if self.downloads.iter().any(|d| d.window == id && d.active()) || self.held.iter().any(|h| h.window == id) {
                self.come_back(id);
            } else {
                self.close_window(id);
            }
        }
    }

    /// Another profile may have stopped without a word. Waiting for ever would keep this one open unseen.
    pub(super) fn look_around(&mut self) {
        if !self.windows.iter().any(|w| w.aside) || window::any_seen() {
            self.unseen = 0;
            return;
        }
        self.unseen += 1;
        if self.unseen > 1 && let Some(id) = self.windows.iter().find(|w| w.aside).map(|w| w.id) {
            self.unseen = 0;
            self.come_back(id);
        }
    }

    pub(super) fn person_menu(&mut self, window: WindowId, person: &str, anchor: Anchor) {
        self.reload_profiles();
        if person == self.person {
            return self.profile_menu(window, anchor);
        }
        let Some(p) = self.profiles.get(person) else { return };
        let groups = json!([[line(1, "forward", "Switch to this profile"), line(2, "window", "Open in its own window")], [line(3, "people", "Manage profiles")]]);
        let content = json!({ "type": "menu", "head": [p.name, p.color], "about": tr("Profile on this computer"), "groups": groups });
        self.open_popup(window, anchor, Kind::Other(person.to_owned()), content);
    }

    pub(super) fn person_menu_chosen(&mut self, window: WindowId, person: &str, id: usize) {
        match id {
            1 => self.switch_profile(window, person, None),
            2 => self.open_profile(window, person),
            3 => self.show(window, View::Profiles),
            _ => {}
        }
    }
}
