//! Focus mode: one tab, a goal and a time, and nothing that leads away without being asked.

use super::*;
use browser_core::focus::Session as Work;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// How long a minute is. Only automated tests make it shorter.
fn minute() -> u64 {
    window::test_setting("BROWSER_TEST_MINUTE_MS").unwrap_or(60_000)
}

impl App {
    /// Starting asks what for and how long. Leaving asks nothing.
    pub(super) fn switch_focus(&mut self, window: WindowId) {
        let Some(w) = self.window(window) else { return };
        if w.only.is_some() {
            return self.leave_focus(window);
        }
        let anchor = Anchor { x: window::client_size(w.hwnd).0 / 2, y: w.chrome_height + window::top_strip(w.hwnd) + window::scaled(w.hwnd, 8), side: Side::Center };
        // The card needs the toolbar, which full screen hides.
        w.wants_fullscreen = false;
        self.focus_card(window, anchor);
    }

    pub(super) fn focus_card(&mut self, window: WindowId, anchor: Anchor) {
        let Some(w) = self.window(window) else { return };
        let mut content = match &w.work {
            Some(work) => json!({ "on": true, "goal": work.goal, "ends": work.ends, "minutes": work.minutes, "over": work.over, "sites": work.sites,
                "later": work.later.iter().map(|u| json!({ "host": display_host(u), "url": u.as_str() })).collect::<Vec<_>>() }),
            None => {
                let host = w.tab().filter(|t| t.is_web()).and_then(|t| t.page()).map(display_host);
                json!({ "on": false, "host": host, "minutes": self.settings.focus_minutes(), "stay": self.settings.focus_stay(), "hush": self.settings.focus_hush() })
            }
        };
        content["type"] = "focus".into();
        self.open_popup(window, anchor, Kind::Focus, content);
    }

    /// More time or a dropped link leave the card open. Says whether it was one of these.
    pub(super) fn pressed_in_focus(&mut self, turn: usize, id: usize) -> bool {
        let Some((window, anchor)) = self.popup.current(turn).filter(|o| matches!(o.kind, Kind::Focus) && id >= 5).map(|o| (o.window, o.anchor)) else { return false };
        if id >= 1000 {
            if let Some(work) = self.window(window).and_then(|w| w.work.as_mut()).filter(|work| id - 1000 < work.later.len()) {
                work.later.remove(id - 1000);
            }
        } else {
            self.more_focus(window, id as u32);
        }
        self.focus_card(window, anchor);
        true
    }

    pub(super) fn start_focus(&mut self, window: WindowId, goal: &str, minutes: u32, stay: bool, hush: bool) {
        for choice in [Choice::FocusMinutes(minutes), Choice::FocusStay(stay), Choice::FocusHush(hush)] {
            let saved = self.settings.choose(choice);
            self.check(saved);
        }
        let Some(w) = self.window(window).filter(|w| w.only.is_none()) else { return };
        let page = w.tab().and_then(|t| t.page()).cloned();
        w.work = Some(Work::new(goal, minutes, stay, page.as_ref(), now(), minute()));
        w.only = Some(w.active);
        w.notice.clear();
        self.settle_focus(window);
        self.settle_sounds();
    }

    pub(super) fn leave_focus(&mut self, window: WindowId) {
        let Some(w) = self.window(window) else { return };
        let work = w.work.take();
        if let Some(only) = w.only.take() {
            engine::stay_on(only, Vec::new());
        }
        w.notice.clear();
        let later = work.map(|w| w.later).unwrap_or_default();
        match later.len() {
            0 => {}
            1 => w.notice = tr("The link you saved while focusing waits in a new tab."),
            n => w.notice = say!("The {0} links you saved while focusing wait in new tabs.", n),
        }
        // They load when they are opened, not all at once.
        for url in later {
            let id = self.id();
            if let Some(w) = self.window(window) {
                w.tabs.push(Tab::new(id, Some(url), w.policy.for_another_tab()));
            }
        }
        let tabs: Vec<TabId> = self.window(window).map(|w| w.tabs.iter().map(|t| t.id).collect()).unwrap_or_default();
        self.settle_sounds();
        self.refresh();
        // The row forgot the pictures of the tabs it did not show.
        tabs.into_iter().for_each(|tab| self.send_icon(tab));
        self.set_focus_timer();
    }

    /// Tells the engine where the tab may go, and Windows when to wake us.
    fn settle_focus(&mut self, window: WindowId) {
        if let Some(w) = self.window(window) && let (Some(only), Some(work)) = (w.only, &w.work) {
            engine::stay_on(only, if work.stay { work.sites.clone() } else { Vec::new() });
        }
        self.set_focus_timer();
    }

    fn set_focus_timer(&self) {
        let next = self.windows.iter().filter_map(|w| w.work.as_ref()).filter(|w| !w.over).filter_map(|w| w.ends).min();
        focus_timer(next.map(|ends| ends.saturating_sub(now())));
    }

    pub(super) fn focus_tick(&mut self) {
        let now = now();
        for w in &mut self.windows {
            if w.work.as_mut().is_some_and(|work| work.check(now)) {
                window::flash(w.hwnd);
            }
        }
        self.set_focus_timer();
    }

    pub(super) fn more_focus(&mut self, window: WindowId, minutes: u32) {
        if let Some(work) = self.window(window).and_then(|w| w.work.as_mut()) {
            work.extend(minutes, now(), minute());
        }
        self.set_focus_timer();
    }

    /// The first site that loads is the one to stay on.
    pub(super) fn arrived(&mut self, tab: TabId) {
        let Some(w) = self.window_of(tab).filter(|w| w.only == Some(tab)) else { return };
        let window = w.id;
        let page = w.tabs.iter().find(|t| t.id == tab).and_then(|t| t.committed.clone());
        if let (Some(page), Some(work)) = (page, &mut w.work) {
            work.arrived(&page);
            work.strayed = None;
            self.settle_focus(window);
        }
    }

    pub(super) fn strayed(&mut self, tab: TabId, url: Url) {
        let Some(w) = self.window_of(tab).filter(|w| w.only == Some(tab)) else { return };
        if let Some(t) = w.tabs.iter_mut().find(|t| t.id == tab) {
            t.settle();
        }
        if let Some(work) = &mut w.work {
            work.strayed = Some(url);
        }
    }

    pub(super) fn stray_answered(&mut self, window: WindowId, answer: StrayAnswer) {
        let Some(work) = self.window(window).and_then(|w| w.work.as_mut()) else { return };
        let Some(url) = work.strayed.take() else { return };
        match answer {
            StrayAnswer::Stay => {}
            StrayAnswer::Later => {
                self.keep_for_later(window, url);
            }
            StrayAnswer::Allow => {
                work.allow(&url);
                self.settle_focus(window);
                self.navigate(window, url);
            }
        }
        if let Some(w) = self.window(window) {
            w.focus_page();
        }
    }

    /// A link that would open somewhere else waits until the session is over.
    pub(super) fn keep_for_later(&mut self, window: WindowId, url: Url) {
        let Some(w) = self.window(window) else { return };
        let kept = w.work.as_mut().is_some_and(|work| work.keep(url));
        w.send(&json!({ "type": "refused", "kept": kept }));
    }
}
