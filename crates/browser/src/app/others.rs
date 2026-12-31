//! The other profiles. Each is a Dust of its own, and they take each other's place, so that it looks like one window.

use super::*;
use browser_core::profiles::GUEST;

/// A window that asked for another profile in its place. It stays until that one is really showing.
pub(super) struct Leaving {
    window: WindowId,
    /// The tab that went with it. It is closed here once it has arrived there.
    tab: Option<TabId>,
    /// The group that moved there.
    group: Option<Which>,
    since: Instant,
}

/// Dust after its last window was closed. The engine needs seconds to end, and a new one waits for it, up to five seconds.
/// Staying for a while makes opening Dust again a matter of an instant.
pub(super) struct Waiting {
    since: Instant,
    pub id: WindowId,
    /// The next window, not shown yet. The installer and Windows close it when they want Dust to end.
    pub hwnd: HWND,
    /// Its interface, and whether that has loaded. So opening Dust only has to show it.
    pub ui: Option<((ICoreWebView2Controller, ICoreWebView2), Option<HWND>)>,
    pub loaded: Option<Instant>,
    pub rests: bool,
    /// Whether the engine is still making it.
    pub coming: bool,
}

/// How the engine should be started by these settings.
pub(super) fn start_wanted(settings: &SettingsStore) -> engine::Start {
    engine::Start { bare: settings.motion(window::motion_guess(), site::now()) == Motion::Bare, smooth: settings.smooth_scroll(), foreign_cookies: settings.foreign_cookies(), graphics: settings.graphics() }
}

const PATIENCE: Duration = Duration::from_secs(30);
/// How long a profile waits behind another one before it is closed, and how long when Windows has little memory left.
const KEPT_BEHIND: Duration = Duration::from_secs(60 * 60);
const KEPT_BRIEFLY: Duration = Duration::from_secs(10 * 60);
/// A profile that was used within this time gets ready by itself, if this much of the memory at most is in use.
const USED_LATELY: Duration = Duration::from_secs(3 * 24 * 60 * 60);
const ROOM_TO_SPARE: u32 = 75;

/// Two engines can't share the port of the tests.
fn another_port(_program: &mut std::process::Command) {
    #[cfg(debug_assertions)]
    if let Some((port, rest)) = std::env::var("BROWSER_TEST_ARGUMENTS").ok().as_deref().and_then(|a| a.strip_prefix("--remote-debugging-port=")?.split_once(' '))
        && let Ok(port) = port.parse::<u16>()
    {
        _program.env("BROWSER_TEST_ARGUMENTS", format!("--remote-debugging-port={} {rest}", port + 50));
    }
}

impl App {
    /// Shows another profile where this window is, and takes a tab there if one is given.
    /// With a place on the screen it gets a window of its own there, and this one stays.
    pub(super) fn switch_profile(&mut self, window: WindowId, person: &str, tab: Option<TabId>, beside: Option<(i32, i32)>) {
        self.switch_with(window, person, tab, None, beside);
    }

