//! What sites want to tell while the person does something else: small cards in a corner of the screen, drawn by Dust.

use super::*;
use super::site::now;
use crate::{engine::{NoticeText, OwnPage}, events::NoticeCommand};
use browser_core::site_rules::site_of;

const MOST: usize = 30;

pub(super) struct Notice {
    id: usize,
    /// Nothing for the one that only shows how they look.
    from: Option<(TabId, String)>,
    text: NoticeText,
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
        // A site that says the same thing anew replaces what it said before.
        let same = |n: &Notice| !text.tag.is_empty() && n.text.tag == text.tag && n.from.as_ref().is_some_and(|(_, s)| *s == site);
        self.notices.list.retain(|n| !same(n));
        self.notices.held.retain(|n| !same(n));
        let notice = Notice { id, from: Some((tab, site)), text };
        let quiet = window::is_occupied() || self.windows.iter().any(|w| w.only.is_some_and(|only| only != tab));
        if quiet {
            self.notices.held.push(notice);
            if self.notices.held.len() > MOST {
                self.notices.held.remove(0).text.closed();
            }
            return;
        }
        self.show_notice(notice);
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
        let id = self.id();
        self.show_notice(Notice { id, from: None, text });
    }

    /// Something Dust itself has to say, also when its window is out of sight.
    pub(super) fn tell(&mut self, title: &str, body: &str) {
        let id = self.id();
        self.show_notice(Notice { id, from: None, text: NoticeText { title: title.into(), body: body.into(), ..Default::default() } });
    }

    fn show_notice(&mut self, notice: Notice) {
        let own = notice.from.as_ref().and_then(|(_, site)| self.rules.rule(site, "Notifications")).map_or("", |r| r.sound.as_str());
        if let Some(tune) = browser_core::tunes::chosen(self.settings.notice_sound() && !notice.text.silent, self.settings.notice_tune(), own) {
            window::chime(tune);
        }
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
        let hide = !self.settings.notice_text();
        let cards: Vec<_> = self.notices.list.iter().rev().take(3).map(|n| {
            let host = n.from.as_ref().and_then(|(_, s)| Url::parse(s).ok()).map_or_else(|| "Dust".to_owned(), |u| display_host(&u));
            let icon = n.from.as_ref().and_then(|(tab, site)| self.windows.iter().flat_map(|w| &w.tabs).find(|t| t.id == *tab).and_then(|t| t.icon().map(str::to_owned)).or_else(|| self.icon_for(site).map(|i| i.to_string())));
            let (title, body) = if hide && n.from.is_some() { (tr("New notification"), String::new()) } else { (n.text.title.clone(), n.text.body.clone()) };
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
            NoticeCommand::Open { id } => {
                let Some(n) = self.take_notice(id) else { return };
                n.text.clicked();
                if let Some((tab, _)) = n.from {
                    self.go_to_tab(tab);
                }
            }
            NoticeCommand::Close { id } => if let Some(n) = self.take_notice(id) {
                n.text.closed();
            },
            NoticeCommand::CloseAll => {
                std::mem::take(&mut self.notices.list).iter().for_each(|n| n.text.closed());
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
                for list in [&mut self.notices.list, &mut self.notices.held] {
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
        let at = self.notices.list.iter().position(|n| n.id == id)?;
        let notice = self.notices.list.remove(at);
        self.send_notices();
        Some(notice)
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
