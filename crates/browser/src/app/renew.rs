//! Newer releases of Dust, and being the browser that Windows opens links with.

use super::*;
use crate::update::{self, News};
use browser_core::update::{How, Updates, Version, is_due};

/// Going back and forth between pages asks nobody twice, in seconds.
const JUST_NOW: u64 = 60;

#[derive(Default)]
pub struct Renewal {
    known: Updates,
    busy: bool,
    /// Whether this Dust has looked since it was opened, and when it last reached nobody.
    looked: bool,
    failed_at: Option<u64>,
    /// What the last look led to, as a word for the interface.
    said: &'static str,
    /// The release there is, and whether it was loaded and checked.
    there: Option<(String, String, bool)>,
    /// What the installer said when it was done.
    done: Option<serde_json::Value>,
    /// What is new in the version that runs.
    notes: String,
    /// Whether links open in Dust. None when Windows does not know this copy.
    default: Option<bool>,
    closed: bool,
    /// Asked for by hand, so whatever comes is told.
    pressed: bool,
    /// The version before this one, until the page of what is new was opened. Empty when it is not known.
    fresh: Option<String>,
}

impl Renewal {
    /// Whether a new version waits to be put in place.
    pub(super) fn is_ready(&self) -> bool {
        self.there.as_ref().is_some_and(|(_, _, ready)| *ready)
    }
}

impl App {
    pub(super) fn start_renewal(&mut self) {
        let mut known = update::load(&self.root);
        let done = update::last_change(&self.root);
        if let Some(bad) = done.as_ref().filter(|d| d["ok"] == false || d["back"] == true).and_then(|d| d["version"].as_str()).filter(|v| Version::read(v).is_some()) {
            known = update::change(&self.root, |u| if !u.refused.iter().any(|r| r == bad) { u.refused.push(bad.to_owned()) }).unwrap_or(known);
        }
        // A person who has used Dust before sees once what this version brought, however it got here.
        let known_here = known.seen.is_some() || self.root.join("settings.json").exists() || self.root.join("session.json").exists();
        self.decide_welcome(known_here);
        let newer = known.seen.as_deref().and_then(Version::read).is_none_or(|v| Version::read(update::NOW).is_some_and(|now| now > v));
        let fresh = (newer && known_here && !self.is_guest()).then(|| known.seen.clone().unwrap_or_default());
        if known.seen.as_deref() != Some(update::NOW) && !self.is_guest() {
            known = update::change(&self.root, |u| u.seen = Some(update::NOW.into())).unwrap_or(known);
        }
        if fresh.is_some() && known.count {
            update::count_one(known.channel);
        }
        let there = known.ready.as_ref().and_then(|_| update::ready(&self.root)).filter(|(v, _)| !known.refused.contains(v)).map(|(v, n)| (v, n, true));
        if there.is_none() && known.ready.is_some() {
            known = update::change(&self.root, |u| u.ready = None).unwrap_or(known);
        }
        self.renewal = Renewal { known, done, there, notes: update::notes_now(&self.root), fresh, default: window::is_default_browser(), ..Default::default() };
    }

    /// Opens what is new beside the tabs that were there, once, after an update.
    pub(super) fn show_news_once(&mut self, window: WindowId) {
        if self.window(window).is_none_or(|w| w.private || w.aside || !w.ready) || window::in_background() && window::test_setting("BROWSER_TEST_NEWS").is_none() {
            return;
        }
        if let Some(before) = self.renewal.fresh.take() {
            self.open_news(window, &before);
        }
    }

    pub(super) fn open_news(&mut self, window: WindowId, before: &str) {
        let from = if before.is_empty() { String::new() } else { format!("&from={before}") };
        self.new_tab(window, update::on_the_site(&format!("/whats-new/?version={}{from}", update::NOW)));
    }