    /// The same, with a whole group. It stays here too if it is only copied.
    pub(super) fn switch_with(&mut self, window: WindowId, person: &str, tab: Option<TabId>, group: Option<(Which, bool)>, beside: Option<(i32, i32)>) {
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
        if let Some((which, _)) = group {
            let Some(carried) = self.carried(which) else { return self.notice(window, "This group has no pages that can go along.") };
            if carried.send(&folder).is_err() {
                return self.notice(window, "The group couldn't be taken there.");
            }
        }
        let mine = self.person.clone();
        self.stand_in_row(&mine);
        self.stand_in_row(person);
        let arrival = Arrival { from, url, beside, group: group.is_some() };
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
                if arrival.group {
                    program.arg("--with-group");
                }
                another_port(&mut program);
                window::let_others_forward();
                program.spawn()
            };
            start().is_ok()
        };
        if !started {
            return self.notice(window, "The profile couldn't be opened.");
        }
        self.leaving = Some(Leaving { window, tab, group: group.filter(|(_, copy)| !copy).map(|(which, _)| which), since: Instant::now() });
    }

    /// Another profile wants this one in the place of its window.
    pub(super) fn arrive(&mut self, arrival: Arrival) {
        if arrival.from == 0 {
            return self.link_arrived(arrival);
        }
        self.reload_profiles(); // some may be new since this one stepped aside
        self.wake_menus();
        let waiting = self.windows.iter().find(|w| w.aside && !w.private).map(|w| (w.id, w.hwnd));
        // One that is still getting ready shows itself as soon as there is something to see.
        if let Some(w) = waiting.and_then(|(id, _)| self.window(id)).filter(|w| !w.ready) {
            w.aside = false;
            self.unshown = None;
            self.arriving = Some(arrival);
            self.note_use();
            return self.refresh();
        }
        // One that is open somewhere else stays where the person put it.
        let open = self.windows.iter().find(|w| !w.private && w.ready).map(|w| (w.id, w.hwnd));
        match (waiting, open) {
            (Some((id, hwnd)), _) => {
                if let Some(w) = self.window(id) {
                    w.aside = false;
                }
                self.unshown = None;
                self.note_use();
                match arrival.beside {
                    Some(at) => window::show_beside(hwnd, arrival.from, at),
                    None => window::show_instead(hwnd, false, arrival.from),
                }
                self.wake_front(id);
                self.open_arrived(id, arrival.url);
                if arrival.group {
                    self.group_arrived(id);
                }
                self.refresh();
                window::say_taken(arrival.from, arrival.beside.is_some());
            }
            (None, Some((id, hwnd))) => {
                if let Some(at) = arrival.beside {
                    window::put_at(hwnd, at);
                }
                window::bring_forward(hwnd);
                self.open_arrived(id, arrival.url);
                if arrival.group {
                    self.group_arrived(id);
                }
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
        let only_one = w.in_row() == 1;
        if let Some(which) = leaving.group {
            self.group_left(which);
        }
        if let Some(tab) = leaving.tab {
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
        self.show_near(window, None);
        if person != self.person {
            return self.switch_profile(window, person, None, Some(at));
        }
        if let Some(relative) = Self::joins(hwnd, at) {
            return self.join_relative(window, relative);
        }
        let apart = window::others_wait() || window::is_apart(hwnd);
        if window::others_wait() {
            window::call_back();
        }
        window::put_at(hwnd, at);
        window::set_apart(hwnd, apart);
    }

    /// The only profile in the row is pulled: the mouse carries the whole window, which joins another one when it is let go over its row.
    pub(super) fn carry_profile(&mut self, window: WindowId, x: i32, y: i32) {
        let Some(w) = self.window(window).filter(|w| w.fullscreen.is_none() && !w.private) else { return };
        let hwnd = w.hwnd;
        self.popup.close();
        window::drag(hwnd, x, y);
    }

    /// Which profiles have a window of their own somewhere, and which windows of this one only stand for it.
    pub(super) fn look_at_family(&mut self) -> bool {
        let elsewhere: Vec<String> = self.profiles.list.iter().filter(|p| p.id != self.person && self.seen_apart(&p.id).is_some()).map(|p| p.id.clone()).collect();
        let mut news = elsewhere != self.elsewhere;
        self.elsewhere = elsewhere;
        for w in &mut self.windows {
            let alone = window::is_apart(w.hwnd) && window::others_together(w.hwnd);
            news |= std::mem::replace(&mut w.alone, alone) != alone;
        }
        news
    }

    /// It is open now, so it stands beside the tabs until the person closes it.
    pub(super) fn stand_in_row(&mut self, person: &str) {
        if self.profiles.list.len() > 1 && self.profiles.get(person).is_some_and(|p| !p.open) {
            self.change_profiles(|p| p.set_open(person, true));
        }
    }

    /// Takes a profile out of the row and ends it. Its things stay, and it is there again when it is opened.
    pub(super) fn close_profile(&mut self, _window: WindowId, person: &str) {
        if person != GUEST {
            self.change_profiles(|p| p.set_open(person, false));
        }
        if person != self.person {
            if let Some(folder) = self.profiles.folder(&self.root, person) {
                crate::ask_to_leave(&folder);
            }
            return self.refresh();
        }
        // The other profiles stay, also those that are not showing now.
        window::call_back();
        self.leaves = true;
        self.exit();
        // The person may keep it open for a download.
        self.leaves = self.windows.is_empty();
    }

    /// Another profile was asked to close this one.
    pub(super) fn leave(&mut self) {
        if self.waiting.is_some() {
            return window::quit();
        }
        // Nobody sees a question of a window that waits behind another. It ends by itself after the download.
        if self.is_behind() && self.downloads.iter().any(Download::active) {
            return;
        }
        self.leaves = true;
        self.exit();
        self.leaves = self.windows.is_empty();
    }

    /// The profiles in the row of a window: those that are open, and not in a window of their own.
    pub(super) fn row_of(&self, w: &Window) -> Vec<&str> {
        self.profiles.list.iter().map(|p| p.id.as_str()).filter(|p| *p == self.person || self.profiles.get(p).is_some_and(|p| p.open) && !w.alone && !self.elsewhere.iter().any(|e| e == p)).collect()
    }

    /// Whose window this is, when it belongs to another profile.
    pub(super) fn person_of(&self, hwnd: isize) -> Option<&browser_core::profiles::Person> {
        let hwnd = HWND(hwnd as _);
        self.profiles.list.iter().find(|p| self.profiles.folder(&self.root, &p.id).and_then(|f| crate::dispatcher_of(&f)).is_some_and(|d| window::same_process(d, hwnd)))
    }

    /// The window of another profile that this one goes back behind, when its profile is let go here.
    fn joins(hwnd: HWND, (x, y): (i32, i32)) -> Option<HWND> {
        let mouse = POINT { x, y };
        // Over its own window it is pulled out, if something else can stay there.
        if window::covers(hwnd, mouse) && window::others_wait() { None } else { window::relative_at(hwnd, mouse) }
    }

    pub(super) fn profile_over(&mut self, window: WindowId, person: &str, at: Option<(i32, i32)>) {
        let Some(hwnd) = self.window(window).filter(|w| !w.private).map(|w| w.hwnd) else { return };
        let now = at.filter(|_| person == self.person).and_then(|at| Self::joins(hwnd, window::to_screen(hwnd, at)));
        self.show_near(window, now);
    }

    /// Lets the other window show that this one would join it.
    fn show_near(&mut self, id: WindowId, now: Option<HWND>) {
        let before = self.relative.take().map(|(_, r)| r);
        self.relative = now.map(|r| (id, r));
        if before != now && let Some(hwnd) = self.window(id).map(|w| w.hwnd) {
            before.into_iter().for_each(|r| window::say_near(r, hwnd, false));
            now.into_iter().for_each(|r| window::say_near(r, hwnd, true));
        }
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
            if let Some(w) = self.window(id) {
                before.into_iter().for_each(|r| window::say_near(r, w.hwnd, false));
                now.into_iter().for_each(|r| window::say_near(r, w.hwnd, true));
                window::see_through(w.hwnd, now.is_some());
            }
        }
        before
    }

    /// This window goes behind that of another profile, with everything in it alive.
    pub(super) fn join_relative(&mut self, id: WindowId, relative: HWND) {
        let Some(w) = self.window(id).filter(|w| !w.private) else { return };
        w.aside = true;
        window::step_aside(w.hwnd);
        window::bring_forward(relative);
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
            look = Look { density: theirs.density.clone(), buttons, address_left: theirs.address_left, people_row: theirs.people_row, side_tabs: theirs.side_tabs, tabs_right: theirs.tabs_right, tabs_narrow: theirs.tabs_narrow, full_address: theirs.full_address, bookmarks_bar: theirs.bookmarks_bar,
                clock: theirs.clock, screen_time: theirs.screen_time, home_bookmarks: theirs.home_bookmarks, home_shortcuts: theirs.home_shortcuts, shortcuts_layout: theirs.shortcuts_layout.clone(), shortcuts_position: theirs.shortcuts_position.clone(), ..look };
        }
        if wants(ProfilePart::Background) {
            (look.motes, look.moving, look.dim) = (theirs.motes, theirs.moving, theirs.dim);
            if theirs.picture {
                self.set_background(Some(picture));
            }
            look.scene = theirs.scene.clone();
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
        self.wake_menus();
        let Some(w) = self.window(id) else { return };
        let hwnd = w.hwnd;
        let maximize = w.maximize;
        if std::mem::take(&mut w.aside) {
            window::step_forward(hwnd);
            if self.unshown.take().is_some() {
                window::show(hwnd, maximize);
            }
            self.note_use();
            self.wake_front(id);
            self.refresh();
        }
        window::bring_forward(hwnd);
    }

    /// Starts the page in front of a window that was only getting ready until now.
    fn wake_front(&mut self, id: WindowId) {
        if let Some(active) = self.window(id).map(|w| w.active) {
            self.wake(id, active);
        }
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
        self.leaves = true;
        for id in waiting {
            // A download, or a question about one, needs a window that can be seen.
            if self.downloads.iter().any(|d| d.window == id && d.active()) || self.held.iter().any(|h| h.window == id) {
                self.leaves = false;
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

    /// Whether all of this profile waits behind another one.
    pub(super) fn is_behind(&self) -> bool {
        !self.windows.is_empty() && self.windows.iter().all(|w| w.aside)
    }

    /// No window is left.
    pub(super) fn wait_or_leave(&mut self) {
        if self.waiting.is_some() || !self.is_swept() {
            return;
        }
        // The tests want to see it end, but for the one that is about this.
        let may = !window::in_background() || window::test_setting("BROWSER_TEST_WAIT_MS").is_some();
        // A new version is put in place when Dust ends.
        if may && (self.settings.stay_ready() || self.with_windows) && !self.leaves && !self.keeps_tabs && self.person != GUEST && !self.renewal.is_ready() && self.finishing.is_empty()
            // The next start may only have other options of the engine once this one is gone.
            && self.engine_wanted().same(self.engine_has) {
            self.begin_waiting();
        } else {
            window::quit();
        }
    }

    pub(super) fn engine_wanted(&self) -> engine::Start {
        start_wanted(&self.settings)
    }

    /// Clears up what should go with the last window, once. Dust ends or waits only after that.
    fn is_swept(&mut self) -> bool {
        let what = self.settings.on_close();
        if self.swept || !what.any() {
            return true;
        }
        if self.sweeping.is_none() {
            self.sweeping = Some((Instant::now(), None));
            if what.history {
                let saved = self.history.clear_since(0);
                self.check(saved);
                self.closed = ClosedTabs::default();
                self.forget_guesses();
                self.forget_icons();
                self.clear_talks(0);
                self.forget_mended();
                self.downloads.retain(Download::active);
                let saved = self.log.clear_since(0);
                self.check(saved);
            }
            if engine::create_view(&self.environment, dispatcher(), Profile::Normal, |r| post(Event::SweepReady(r))).is_err() {
                post(Event::Swept);
            }
        }
        false
    }

    pub(super) fn sweep_ready(&mut self, result: Result<ICoreWebView2Controller>) {
        let begun = result.and_then(|controller| {
            engine::sweep(&unsafe { controller.CoreWebView2()? }, self.settings.on_close())?;
            Ok(controller)
        });
        match (begun, &mut self.sweeping) {
            (Ok(controller), Some((_, view))) => *view = Some(controller),
            (Ok(_), None) => {}
            (Err(_), _) => post(Event::Swept),
        }
    }

    pub(super) fn swept(&mut self) {
        let Some((_, view)) = self.sweeping.take() else { return };
        if let Some(controller) = view {
            unsafe {
                let _ = controller.Close();
            }
        }
        // A window that opened in the meantime will close again, and then it is done anew.
        self.swept = self.windows.is_empty();
    }

    /// An engine that doesn't answer must not keep Dust from ending.
    pub(super) fn sweep_late(&self) -> bool {
        self.sweeping.as_ref().is_some_and(|(since, _)| since.elapsed() > Duration::from_secs(10))
    }

    pub fn begin_waiting(&mut self) {
        self.popup.prepare(&self.environment);
        let id = self.id();
        let Ok(hwnd) = window::create(id, self.dark(false), &self.colors(false)["strip"], self.placement) else { return window::quit() };
        window::mark_waiting(hwnd);
        self.popup.close();
        self.popup.rest(true);
        self.waiting = Some(Waiting { since: Instant::now(), id, hwnd, ui: None, loaded: None, rests: false, coming: false });
        if !window::memory_is_short() {
            let asked = engine::create_view(&self.environment, hwnd, Profile::Interface, move |result| post(Event::UiReady(id, result))).is_ok();
            self.waiting.iter_mut().for_each(|w| w.coming = asked);
        }
    }

    /// The interface of the next window sleeps until somebody wants it, but not before its pictures and letters are there too.
    fn rest_next(&mut self) {
        let Some(waiting) = self.waiting.as_mut().filter(|w| !w.rests && w.loaded.is_some_and(|at| at.elapsed() > Duration::from_secs(2))) else { return };
        waiting.rests = true;
        if let Some(((_, core), _)) = &waiting.ui {
            let _ = engine::rest(core);
        }
    }

    /// Whether Windows starts Dust. After an update or a move the program may be in another place.
    pub(super) fn look_at_sign_in(&mut self) {
        let Some(now) = window::sign_in_command() else { return };
        self.with_windows = self.person == self.profiles.start;
        let program = now.trim_start_matches('"').split('"').next().unwrap_or_default();
        if !std::path::Path::new(program).exists() {
            window::set_sign_in_command(self.sign_in_line().as_deref());
        }
    }

    fn sign_in_line(&self) -> Option<String> {
        let usual = std::env::var_os("LOCALAPPDATA").is_some_and(|l| std::path::Path::new(&l).join("Dust") == self.root);
        let place = if usual { String::new() } else { format!(" --data-dir \"{}\"", self.root.display()) };
        Some(format!("\"{}\"{place} --ready", std::env::current_exe().ok()?.display()))
    }

    pub(super) fn start_with_windows(&mut self, window: WindowId, on: bool) {
        let line = self.sign_in_line().filter(|_| on);
        if on == line.is_some() && window::set_sign_in_command(line.as_deref()) {
            self.with_windows = on;
        } else {
            self.notice(window, "Windows didn't allow this change.");
        }
        // The switch shows what is true.
        self.windows.iter_mut().for_each(|w| w.last_state.clear());
    }

    /// Notes when someone last looked at this profile.
    pub(super) fn note_use(&mut self) {
        if self.person != GUEST {
            let person = self.person.clone();
            self.stand_in_row(&person);
            let _ = std::fs::write(self.data_dir.join("used"), "");
        }
    }

    /// Starts another profile behind this one, so that choosing it shows it at once.
    pub(super) fn warm(&mut self, person: &str) {
        if !self.settings.stay_ready() || person == self.person || person == GUEST || self.is_guest() || self.leaving.is_some() {
            return;
        }
        // Only until it has started. Then it is known to be open.
        self.warmed.retain(|(_, at)| at.elapsed() < Duration::from_secs(5));
        let Some(folder) = self.profiles.folder(&self.root, person) else { return };
        if self.warmed.iter().any(|(p, _)| p == person) || crate::is_open(&folder) {
            return;
        }
        let start = || {
            let mut program = std::process::Command::new(std::env::current_exe()?);
            program.arg("--data-dir").arg(&self.root).arg("--profile").arg(person).arg("--behind");
            another_port(&mut program);
            program.spawn()
        };
        if start().is_ok() {
            self.warmed.push((person.to_owned(), Instant::now()));
        }
    }

    /// The other profile that was used last gets ready by itself, once, when the computer has memory to spare.
    pub(super) fn warm_usual(&mut self) {
        if self.warmed_usual || self.is_behind() || self.waiting.is_some() || window::in_background() && window::test_setting("BROWSER_TEST_WARM").is_none() {
            return;
        }
        self.warmed_usual = true;
        if self.light() || window::memory_used().is_none_or(|used| used > ROOM_TO_SPARE) {
            return;
        }
        let used = |p: &&browser_core::profiles::Person| std::fs::metadata(self.profiles.folder(&self.root, &p.id)?.join("used")).ok()?.modified().ok()?.elapsed().ok();
        let last = self.profiles.list.iter().filter(|p| p.id != self.person).filter_map(|p| Some((used(&p)?, p.id.clone()))).min();
        if let Some((_, person)) = last.filter(|(ago, _)| *ago < USED_LATELY) {
            self.warm(&person);
        }
    }

    /// There is a window again.
    pub(super) fn stop_waiting(&mut self) {
        if let Some(waiting) = self.waiting.take() {
            self.popup.rest(false);
            if let Some(((controller, _), _)) = waiting.ui {
                unsafe {
                    let _ = controller.Close();
                }
            }
            window::destroy(waiting.hwnd);
        }
    }

    pub(super) fn waited(&mut self) {
        if self.sweep_late() {
            self.swept();
        }
        self.rest_next();
        let limit = window::test_setting("BROWSER_TEST_WAIT_MS").map_or(if self.light() || window::memory_is_short() { KEPT_BRIEFLY } else { KEPT_BEHIND }, Duration::from_millis);
        // A new version is put in place when Dust ends.
        if self.waiting.as_ref().is_some_and(|w| w.since.elapsed() >= limit && !self.with_windows) || self.waiting.is_some() && self.renewal.is_ready() {
            window::quit();
        }
    }

    fn wake_menus(&mut self) {
        if self.unused.take().is_some() {
            self.popup.rest(false);
            // What was sent to a sleeping window may not have arrived.
            self.windows.iter_mut().for_each(|w| w.last_state.clear());
        }
    }

    /// Every profile has an engine of its own, which costs hundreds of megabytes also when nobody sees it.
    /// So one that waits behind another first rests, and is closed after a while. Choosing it again starts it with its tabs.
    pub(super) fn rest_behind(&mut self) {
        if !self.is_behind() {
            return self.wake_menus();
        }
        if !self.settings.sleep_tabs() {
            return;
        }
        // A prewarmed profile must finish parsing its UI before it can sleep.
        // Suspending during navigation leaves a target with no document and no
        // Ready message, so the first profile switch can wait indefinitely.
        if self.windows.iter().any(|w| !w.ready) || !self.popup.is_ready() { return }
        if self.unused.is_none() {
            self.unused = Some(Instant::now());
            self.popup.close();
            self.popup.rest(true);
            for (_, core) in self.windows.iter().filter_map(|w| w.ui.as_ref()) {
                let _ = engine::rest(core);
            }
        }
        let limit = window::test_setting("BROWSER_TEST_BEHIND_MS").map_or(if self.light() || window::memory_is_short() { KEPT_BRIEFLY } else { KEPT_BEHIND }, Duration::from_millis);
        if self.unused.is_some_and(|since| since.elapsed() >= limit) && window::any_seen() && self.can_be_closed() {
            self.leaves = true;
            for id in self.windows.iter().map(|w| w.id).collect::<Vec<_>>() {
                self.close_window(id);
            }
        }
    }

    /// Whether this profile would be the same after it was closed and started again.
    fn can_be_closed(&self) -> bool {
        let news = self.waiting_for_news();
        self.settings.restore_tabs() && self.person != GUEST && self.windows.len() == 1 && self.leaving.is_none() && self.held.is_empty() && self.finishing.is_empty()
            && !self.downloads.iter().any(Download::active)
            && self.windows.iter().all(|w| !w.private && w.only.is_none() && w.work.is_none())
            && self.windows.iter().flat_map(|w| &w.tabs).all(|t| !news.contains(&t.id) && (t.controller.is_none() && !t.creating && !t.muted || t.loses_nothing()))
    }

    /// The window of another profile, when it has one of its own right now.
    fn seen_apart(&self, person: &str) -> Option<HWND> {
        window::seen_of(crate::dispatcher_of(&self.profiles.folder(&self.root, person)?)?)
    }

    pub(super) fn person_menu(&mut self, window: WindowId, person: &str, anchor: Anchor) {
        self.reload_profiles();
        if person == self.person {
            return self.profile_menu(window, anchor);
        }
        let Some(p) = self.profiles.get(person) else { return };
        let apart = if self.seen_apart(person).is_some() { line(5, "people", "Back into one window") } else { line(2, "window", "Open in its own window") };
        let groups = json!([[line(1, "forward", "Switch to this profile"), apart, line(4, "openLinkInNewWindow", "Put on the desktop")], [line(6, "exit", "Close this profile")], [line(3, "people", "Manage profiles")]]);
        let content = json!({ "type": "menu", "head": [p.name, p.color], "about": tr("Profile on this computer"), "groups": groups });
        self.open_popup(window, anchor, Kind::Other(person.to_owned()), content);
    }

    pub(super) fn person_menu_chosen(&mut self, window: WindowId, person: &str, id: usize) {
        match id {
            1 => self.switch_profile(window, person, None, None),
            2 => self.tear_profile(window, person, 90, 90),
            3 => self.show(window, View::Profiles),
            4 => self.paint_shortcut(window, person),
            6 => self.close_profile(window, person),
            5 => if let (Some(relative), Some(w)) = (self.seen_apart(person), self.window(window)) {
                window::call_behind(relative, w.hwnd);
            },
            _ => {}
        }
    }
}
