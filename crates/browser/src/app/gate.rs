//! What the guard and the person decide together: windows that pages open, visits nobody asked for, and programs that arrive.

use super::*;
use crate::{guard, lists};
use browser_core::mended::Broken;
use browser_core::shield::{Press, Totals, Verdict, same_page};

/// A program that waits until the person says whether they want it. The engine has not started to load it.
pub struct Held {
    pub id: usize,
    pub tab: TabId,
    pub window: WindowId,
    pub name: String,
    pub from: String,
    request: Option<PlaceRequest>,
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(request) = self.request.take() {
            unsafe {
                let _ = request.args.SetCancel(true);
            }
        }
    }
}

impl Held {
    pub fn describe(&self) -> serde_json::Value {
        json!({ "id": self.id, "name": self.name, "status": say!("From {0}. Keep it only if you trust this site.", self.from), "active": true, "review": true, "done": false, "paused": false,
                "from": self.from, "at": site::now(), "speed": 0, "missing": false, "received": 0, "total": -1 })
    }
}

impl App {
    // Advertisements and windows

    pub(super) fn set_guard(&self) {
        guard::ask_privacy(self.settings.ask_privacy());
        guard::set_eased(self.mended.all(site::now()));
        guard::set_unheard(self.settings.films_left_out());
        guard::set(self.settings.block_ads(), self.settings.ads_level(), self.settings.tracking(), self.settings.skip_between(), self.settings.ads_on().iter().cloned());
    }

    /// A page stays empty or its film has an error. If something was stopped there, it is loaded again with less of that.
    pub(super) fn mend(&mut self, tab: TabId, page: &str, why: Broken) {
        let Some(w) = self.window_of(tab) else { return };
        let (window, private) = (w.id, w.private);
        let Some(url) = self.find_tab(tab).filter(|t| t.is_web() && !t.error_page && !t.loading).and_then(|t| t.committed.clone()) else { return };
        let same = Url::parse(page).is_ok_and(|p| same_page(&p, &url));
        let Some(site) = guard::name(&url).map(str::to_owned).filter(|_| same && guard::works_on(&url) && guard::stopped(tab) > 0) else { return };
        let next = self.mended.broke(&site, why, site::now());
        if !private && !self.is_guest() {
            let saved = self.mended.save();
            self.check(saved);
        }
        guard::set_eased(self.mended.all(site::now()));
        if next.is_none() {
            return;
        }
        if let Some(t) = self.find_tab(tab) {
            t.loading = true;
            t.load(&url);
        }
        self.notice(window, "This page didn't work with blocking, so Dust loaded it again and blocks less here.");
    }

    /// The list names sites that were visited.
    pub(super) fn forget_mended(&mut self) {
        let saved = self.mended.clear();
        self.check(saved);
        guard::set_eased(Default::default());
    }

    fn own_rules(&self) -> PathBuf {
        self.data_dir.join("filters.txt")
    }

    /// Starts with what this profile counted and wrote before.
    pub(super) fn start_guard(&mut self) {
        let mut totals: Totals = json_file::load(&self.data_dir.join("shield.json")).unwrap_or_default();
        if totals.since == 0 {
            totals.since = site::now();
        }
        guard::count_from(totals);
        self.own_filters = guard::set_own(&std::fs::read_to_string(self.own_rules()).unwrap_or_default());
        self.totals_saved = totals;
        self.set_guard();
    }

    pub(super) fn save_totals(&mut self) {
        let now = guard::totals();
        if now != self.totals_saved && json_file::save(&self.data_dir.join("shield.json"), &now).is_ok() {
            self.totals_saved = now;
        }
    }

    /// Lists grow old while Dust stays open for days.
    pub(super) fn freshen_shield(&mut self) {
        let old = self.shield_at.is_none_or(|at| site::now().saturating_sub(at) > 24 * 3600);
        if old && !self.shield_busy && site::now().saturating_sub(self.shield_tried) > 3600 {
            self.prepare_shield(false);
        }
    }

    pub(super) fn send_filters(&mut self, window: WindowId) {
        let text = std::fs::read_to_string(self.own_rules()).unwrap_or_default();
        let (good, bad) = &self.own_filters;
        let message = json!({ "type": "filters", "text": text, "good": good, "bad": bad, "totals": guard::totals() });
        if let Some(w) = self.window(window) {
            w.send(&message);
        }
    }

    pub(super) fn set_filters(&mut self, window: WindowId, text: &str) {
        let text: String = text.chars().take(500_000).collect();
        let saved = std::fs::write(self.own_rules(), &text);
        self.check(saved);
        self.own_filters = guard::set_own(&text);
        self.notice(window, "Saved. Reload open pages to see it there.");
        self.send_filters(window);
    }

