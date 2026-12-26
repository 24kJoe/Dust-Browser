//! Focus mode: one tab, a goal and a time, and nothing that leads away without being asked.

use super::*;
use browser_core::focus::{Kept, Session as Work, Turn};

pub(super) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// How long a minute is. Only automated tests make it shorter.
pub(super) fn minute() -> u64 {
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
        let sound = self.settings.focus_sound();
        let Some(w) = self.window(window) else { return };
        let mut content = match &w.work {
            Some(work) => json!({ "on": true, "goal": work.goal, "ends": work.ends, "minutes": work.minutes, "over": work.over, "sites": work.sites,
                "paused": work.paused, "left": work.left(), "resting": work.resting, "round": work.round, "rounds": work.rounds, "whole": u64::from(work.minutes) * minute(), "sound": sound,
                "later": work.later.iter().map(|u| json!({ "host": display_host(u), "url": u.as_str() })).collect::<Vec<_>>() }),
            None => {
                let host = w.tab().filter(|t| t.is_web()).and_then(|t| t.page()).map(display_host);
                json!({ "on": false, "host": host, "minutes": self.settings.focus_minutes(), "stay": self.settings.focus_stay(), "hush": self.settings.focus_hush(),
                    "plain": self.settings.focus_plain(), "rounds": self.settings.focus_rounds(), "rest": self.settings.focus_rest(), "sound": self.settings.focus_sound(), "closed": self.screen.closed().len() })
            }
        };
        content["type"] = "focus".into();
        self.open_popup(window, anchor, Kind::Focus, content);
    }

    /// More time or a dropped link leave the card open. Says whether it was one of these.
    pub(super) fn pressed_in_focus(&mut self, turn: usize, id: usize) -> bool {
        let Some((window, anchor)) = self.popup.current(turn).filter(|o| matches!(o.kind, Kind::Focus) && id >= 5).map(|o| (o.window, o.anchor)) else { return false };
        if let Some(sound) = id.checked_sub(3000).filter(|s| *s < 4) {
            self.choose(Choice::FocusSound(sound as u32));
        } else if id == 2002 {
            self.popup.close();
            self.show(window, View::Time);
            if let Some(w) = self.window(window) {
                w.send(&json!({ "type": "time_at", "part": "focus" }));
            }
            return true;
        } else if id == 2001 {
            self.next_in_focus(window);
        } else if id == 2000 {
            self.pause_focus(window);
        } else if id >= 1000 {
            if let Some(work) = self.window(window).and_then(|w| w.work.as_mut()).filter(|work| id - 1000 < work.later.len()) {
                work.later.remove(id - 1000);
            }
        } else {
            self.more_focus(window, id as u32);
        }
        self.focus_card(window, anchor);
        true
    }

    pub(super) fn start_focus(&mut self, window: WindowId, goal: &str, minutes: u32, stay: bool, hush: bool, plain: bool, rounds: u32) {
        for choice in [Choice::FocusMinutes(minutes), Choice::FocusStay(stay), Choice::FocusHush(hush), Choice::FocusPlain(plain), Choice::FocusRounds(rounds)] {
            let saved = self.settings.choose(choice);
            self.check(saved);
        }
        let rest = self.settings.focus_rest();
        let Some(w) = self.window(window).filter(|w| w.only.is_none()) else { return };
        let page = w.tab().and_then(|t| t.page()).cloned();
        w.work = Some(Work::new(goal, minutes, stay, page.as_ref(), now(), minute()).in_rounds(rounds, rest));
        w.only = Some(w.active);
        w.notice.clear();
        self.settle_focus(window);
        self.settle_sounds();
    }

    pub(super) fn leave_focus(&mut self, window: WindowId) {
        self.count_work(window, 0);
        let Some(w) = self.window(window) else { return };
        let work = w.work.take();
        if let Some(only) = w.only.take() {
            engine::stay_on(only, Vec::new(), Vec::new());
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
        self.keep_focus();
        self.settle_calm();
        self.settle_sounds();
        self.refresh();
        // The row forgot the pictures of the tabs it did not show.
        tabs.into_iter().for_each(|tab| self.send_icon(tab));
        self.set_focus_timer();
    }

    /// The menu's page plays the calm sound: that is where Start was pressed, and pages may only play after a press.
    pub(super) fn settle_calm(&self) {
        let on = self.windows.iter().filter_map(|w| w.work.as_ref()).any(|w| !w.paused && !w.over);
        self.popup.send(&json!({ "type": "calm", "sound": if on { self.settings.focus_sound() } else { 0 } }));
    }

    /// Tells the engine where the tab may go, and Windows when to wake us.
    fn settle_focus(&mut self, window: WindowId) {
        let (open, closed) = (self.screen.always_open().to_vec(), self.screen.closed().to_vec());
        if let Some(w) = self.window(window) && let (Some(only), Some(work)) = (w.only, &w.work) {
            // Sites that are always open are open beside those of this session. A break opens everything.
            let mut sites = if work.stay && work.guards() { work.sites.clone() } else { Vec::new() };
            if !sites.is_empty() {
                sites.extend(open);
            }
            let closed = if work.guards() { closed.into_iter().filter(|c| !work.sites.contains(c)).collect() } else { Vec::new() };
            engine::stay_on(only, sites, closed);
        }
        self.set_focus_timer();
        self.settle_calm();
        self.keep_focus();
    }

    /// The lists of sites have changed.
    pub(super) fn settle_all_focus(&mut self) {
        for window in self.windows.iter().filter(|w| w.work.is_some()).map(|w| w.id).collect::<Vec<_>>() {
            self.settle_focus(window);
        }
    }

    pub(super) fn count_work(&mut self, window: WindowId, rounds: u32) {
        let Some(w) = self.window(window) else { return };
        let private = w.private;
        let ms = w.work.as_mut().map_or(0, |work| work.take_worked(now())) * 60_000 / minute().max(1);
        if !private && self.settings.count_time() {
            self.screen.worked(window::local_day().0, ms, rounds);
        }
    }

    /// Stops the clock, or lets it go on.
    pub(super) fn pause_focus(&mut self, window: WindowId) {
        if let Some(work) = self.window(window).and_then(|w| w.work.as_mut()) {
            if work.paused { work.resume(now()) } else { work.pause(now()) }
        }
        self.settle_focus(window);
    }

    /// Ends a break early, or a round.
    fn next_in_focus(&mut self, window: WindowId) {
        if let Some(turn) = self.window(window).and_then(|w| w.work.as_mut()).map(|work| work.next(now(), minute())) {
            self.count_work(window, u32::from(turn != Turn::Work));
        }
        self.settle_focus(window);
    }

    /// Writes the session down, so that it can go on after Dust was closed.
    pub(super) fn keep_focus(&self) {
        let file = self.data_dir.join("focus.json");
        let kept = self.windows.iter().filter(|w| !w.private).find_map(|w| {
            let page = w.tabs.iter().find(|t| Some(t.id) == w.only)?.page().map(|u| u.to_string()).unwrap_or_default();
            let mut kept = w.work.as_ref()?.keep_for_next_time(now());
            kept.page = page;
            Some(kept)
        });
        match kept {
            Some(kept) => { let _ = json_file::save(&file, &kept); }
            None => { let _ = std::fs::remove_file(file); }
        }
    }

    /// A session that was running when Dust was closed waits, paused, on its page.
    pub(super) fn bring_focus_back(&mut self, window: WindowId) {
        let file = self.data_dir.join("focus.json");
        if !file.exists() {
            return;
        }
        let kept: Kept = json_file::load(&file).unwrap_or_default();
        let restored = self.settings.restore_tabs();
        let Some(w) = self.window(window).filter(|w| !w.private && w.only.is_none()) else { return };
        let there = w.tabs.iter().find(|t| t.page().is_some_and(|p| p.as_str() == kept.page)).map(|t| t.id);
        let Some(tab) = there.filter(|_| !kept.page.is_empty()) else {
            let _ = std::fs::remove_file(file);
            return;
        };
        let mut work = Work::from_last_time(kept);
        if restored {
            // Those links are among the tabs already.
            work.later.clear();
        }
        (w.only, w.work) = (Some(tab), Some(work));
        self.select(window, tab);
        self.settle_focus(window);
        self.settle_sounds();
        self.notice(window, "Your focus session waited for you. Press Resume to go on.");
    }

    fn set_focus_timer(&self) {
        let next = self.windows.iter().filter_map(|w| w.work.as_ref()).filter(|w| !w.over).filter_map(|w| w.ends).min();
        focus_timer(next.map(|ends| ends.saturating_sub(now())));
    }

    pub(super) fn focus_tick(&mut self) {
        let now = now();
        let mut turned = Vec::new();
        for w in &mut self.windows {
            if let Some(turn) = w.work.as_mut().and_then(|work| work.check(now, minute())) {
                window::flash(w.hwnd);
                turned.push((w.id, turn, w.work.as_ref().map_or(0, |work| work.minutes)));
            }
        }
        for (window, turn, minutes) in turned {
            self.count_work(window, u32::from(turn != Turn::Work));
            self.settle_focus(window);
            if self.settings.focus_tell() {
                match turn {
                    Turn::Rest => self.tell(&tr("Time for a break"), &say!("You have {0} minutes. Look away from the screen and move a little.", minutes)),
                    Turn::Work => self.tell(&tr("The break is over"), &tr("The next round has begun.")),
                    Turn::Over => self.tell(&tr("Focus session finished"), &tr("Well done. Take as long a break as you like.")),
                }
            }
        }
        self.set_focus_timer();
    }

    pub(super) fn more_focus(&mut self, window: WindowId, minutes: u32) {
        if let Some(work) = self.window(window).and_then(|w| w.work.as_mut()) {
            work.extend(minutes, now(), minute());
        }
        self.settle_focus(window);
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