    pub(super) fn describe_renewal(&self, w: &Window) -> serde_json::Value {
        let r = &self.renewal;
        // One line at the top at most, and never in a private window or during a focus session.
        let quiet = w.private || w.work.is_some() || self.is_guest() || self.welcomes();
        let mut ask = if quiet { "" } else { self.renewal_asks() };
        let mut about = serde_json::Value::Null;
        if !quiet && ask.is_empty() {
            (ask, about) = self.account_asks();
        }
        json!({ "how": r.known.how, "channel": r.known.channel, "checked_at": r.known.checked_at, "busy": r.busy, "said": r.said, "there": r.there.as_ref().map(|(v, n, ready)| json!({ "version": v, "notes": n, "ready": ready })),
            "done": r.done, "bring": ask == "done" && self.never_brought(), "notes": r.notes, "count": r.known.count, "problems": !r.known.quiet, "key": update::has_key(), "installed": update::home().is_some(), "before": update::before(), "arch": update::ARCH, "default": r.default, "ask": ask, "about": about })
    }

    /// What the line at the top says about versions and about being the usual browser.
    pub(super) fn renewal_asks(&self) -> &'static str {
        let r = &self.renewal;
        if r.done.is_some() { "done" }
            else if r.closed { "" }
            else if r.there.as_ref().is_some_and(|(_, _, ready)| *ready || r.known.how == How::Tell) { "update" }
            else if r.default == Some(false) && self.settings.default_after() <= site::now() { "default" } else { "" }
    }

    /// Only a copy that can be brought up to date looks by itself.
    fn may_look(&self) -> bool {
        !self.renewal.busy && self.renewal.known.how != How::Off && update::has_key() && update::home().is_some() && !self.is_guest()
    }

    /// Looks soon after Dust was opened, and then every few hours.
    pub(super) fn renew_sometimes(&mut self) {
        if self.renewal.busy {
            return;
        }
        // Every profile is a program of its own, and another one may have looked.
        let known = update::load(&self.root);
        if known.checked_at != self.renewal.known.checked_at && known.ready.is_some() && known.ready.as_ref() != self.renewal.there.as_ref().filter(|t| t.2).map(|t| &t.0) {
            if let Some((version, notes)) = update::ready(&self.root).filter(|(v, _)| !known.refused.contains(v)) {
                (self.renewal.there, self.renewal.closed) = (Some((version, notes, true)), false);
            }
        }
        self.renewal.known = known;
        if self.may_look() && is_due(site::now(), self.renewal.known.checked_at, self.renewal.looked, self.renewal.failed_at) {
            self.look_for_update(false);
        }
    }

    fn look_for_update(&mut self, pressed: bool) {
        if self.renewal.busy {
            return;
        }
        self.renewal.known = update::load(&self.root);
        self.renewal.looked = true;
        // One that was refused may come back when the person asks for it.
        let refused = if pressed { Vec::new() } else { self.renewal.known.refused.clone() };
        (self.renewal.busy, self.renewal.pressed, self.renewal.said) = (true, pressed, "");
        let whole = update::home().is_some() && self.renewal.known.how == How::Auto;
        update::look(&self.root, dispatcher().0 as isize, self.renewal.known.channel, refused, whole);
    }

    pub(super) fn update_known(&mut self, news: News) {
        self.renewal.busy = false;
        self.renewal.failed_at = matches!(news, News::Unreachable).then(site::now);
        let (said, there) = match news {
            News::Newest(true) => ("newest", None),
            News::Newest(false) => ("none", None),
            News::Wrong => ("wrong", None),
            News::Unreachable => ("unreachable", self.renewal.there.take()),
            News::There { version, notes } => ("", Some((version, notes, false))),
            News::Ready { version, notes } => ("", Some((version, notes, true))),
        };
        if self.renewal.there.as_ref().map(|t| &t.0) != there.as_ref().map(|t| &t.0) {
            self.renewal.closed = false;
        }
        let ready = there.as_ref().filter(|t| t.2).map(|t| t.0.clone());
        let pressed = self.renewal.pressed;
        (self.renewal.said, self.renewal.there) = (said, there);
        let saved = update::change(&self.root, |u| {
            if said != "unreachable" {
                u.ready = ready.clone();
                u.checked_at = site::now();
            }
            if pressed && let Some(version) = &ready {
                u.refused.retain(|r| r != version);
            }
        });
        match saved {
            Ok(known) => self.renewal.known = known,
            Err(e) => self.check(Err(e)),
        }
    }

    /// Says so the first time, and where to turn it off.
    pub(super) fn problem_sent(&mut self) {
        self.ask_nothing_more();
        let known = update::load(&self.root);
        let Some(id) = self.windows.iter().find(|w| w.ready && !w.aside && !w.private).map(|w| w.id) else { return };
        if !known.told && let Ok(known) = update::change(&self.root, |u| u.told = true) {
            self.renewal.known = known;
            self.notice(id, "Dust had a problem and told its maker, without any site or name. You can turn this off in Settings, under Privacy.");
        }
    }

    pub(super) fn update_command(&mut self, window: WindowId, command: UpdateCommand) {
        let change = |app: &mut Self, change: &dyn Fn(&mut Updates)| match update::change(&app.root, change) {
            Ok(known) => app.renewal.known = known,
            Err(e) => app.check(Err(e)),
        };
        match command {
            UpdateCommand::Check => self.look_for_update(true),
            UpdateCommand::Visit => {
                if self.may_look() && site::now().abs_diff(self.renewal.known.checked_at) >= JUST_NOW {
                    self.look_for_update(false);
                }
            }
            UpdateCommand::How { how } => change(self, &|u| u.how = how),
            UpdateCommand::Channel { channel } => {
                change(self, &|u| (u.channel, u.ready) = (channel, None));
                self.renewal.there = None;
                self.look_for_update(true);
            }
            UpdateCommand::News => self.open_news(window, ""),
            UpdateCommand::Help => self.new_tab(window, update::on_the_site("/help/")),
            UpdateCommand::Report => self.new_tab(window, update::on_the_site("/help/report/")),
            UpdateCommand::Count { on } => change(self, &|u| u.count = on),
            UpdateCommand::Problems { on } => {
                change(self, &|u| (u.quiet, u.told) = (!on, true));
                crate::problems::allow(on);
            }
            UpdateCommand::Load => {
                if !self.renewal.busy {
                    (self.renewal.busy, self.renewal.pressed, self.renewal.said) = (true, true, "");
                    update::look(&self.root, dispatcher().0 as isize, self.renewal.known.channel, Vec::new(), true);
                }
            }
            UpdateCommand::Install => self.leave_for(window, |root, person| update::install(root, Some(person))),
            UpdateCommand::Back => {
                let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
                if self.ask(hwnd, "Go back to the version from before the last update? Dust closes and opens again. Your data stays.", "Go back") {
                    self.leave_for(window, update::go_back);
                }
            }
            UpdateCommand::Close => {
                if self.renewal.done.take().is_none() {
                    self.renewal.closed = true;
                }
            }
            UpdateCommand::MakeDefault => if self.renewal.default.is_none() {
                self.notice(window, "Windows doesn't know this copy of Dust. Install Dust with its installer first.");
            } else if let Some(hwnd) = self.window(window).map(|w| w.hwnd) {
                window::open_default_apps(hwnd);
            },
        }
    }

    /// The installer closes Dust and opens it again, with its tabs.
    fn leave_for(&mut self, window: WindowId, begin: impl Fn(&std::path::Path, &str) -> bool) {
        self.keeps_tabs = true;
        self.saved_session = Session::default();
        self.save_session();
        if !begin(&self.root, &self.person) {
            self.keeps_tabs = false;
            self.notice(window, "The installer couldn't be started. Your version of Dust is unchanged.");
        }
    }

    /// The person may come back from the settings of Windows.
    pub(super) fn look_at_default(&mut self) {
        self.renewal.default = window::is_default_browser();
    }
}