    /// Lets a site show everything, by its address.
    pub(super) fn free_address(&mut self, window: WindowId, site: &str) {
        let Some(host) = browser_core::extension::site_name(site).filter(|h| h.contains('.')) else {
            return self.notice(window, "That isn't the address of a site.");
        };
        let saved = self.settings.set_ads_on(&host, true);
        self.check(saved);
        self.set_guard();
    }

    pub(super) fn prepare_shield(&mut self, anew: bool) {
        if self.settings.watches() {
            (self.shield_busy, self.shield_tried) = (true, site::now());
            lists::prepare(&self.root, dispatcher().0 as isize, anew);
        }
    }

    pub(super) fn guard_changed(&mut self) {
        self.set_guard();
        let on = self.settings.watches();
        self.windows.iter().flat_map(|w| &w.tabs).filter_map(|t| t.core.as_ref()).for_each(|core| guard::watch_requests(core, on));
        self.films_changed();
        if on && self.shield_at.is_none() && !self.shield_busy {
            self.prepare_shield(false);
        }
    }

    pub(super) fn films_changed(&self) {
        self.windows.iter().flat_map(|w| &w.tabs).filter_map(|t| t.core.as_ref().map(|c| (c, t.id))).for_each(|(core, id)| guard::watch_films(core, id));
    }

    /// Something was copied somewhere. When a page of ours did it, a command that would harm the computer goes no further.
    pub(super) fn copied(&mut self) {
        let Some((owner, text)) = window::copied_text() else { return };
        let front = self.windows.iter().filter(|w| window::is_in_front(w.hwnd)).chain(&self.windows).find_map(|w| {
            let t = w.tabs.iter().find(|t| t.id == w.active && t.is_web())?;
            t.core.as_ref().filter(|c| engine::process(c) == owner).map(|_| t.id)
        });
        if let Some(tab) = front && self.catch_trap(tab, &text) {
            window::empty_clipboard(&text);
        }
    }

    pub(super) fn catch_trap(&mut self, tab: TabId, text: &str) -> bool {
        let page = self.find_tab(tab).and_then(|t| t.page().cloned());
        page.is_some_and(|page| guard::copied(tab, &page, text))
    }

    /// The person answered the warning about a command.
    pub(super) fn trap_answered(&mut self, window: WindowId, keep: bool) {
        let Some((hwnd, tab)) = self.window(window).map(|w| (w.hwnd, w.active)) else { return };
        let Some(text) = guard::trap(tab) else { return };
        guard::forget_trap(tab);
        if keep {
            let copied = window::copy_text(hwnd, &text);
            self.notice(window, if copied { "The command was copied. Only paste it if you know what it does." } else { "The clipboard is in use. Try again in a moment." });
        }
    }

    /// Lets the site that is showing load everything, or no longer.
    pub(super) fn free_site(&mut self, tab: TabId) {
        let Some(t) = self.find_tab(tab) else { return };
        let Some((page, host)) = t.page().and_then(|u| Some((u.clone(), u.host_str()?.to_owned()))) else { return };
        t.stale = true;
        let free = guard::works_on(&page);
        let saved = self.settings.set_ads_on(&host, free);
        self.check(saved);
        self.set_guard();
    }

    /// Once a window has been refused, the engine no longer tells about what its tab loads, until it is asked anew.
    pub(super) fn ask_on(&mut self, tab: TabId) {
        let on = self.settings.watches();
        if let Some(core) = self.find_tab(tab).and_then(|t| t.core.as_ref()) {
            guard::watch_requests(core, on);
        }
    }

