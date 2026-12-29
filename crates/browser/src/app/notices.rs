//! What sites want to tell while the person does something else: small cards in a corner of the screen, drawn by Dust.

use super::*;
use super::site::now;
use crate::{engine::{NoticeText, OwnPage}, events::NoticeCommand, toast};
use browser_core::site_rules::site_of;

const MOST: usize = 30;

#[derive(Clone)]
pub(super) struct Notice {
    id: usize,
    /// Nothing for the one that only shows how they look.
    from: Option<(TabId, String)>,
    text: NoticeText,
    /// Read from the title of the tab, not sent by the site.
    guessed: bool,
}

/// One small window for all of them. It is only there while something is shown, and a little longer.
#[derive(Default)]
pub(super) struct Notices {
    hwnd: Option<HWND>,
    view: Option<(ICoreWebView2Controller, ICoreWebView2)>,
    ready: bool,
    list: Vec<Notice>,
    /// They came while nothing may get in the way.
    held: Vec<Notice>,
    /// Windows shows or keeps these.
    away: Vec<Notice>,
    /// What the engine was told about each site, so that a page knows at once whether it may.
    told: HashMap<String, bool>,
}

impl App {
    pub(super) fn notified(&mut self, tab: TabId, id: usize, text: NoticeText) {
        let Some(w) = self.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == tab)) else { return };
        let (private, Some(t)) = (w.private, w.tabs.iter().find(|t| t.id == tab)) else { return };
        let site = Url::parse(&text.origin).ok().and_then(|u| site_of(&u)).unwrap_or_default();
        // The engine may remember an older answer than Dust does.
        if self.right(private, t, &site, "Notifications") != Some(true) {
            text.closed();
            return;
        }
        if !private {
            let saved = self.rules.used(&site, "Notifications", now());
            self.check(saved);
        }
        // It says more than its title does.
        if let Some(t) = self.find_tab(tab) {
            t.tells = true;
        }
        self.drop_guessed(tab);
        // A site that says the same thing anew replaces what it said before.
        let same = |n: &Notice| !text.tag.is_empty() && n.text.tag == text.tag && n.from.as_ref().is_some_and(|(_, s)| *s == site);
        self.drop_silently(same);
        let notice = Notice { id, from: Some((tab, site)), text, guessed: false };
        self.show_or_hold(tab, notice);
    }

    fn show_or_hold(&mut self, tab: TabId, notice: Notice) {
        let quiet = window::is_occupied() || self.windows.iter().any(|w| w.only.is_some_and(|only| only != tab));
        let front = self.windows.iter().any(|w| window::is_in_front(w.hwnd));
        let focused = self.windows.iter().any(|w| w.only.is_some());
        if !focused && self.give_to_windows(&notice, front) && !front {
            self.chime_for(&notice, quiet);
            notice.text.shown();
            return;
        }
        if quiet {
            self.notices.held.push(notice);
            if self.notices.held.len() > MOST {
                self.notices.held.remove(0).text.closed();
            }
            return;
        }
        self.show_notice(notice);
    }

    fn drop_guessed(&mut self, tab: TabId) {
        let old = |n: &Notice| n.guessed && n.from.as_ref().is_some_and(|(t, _)| *t == tab);
        self.drop_silently(old);
    }

    /// Something newer takes their place.
    fn drop_silently(&mut self, old: impl Fn(&Notice) -> bool) {
        self.notices.list.retain(|n| !old(n));
        self.notices.held.retain(|n| !old(n));
        self.notices.away.retain(|n| {
            let goes = old(n);
            if goes {
                toast::hide(n.id);
            }
            !goes
        });
    }

    fn hidden_words(&self, n: &Notice) -> (String, String) {
        if !self.settings.notice_text() && n.from.is_some() { (tr("New notification"), String::new()) } else { (n.text.title.clone(), n.text.body.clone()) }
    }

    /// Gives one to Windows, which knows by itself when nothing may get in the way. Private windows leave nothing there.
    fn give_to_windows(&mut self, notice: &Notice, only_keep: bool) -> bool {
        let private = notice.from.as_ref().is_some_and(|(tab, _)| self.window_of(*tab).is_some_and(|w| w.private));
        if private || !self.settings.notice_windows() {
            return false;
        }
        let (title, body) = self.hidden_words(notice);
        let from = notice.from.as_ref().and_then(|(_, s)| Url::parse(s).ok()).map(|u| display_host(&u)).unwrap_or_default();
        let off = notice.from.is_some().then(|| tr("Turn off for this site"));
        let words = toast::Words { title: &title, body: &body, from: &from, off: off.as_deref(), stay: notice.text.stay };
        if !toast::show(notice.id, &self.root, &words, only_keep) {
            return false;
        }
        self.notices.away.push(notice.clone());
        if self.notices.away.len() > MOST {
            let oldest = self.notices.away.remove(0);
            toast::hide(oldest.id);
        }
        true
    }

    pub(super) fn toast_done(&mut self, id: usize, done: toast::Done) {
        let Some(site) = self.notices.away.iter().find(|n| n.id == id).map(|n| n.from.clone()) else { return };
        match done {
            toast::Done::Open => {
                // Its tab may be closed by now, and then the site is opened anew.
                let gone = site.filter(|(tab, _)| self.window_of(*tab).is_none()).and_then(|(_, s)| Url::parse(&s).ok());
                let first = self.windows.iter().find(|w| !w.private).map(|w| (w.id, w.hwnd));
                self.open_notice(id);
                if let (Some(url), Some((window, hwnd))) = (gone, first) {
                    self.new_tab(window, Some(url));
                    if !window::in_background() {
                        window::bring_forward(hwnd);
                    }
                }
            }
            toast::Done::Off => self.notice_said(NoticeCommand::Off { id }),
            toast::Done::Away => self.notice_said(NoticeCommand::Close { id, late: false }),
        }
    }

    fn open_notice(&mut self, id: usize) {
        let Some(n) = self.take_notice(id) else { return };
        n.text.clicked();
        if let Some((tab, _)) = n.from {
            self.go_to_tab(tab);
        }
    }

    /// The title of a tab may say that something new is there. The engine has no push service, so for sites like
    /// Instagram this is the only sign of a message.
    pub(super) fn hear_title(&mut self, tab: TabId) {
        let guest = self.is_guest();
        let Some(w) = self.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == tab)) else { return };
        let (private, hwnd, front) = (w.private, w.hwnd, w.active == tab);
        let Some(t) = w.tabs.iter().find(|t| t.id == tab).filter(|t| t.is_web() && !t.error_page) else { return };
        let Some((url, site)) = t.committed.as_ref().and_then(|u| Some((u.clone(), site_of(u)?))) else { return };
        let (right, title, looked_at) = (self.right(private, t, &site, "Notifications"), t.title.clone(), t.hidden.is_none() && window::is_in_front(hwnd));
        let empty = t.prompts.is_empty() && !t.loading;
        let Some(t) = self.find_tab(tab) else { return };
        let new = t.news.hear(&title, looked_at, now().saturating_mul(1000));
        let tells = t.tells;
        match right {
            Some(true) => if let Some(number) = new.filter(|_| !tells) {
                let words = if number == 1 { tr("Something new is waiting for you.") } else { say!("{0} new things are waiting for you.", number) };
                let text = NoticeText { origin: site.clone(), title: say!("New on {0}", display_host(&url)), body: words, ..Default::default() };
                let id = self.id();
                self.drop_guessed(tab);
                self.show_or_hold(tab, Notice { id, from: Some((tab, site)), text, guessed: true });
            },
            None => {
                let worth = browser_core::news::is_worth_asking(&url, &title) || cfg!(debug_assertions) && url.path().starts_with("/inbox-test");
                if worth && empty && front && !private && !guest && self.asked_news.insert(site.clone()) {
                    let id = self.id();
                    if let Some(t) = self.find_tab(tab) {
                        t.prompts.push_back((id, Prompt::News { site }));
                    }
                    self.refresh();
                }
            }
            Some(false) => {}
        }
    }

    pub(super) fn news_answered(&mut self, site: &str, allow: bool) {
        let saved = self.rules.set(site, "Notifications", Some(allow));
        self.check(saved);
        self.settle_notices();
    }

    /// Sites people write to each other on can only say something while they are open, so their tabs from last time are opened behind the others.
    pub(super) fn open_for_news(&mut self) {
        const MOST_OPENED: usize = 4;
        if self.light() || window::memory_is_short() {
            return;
        }
        let allowed = |u: &Url| browser_core::news::is_for_messages(u) && site_of(u).is_some_and(|s| self.rules.rule(&s, "Notifications").is_some_and(|r| r.allow));
        let all = || self.windows.iter().filter(|w| !w.private && w.ready).flat_map(|w| w.tabs.iter().map(move |t| (w.id, t)));
        let open = all().filter(|(_, t)| t.core.is_some() && t.committed.as_ref().is_some_and(&allowed)).count();
        let closed: Vec<_> = all().filter(|(_, t)| t.is_web() && t.core.is_none() && !t.creating && t.pending.as_ref().is_some_and(&allowed)).map(|(w, t)| (w, t.id)).take(MOST_OPENED.saturating_sub(open)).collect();
        for (window, tab) in closed {
            self.wake(window, tab);
        }
    }

    /// What had to wait comes when nothing is in the way any more.
    pub(super) fn notices_later(&mut self) {
        if self.notices.held.is_empty() || window::is_occupied() || self.windows.iter().any(|w| w.only.is_some()) {
            return;
        }
        for notice in std::mem::take(&mut self.notices.held) {
            self.show_notice(notice);
        }
    }

    pub(super) fn try_notice(&mut self) {
        let text = NoticeText { title: tr("This is how a notification looks"), body: tr("A click opens the tab it came from. The bell turns the site's notifications off."), ..Default::default() };
        let notice = Notice { id: self.id(), from: None, text, guessed: false };
        self.give_to_windows(&notice, false);
        self.show_notice(notice);
    }

    /// Something Dust itself has to say, also when its window is out of sight.
    pub(super) fn tell(&mut self, title: &str, body: &str) {
        let id = self.id();
        let notice = Notice { id, from: None, text: NoticeText { title: title.into(), body: body.into(), ..Default::default() }, guessed: false };
        if !self.windows.iter().any(|w| window::is_in_front(w.hwnd)) && self.give_to_windows(&notice, false) {
            return self.chime_for(&notice, false);
        }
        self.show_notice(notice);
    }

    fn show_notice(&mut self, notice: Notice) {
        self.chime_for(&notice, false);
        notice.text.shown();
        self.notices.list.push(notice);
        if self.notices.list.len() > MOST {
            self.notices.list.remove(0).text.closed();
        }
        if self.notices.hwnd.is_none() {
            let Ok(hwnd) = window::create_notices() else { return };
            self.notices.hwnd = Some(hwnd);
            if engine::create_view(&self.environment, hwnd, Profile::Interface, |result| post(Event::NoticesReady(result))).is_err() {
                self.drop_notices();
            }
        }
        self.send_notices();
    }

    fn chime_for(&self, notice: &Notice, quiet: bool) {
        if quiet {
            return;
        }
        let own = notice.from.as_ref().and_then(|(_, site)| self.rules.rule(site, "Notifications")).map_or("", |r| r.sound.as_str());
        if let Some(tune) = browser_core::tunes::chosen(self.settings.notice_sound() && !notice.text.silent, self.settings.notice_tune(), own) {
            window::chime(tune);
        }
    }

    pub(super) fn notices_ready(&mut self, result: Result<ICoreWebView2Controller>) {
        let environment = self.environment.clone();
        self.notices.view = result.and_then(|controller| {
            let core = engine::setup_interface(&environment, &controller, OwnPage::Notices)?;
            unsafe {
                controller.SetBounds(windows::Win32::Foundation::RECT { left: 0, top: 0, right: 2000, bottom: 3000 })?;
                controller.SetIsVisible(true)?;
            }
            Ok((controller, core))
        }).ok();
        if self.notices.view.is_none() {
            self.drop_notices();
        }
    }

    fn send_notices(&mut self) {
        if !self.notices.ready {
            return;
        }
        let cards: Vec<_> = self.notices.list.iter().rev().take(3).map(|n| {
            let host = n.from.as_ref().and_then(|(_, s)| Url::parse(s).ok()).map_or_else(|| "Dust".to_owned(), |u| display_host(&u));
            let icon = n.from.as_ref().and_then(|(tab, site)| self.windows.iter().flat_map(|w| &w.tabs).find(|t| t.id == *tab).and_then(|t| t.icon().map(str::to_owned)).or_else(|| self.icon_for(site).map(|i| i.to_string())));
            let (title, body) = self.hidden_words(n);
            json!({ "id": n.id, "host": host, "own": n.from.is_none(), "icon": icon, "title": title, "body": body, "stay": n.text.stay })
        }).collect();
        let mut content = json!({ "type": "notices", "cards": cards, "more": self.notices.list.len().saturating_sub(3), "top": self.settings.notice_top() });
        self.paint(&mut content, false);
        if let Some((controller, core)) = &self.notices.view {
            engine::set_background(controller, core, content["dark"] == true, content["colors"]["bar"].as_str().unwrap_or_default());
            unsafe {
                let _ = core.PostWebMessageAsJson(&HSTRING::from(content.to_string()));
            }
        }
    }

    pub(super) fn notice_said(&mut self, command: NoticeCommand) {
        match command {
            NoticeCommand::Ready => {
                self.notices.ready = true;
                self.send_notices();
            }
            NoticeCommand::Size { width, height } => if let Some(hwnd) = self.notices.hwnd {
                if self.notices.list.is_empty() {
                    window::hide(hwnd);
                } else {
                    let beside = self.notices.list.last().and_then(|n| n.from.as_ref()).and_then(|(tab, _)| self.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == *tab))).or(self.windows.first()).map(|w| w.hwnd);
                    window::place_notices(hwnd, beside.unwrap_or_default(), (width.clamp(1, 2000), height.clamp(1, 3000)), self.settings.notice_top());
                }
            },
            NoticeCommand::Open { id } => self.open_notice(id),
            // The notification centre still has it, so the site is not told that it is over.
            NoticeCommand::Close { id, late: true } if self.notices.away.iter().any(|n| n.id == id) => {
                self.notices.list.retain(|n| n.id != id);
                self.send_notices();
            }
            NoticeCommand::Close { id, .. } => if let Some(n) = self.take_notice(id) {
                n.text.closed();
            },
            NoticeCommand::CloseAll => {
                for n in std::mem::take(&mut self.notices.list) {
                    n.text.closed();
                    self.notices.away.retain(|a| a.id != n.id);
                    toast::hide(n.id);
                }
                self.send_notices();
            }
            NoticeCommand::Off { id } => {
                let Some((tab, site)) = self.take_notice(id).and_then(|n| { n.text.closed(); n.from }) else { return };
                let private = self.window_of(tab).is_some_and(|w| w.private);
                if let Some(t) = self.find_tab(tab) {
                    t.decisions.remove(&(site.clone(), "Notifications"));
                    if private {
                        t.decisions.insert((site.clone(), "Notifications"), false);
                    }
                }
                if !private {
                    let saved = self.rules.set(&site, "Notifications", Some(false));
                    self.check(saved);
                }
                let from = |n: &Notice| n.from.as_ref().is_some_and(|(_, s)| *s == site);
                self.notices.away.iter().filter(|n| from(n)).for_each(|n| toast::hide(n.id));
                for list in [&mut self.notices.list, &mut self.notices.held, &mut self.notices.away] {
                    list.iter().filter(|n| from(n)).for_each(|n| n.text.closed());
                    list.retain(|n| !from(n));
                }
                self.send_notices();
                self.refresh();
                // The settings may be open and show this site.
                for window in self.windows.iter().filter(|w| w.ready).map(|w| w.id).collect::<Vec<_>>() {
                    self.send_rules(window);
                }
            }
            NoticeCommand::Crashed => self.drop_notices(),
        }
    }

    /// The site took it back itself.
    pub(super) fn notice_gone(&mut self, id: usize) {
        self.notices.held.retain(|n| n.id != id);
        self.take_notice(id);
    }

    fn take_notice(&mut self, id: usize) -> Option<Notice> {
        let away = self.notices.away.iter().position(|n| n.id == id).map(|at| self.notices.away.remove(at));
        if away.is_some() {
            toast::hide(id);
        }
        let card = self.notices.list.iter().position(|n| n.id == id).map(|at| self.notices.list.remove(at));
        if card.is_some() {
            self.send_notices();
        }
        card.or(away)
    }

    fn drop_notices(&mut self) {
        let old = &mut self.notices;
        std::mem::take(&mut old.list).iter().for_each(|n| n.text.closed());
        old.ready = false;
        if let Some((controller, _)) = old.view.take() {
            unsafe {
                let _ = controller.Close();
            }
        }
        if let Some(hwnd) = old.hwnd.take() {
            window::destroy(hwnd);
        }
    }

    /// With nothing to show, its window needs no memory.
    pub(super) fn rest_notices(&mut self) {
        if self.notices.hwnd.is_some() && self.notices.ready && self.notices.list.is_empty() {
            self.drop_notices();
        }
    }

    /// Tells the engine what the person decided. Without it, a page would believe that it still has to ask after each visit.
    pub(super) fn settle_notices(&mut self) {
        let wanted: HashMap<String, bool> = self.rules.all().filter_map(|(site, rules)| Some((site.to_owned(), rules.get("Notifications")?.allow))).collect();
        if wanted == self.notices.told {
            return;
        }
        let Some(core) = self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs).find_map(|t| t.core.clone()) else { return };
        for (site, allow) in &wanted {
            if self.notices.told.get(site) != Some(allow) {
                let _ = engine::tell_notices(&core, site, Some(*allow));
            }
        }
        for site in self.notices.told.keys().filter(|s| !wanted.contains_key(*s)) {
            let _ = engine::tell_notices(&core, site, None);
        }
        self.notices.told = wanted;
    }

    /// The tabs that must stay awake to be able to say something.
    pub(super) fn waiting_for_news(&self) -> Vec<TabId> {
        self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs)
            .filter(|t| t.committed.as_ref().and_then(site_of).is_some_and(|s| self.rules.rule(&s, "Notifications").is_some_and(|r| r.allow))).map(|t| t.id).collect()
    }
}
