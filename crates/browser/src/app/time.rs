//! Screen time: which page somebody is really looking at, and for how long.

use super::*;
use super::work::{minute, now};
use browser_core::screen::counted_as;

/// Nobody touched the keyboard or the mouse for this long, and nothing plays: nobody is looking.
const AWAY: u64 = 90_000;
/// The computer slept, or Dust was stuck. Such a gap is not time in front of a page.
const GAP: u64 = 60_000;

/// What was in front at the last look, and since when.
pub(super) struct Looked {
    tab: TabId,
    site: String,
    focused: bool,
    since: u64,
}

#[derive(Default)]
pub(super) struct Watch {
    at: Option<Looked>,
    /// When it was last written down.
    saved: u64,
}

impl App {
    /// The one page that is being looked at. Beside others in split view, it is the one that was used last.
    fn in_front(&self) -> Option<Looked> {
        if !self.settings.count_time() || self.is_guest() {
            return None;
        }
        let w = self.windows.iter().find(|w| !w.aside && window::has_attention(w.hwnd))?;
        let t = w.tabs.iter().find(|t| t.id == w.active).filter(|_| !w.private && !window::is_minimized(w.hwnd))?;
        let site = t.committed.as_ref().filter(|_| matches!(t.view, View::Web | View::Reader)).and_then(counted_as)?;
        if !t.playing && window::idle_for() > AWAY {
            return None;
        }
        Some(Looked { tab: t.id, site, focused: w.only.is_some() && w.work.as_ref().is_some_and(|w| w.guards() && !w.over), since: now() })
    }

    /// Looks again. What was in front until now gets its time, once.
    pub(super) fn count_time(&mut self) {
        let next = self.in_front();
        let time = now();
        if let Some(before) = self.watch.at.take() {
            let same = next.as_ref().is_some_and(|n| n.tab == before.tab && n.site == before.site && n.focused == before.focused);
            let ms = time.saturating_sub(before.since);
            // Every change of anything comes by here, so short looks at the same page are added up first.
            if same && ms < 1000 {
                self.watch.at = Some(before);
                return;
            }
            if ms <= GAP {
                // In tests a minute is shorter.
                let ms = ms * 60_000 / minute().max(1);
                let (day, hour) = window::local_day();
                self.screen.count(day, hour, &before.site, ms, before.focused);
                if let Some(t) = self.find_tab(before.tab) {
                    t.looked_at += ms;
                }
            }
        }
        let watching = next.is_some();
        self.watch.at = next;
        look_timer(watching);
        if time.saturating_sub(self.watch.saved) > 60_000 || !watching {
            self.watch.saved = time;
            let saved = self.screen.save();
            self.check(saved);
            if self.windows.iter().any(|w| w.work.is_some()) {
                self.keep_focus();
            }
        }
        self.stop_used_up();
    }

    /// Covers pages whose site has had its time for today.
    fn stop_used_up(&mut self) {
        if !self.settings.count_time() || self.screen.limits().is_empty() {
            return;
        }
        let (day, _) = window::local_day();
        let mut changed = false;
        for w in self.windows.iter_mut().filter(|w| !w.private) {
            for t in w.tabs.iter_mut().filter(|t| matches!(t.view, View::Web | View::Reader) && t.pending.is_none()) {
                if t.committed.as_ref().is_some_and(|page| self.screen.used_up(day, page).is_some()) {
                    t.view = View::Enough;
                    if let Some(core) = &t.core {
                        engine::pause_media(core);
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.settle_sounds();
        }
    }

    /// The limit that covers this tab.
    pub(super) fn enough(&self, t: &Tab) -> Option<serde_json::Value> {
        if t.view != View::Enough {
            return None;
        }
        let (site, minutes) = self.screen.used_up(window::local_day().0, t.committed.as_ref()?)?;
        Some(json!({ "site": site, "minutes": minutes }))
    }

    /// Opens the pages again whose limit is no longer used up.
    fn uncover(&mut self) {
        let (day, _) = window::local_day();
        let on = self.settings.count_time();
        for t in self.windows.iter_mut().flat_map(|w| &mut w.tabs).filter(|t| t.view == View::Enough) {
            if !on || t.committed.as_ref().is_none_or(|page| self.screen.used_up(day, page).is_none()) {
                t.view = View::Web;
            }
        }
        self.settle_sounds();
    }

    pub(super) fn time_command(&mut self, window: WindowId, command: TimeCommand) {
        let (day, _) = window::local_day();
        let done = match command {
            TimeCommand::Show => Ok(true),
            TimeCommand::Limit { site, minutes } => self.screen.set_limit(&site, minutes),
            TimeCommand::More { site, minutes } => self.screen.give_more(day, &site, minutes.clamp(1, 24 * 60)).map(|()| true),
            TimeCommand::Fun { site, on } => self.screen.set_fun(&site, on).map(|()| true),
            TimeCommand::InFocus { site, open, on } => self.screen.set_in_focus(&site, open, on),
            TimeCommand::Forget => {
                let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
                if !self.ask(hwnd, "Delete all of your screen time and focus statistics? This can't be undone.", "Delete") {
                    return;
                }
                self.watch.at = None;
                self.windows.iter_mut().flat_map(|w| &mut w.tabs).for_each(|t| t.looked_at = 0);
                self.screen.forget().map(|()| true)
            }
        };
        match done {
            Ok(false) => self.notice(window, "That isn't the address of a site."),
            other => self.check(other.map(|_| ())),
        }
        self.uncover();
        self.settle_all_focus();
        self.send_time(window);
    }

    /// Milliseconds in front of websites today: all of them, and those in focus sessions.
    pub(super) fn looked_today(&self) -> Option<[u64; 2]> {
        if !self.settings.count_time() || self.is_guest() {
            return None;
        }
        let today = self.screen.days().get(&window::local_day().0);
        Some(today.map_or([0, 0], |d| d.sites.values().fold([0, 0], |sum, ms| [sum[0] + ms[0], sum[1] + ms[1]])))
    }

    pub(super) fn send_time(&mut self, window: WindowId) {
        self.count_time();
        let (day, _) = window::local_day();
        let sites: std::collections::BTreeSet<&String> = self.screen.days().values().flat_map(|d| d.sites.keys()).collect();
        let fun: Vec<_> = sites.into_iter().filter(|s| self.screen.is_fun(s)).collect();
        let tabs: Vec<_> = self.windows.iter().filter(|w| !w.private).flat_map(|w| w.tabs.iter().map(move |t| (w, t))).filter(|(_, t)| t.looked_at >= 1000)
            .map(|(w, t)| json!({ "id": t.id, "title": t.label(), "icon": t.icon(), "ms": t.looked_at, "here": w.id == window })).collect();
        let icons: std::collections::BTreeMap<_, _> = self.screen.days().values().flat_map(|d| d.sites.keys()).filter_map(|s| Some((s, self.icons.get(s).or_else(|| self.icons.get(&format!("www.{s}")))?))).collect();
        let message = json!({ "type": "time", "today": day, "days": self.screen.days(), "limits": self.screen.limits(), "fun": fun, "tabs": tabs, "icons": icons,
            "closed": self.screen.closed(), "open": self.screen.always_open() });
        if let Some(w) = self.window(window) {
            w.send(&message);
        }
    }
}