    pub(super) fn window_wanted(&mut self, tab: TabId, opener: Opener, behind: bool) {
        let id = self.id();
        let allowed = self.popup_right(tab) == Some(true);
        let Some(w) = self.window_of(tab) else { return };
        let window = w.id;
        let page = w.tabs.iter().find(|t| t.id == tab).and_then(|t| t.committed.clone());
        let target = Url::parse(&engine::text(|v| unsafe { opener.args.Uri(v) })).ok();
        let frame = guard::asking_frame(&opener.args);
        if let (Some(page), Some(target), false) = (&page, &target, allowed) {
            match guard::window(tab, target, page, frame.as_ref()) {
                Verdict::Open => {}
                Verdict::Drop => {
                    drop(opener);
                    return self.ask_on(tab);
                }
                Verdict::Ask => {
                    let target = target.clone();
                    drop(opener);
                    self.ask_on(tab);
                    return self.offer_window(tab, target, false);
                }
            }
        }
        let press = guard::press(tab);
        let mut new = Tab::new(id, None, w.policy.for_another_tab());
        new.view = View::Web;
        new.from_page = true;
        new.opener = Some(opener);
        new.opened_by = Some(tab);
        // A page opened from a tab in a group belongs there too.
        new.group = w.tabs.iter().find(|t| t.id == tab).and_then(|t| t.group);
        let at = w.tabs.iter().position(|t| t.id == tab).map_or(w.tabs.len(), |i| i + 1).max(pinned(&w.tabs));
        w.tabs.insert(at, new);
        // It may open empty and only then go where it was meant to go.
        let chosen = allowed || matches!((&press, &target), (Some(Press::Link(link)), Some(target)) if same_page(link, target));
        if let Some(target) = target.filter(|_| chosen) {
            guard::asked(id, &target);
        }
        if let Some(page) = page.filter(|_| !allowed) {
            guard::born(id, guard::Born { page, frame, press });
        }
        if behind {
            self.wake(window, id);
        } else {
            self.select(window, id);
        }
    }

    /// Tells the person what a page tried, and lets them open it after all.
    fn offer_window(&mut self, tab: TabId, url: Url, moved: bool) {
        let id = self.id();
        if let Some(t) = self.find_tab(tab).filter(|t| !t.prompts.iter().any(|(_, p)| matches!(p, Prompt::Popup { .. }))) {
            let from = t.committed.as_ref().map(display_host).unwrap_or_default();
            t.prompts.push_back((id, Prompt::Popup { from, url, moved }));
        }
    }

    /// A page was stopped from going somewhere.
    pub(super) fn astray(&mut self, tab: TabId, url: Url, ask: bool) {
        let Some(t) = self.find_tab(tab) else { return };
        t.loading = false;
        let empty = t.committed.is_none();
        let opener = t.opened_by.filter(|_| empty);
        if let Some(opener) = opener {
            self.close_tab(tab);
            if ask {
                self.offer_window(opener, url, false);
            }
        } else if ask {
            self.offer_window(tab, url, true);
        }
    }

    // Programs

    pub(super) fn hold(&mut self, tab: TabId, request: PlaceRequest) {
        let id = self.id();
        let window = self.window_of(tab).map_or(0, |w| w.id);
        let from = Url::parse(&engine::text(|v| unsafe { request.operation.Uri(v) })).map(|u| display_host(&u)).unwrap_or_default();
        let name = std::path::Path::new(&request.path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let held = Held { id, tab, window, name, from, request: Some(request) };
        // Without a window nobody could answer.
        if window != 0 {
            self.held.push(held);
        }
    }

    pub(super) fn answer_held(&mut self, id: usize, keep: bool) {
        let Some(at) = self.held.iter().position(|h| h.id == id) else { return };
        let mut held = self.held.remove(at);
        let tab = held.tab;
        if let Some(request) = held.request.take_if(|_| keep) {
            self.place_download(tab, request, true);
        }
        drop(held);
        if let Some(t) = self.find_tab(tab) {
            t.settle();
        }
        self.close_answered();
    }

    /// Opens SmartScreen's question about a program. It belongs to the websites, so one of them has to be in front.
    pub(super) fn answer_engine(&mut self, window: WindowId, id: usize) {
        let Some((source, private)) = self.downloads.iter().find(|d| d.id == id && d.asks()).map(|d| (d.tab, d.private)) else { return };
        let Some(w) = self.window(window).filter(|w| w.private == private) else { return };
        let ready = |id: TabId| w.tabs.iter().any(|t| t.id == id && t.is_page() && t.core.is_some() && !w.is_away(t));
        let tab = [w.active, source].into_iter().chain(w.tabs.iter().map(|t| t.id)).find(|id| ready(*id));
        let Some(tab) = tab else { return self.notice(window, "Open any website in this window, then press Answer again.") };
        self.select(window, tab);
        let shown = self.find_tab(tab).and_then(|t| t.core.as_ref()).is_some_and(|core| engine::show_engine_downloads(core).is_ok());
        if !shown {
            self.notice(window, "The question couldn't be opened. Try again in a moment.");
        }
    }

    /// Tabs that only held a download go once nothing in them waits for an answer.
    pub(super) fn close_answered(&mut self) {
        let answered: Vec<TabId> = self.windows.iter().filter(|w| w.in_row() > 1).flat_map(|w| &w.tabs)
            .filter(|t| t.closes_when_answered && !self.held.iter().any(|h| h.tab == t.id)).map(|t| t.id).collect();
        answered.into_iter().for_each(|tab| self.close_tab(tab));
    }
}
