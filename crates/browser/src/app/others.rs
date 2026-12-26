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
    /// With a place on the screen it gets a window of its own there, and this one stays.
    pub(super) fn switch_profile(&mut self, window: WindowId, person: &str, tab: Option<TabId>, beside: Option<(i32, i32)>) {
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
        let arrival = Arrival { from, url, beside };
        let started = crate::call(&folder, &arrival) || {
            let start = || {
                let mut program = std::process::Command::new(std::env::current_exe()?);
                program.arg("--data-dir").arg(&self.root).arg("--profile").arg(person).arg("--instead-of").arg(from.to_string());
                if let Some((x, y)) = beside {
                    program.arg("--beside").arg(format!("{x},{y}"));
                }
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
        if arrival.from == 0 {
            return self.link_arrived(arrival);
        }
        self.reload_profiles(); // some may be new since this one stepped aside
        let waiting = self.windows.iter().find(|w| w.aside && !w.private).map(|w| (w.id, w.hwnd));
        // One that is open somewhere else stays where the person put it.
        let open = self.windows.iter().find(|w| !w.private && w.ready).map(|w| (w.id, w.hwnd));
        match (waiting, open) {
            (Some((id, hwnd)), _) => {
                if let Some(w) = self.window(id) {
                    w.aside = false;
                }
                match arrival.beside {
                    Some(at) => window::show_beside(hwnd, arrival.from, at),
                    None => window::show_instead(hwnd, false, arrival.from),
                }
                self.open_arrived(id, arrival.url);
                self.refresh();
                window::say_taken(arrival.from, arrival.beside.is_some());
            }
            (None, Some((id, hwnd))) => {
                if let Some(at) = arrival.beside {
                    window::put_at(hwnd, at);
                }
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

    /// A profile was pulled out of the row: it gets its own window there. Pulling the one that shows takes this window along, and the next one comes back in its place.
    pub(super) fn tear_profile(&mut self, window: WindowId, person: &str, x: i32, y: i32) {
        let Some(w) = self.window(window).filter(|w| w.fullscreen.is_none()) else { return };
        let hwnd = w.hwnd;
        let at = window::to_screen(hwnd, (x, y));
        // Dropping the profile chip over another Dust row joins the windows.
        if person == self.person
            && let Some(relative) = window::relative_behind(hwnd, POINT { x: at.0, y: at.1 })
        {
            return self.join_relative(window, relative);
        }
        let person_owned = person.to_owned();
        self.change_profiles(|p| { if p.get(&person_owned).is_some() && !p.separate.contains(&person_owned) { p.separate.push(person_owned); } });
        if person != self.person {
            return self.switch_profile(window, person, None, Some(at));
        }
        if window::others_wait() {
            window::call_back();
        } else if let Some(other) = self.profiles.list.iter().find(|p| p.id != self.person && !self.profiles.separate.contains(&p.id)).map(|p| p.id.clone()) {
            self.open_profile(window, &other);
        }
        window::put_at(hwnd, at);
    }

    /// Follows a window that is carried by its bar, and tells the profile below that it could join.
    pub(super) fn carried_near(&mut self, id: WindowId, mouse: POINT) {
        let Some(w) = self.windows.iter().find(|w| w.id == id && !w.private && w.only.is_none() && w.ready) else { return };
        let below = window::relative_behind(w.hwnd, mouse);
        self.near_relative(id, below);
    }

    /// Remembers what the window is over now, and gives back what it was over.
    pub(super) fn near_relative(&mut self, id: WindowId, now: Option<HWND>) -> Option<HWND> {
        let before = self.relative.take().filter(|(w, _)| *w == id).map(|(_, r)| r);
        self.relative = now.map(|r| (id, r));
        if before != now {
            before.into_iter().for_each(|r| window::say_near(r, false));
            now.into_iter().for_each(|r| window::say_near(r, true));
            if let Some(w) = self.window(id) {
                window::see_through(w.hwnd, now.is_some());
            }
        }
        before
    }

    /// This window goes behind that of another profile, with everything in it alive.
    pub(super) fn join_relative(&mut self, id: WindowId, relative: HWND) {
        let Some(w) = self.window(id).filter(|w| !w.private) else { return };
        w.aside = true;
        let hwnd = w.hwnd;
        let person = self.person.clone();
        self.change_profiles(|p| {
            p.separate.retain(|id| id != &person);
            if p.list.len() == 2 { p.separate.clear(); }
        });
        window::step_aside(hwnd);
        window::bring_forward(relative);
        self.refresh();
    }

    pub(super) fn copy_from_profile(&mut self, window: WindowId, from: &str, parts: &[ProfilePart]) {
        self.reload_profiles();
        let Some(folder) = self.profiles.folder(&self.root, from).filter(|_| from != self.person && !self.is_guest()) else { return };
        let done = self.copy_parts(&folder, parts);
        match done {
            Ok(()) => {
                let name = self.profiles.get(from).map(|p| p.name.clone()).unwrap_or_default();
                if let Some(w) = self.window(window) {
                    w.notice = say!("Copied from {0}. Passwords and cookies stayed there.", name);
                }
            }
            Err(e) => self.check(Err(e)),
        }
    }

    fn copy_parts(&mut self, folder: &std::path::Path, parts: &[ProfilePart]) -> std::io::Result<()> {
        // Everything is read before anything is changed.
        let theirs = if folder.join("look.json").exists() { Look::load(folder)? } else { Look::default() };
        let picture: String = json_file::load(&folder.join("background.json"))?;
        let wants = |part: ProfilePart| parts.contains(&part);
        let mut look = self.look.clone();
        if wants(ProfilePart::Themes) {
            look.style = theirs.style.clone();
            for saved in &theirs.saved {
                if !look.saved.contains(saved) {
                    look.saved.push(saved.clone());
                }
            }
        }
        if wants(ProfilePart::Appearance) {
            // Extensions belong to a profile, and so do their buttons.
            let own = look.buttons.iter().filter(|b| b.starts_with("ext:")).cloned();
            let buttons: Vec<String> = theirs.buttons.iter().filter(|b| !b.starts_with("ext:")).cloned().chain(own).collect();
            look = Look { density: theirs.density.clone(), buttons, address_left: theirs.address_left, full_address: theirs.full_address, bookmarks_bar: theirs.bookmarks_bar,
                clock: theirs.clock, home_bookmarks: theirs.home_bookmarks, ..look };
        }
        if wants(ProfilePart::Background) {
            (look.motes, look.dim) = (theirs.motes, theirs.dim);
            if theirs.picture {
                self.set_background(Some(picture));
            }
            (look.picture, look.scene) = (self.look.picture, theirs.scene.clone());
        }
        self.set_look(look);
        if wants(ProfilePart::Sites) {
            let sites = SitesStore::open(folder)?;
            self.sites.take_from(&sites)?;
            let theirs = IconStore::open(folder)?;
            for host in self.sites.all().iter().filter_map(|s| Some(Url::parse(&s.url).ok()?.host_str()?.to_owned())).collect::<Vec<_>>() {
                if let Some(icon) = theirs.get(&host) {
                    self.icons.set(&host, icon)?;
                }
            }
        }
        if wants(ProfilePart::Shortcuts) {
            crate::shortcuts::load(folder)?;
            crate::shortcuts::save(&self.data_dir)?;
            let keys = crate::shortcuts::describe();
            self.windows.iter().for_each(|w| w.send(&keys));
        }
        if folder.join("settings.json").exists() && (wants(ProfilePart::Settings) || wants(ProfilePart::Preferences)) {
            let theirs = SettingsStore::open(folder)?;
            self.settings.take_from(&theirs, wants(ProfilePart::Settings), wants(ProfilePart::Preferences))?;
            self.settings_changed();
        }
        for id in self.windows.iter().filter(|w| w.tabs.iter().any(|t| t.id == w.active && t.view == View::Start)).map(|w| w.id).collect::<Vec<_>>() {
            self.send_home(id);
        }
        Ok(())
    }

    pub(super) fn come_back(&mut self, id: WindowId) {
        self.reload_profiles();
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
            1 => self.switch_profile(window, person, None, None),
            2 => self.tear_profile(window, person, 90, 90),
            3 => self.show(window, View::Profiles),
            _ => {}
        }
    }
}
