//! Newer releases of Dust, and being the browser that Windows opens links with.

use super::*;
use crate::update::{self, News};
use browser_core::update::{How, Updates, Version};

/// How long after the last look Dust looks again by itself, in seconds.
const AGAIN: u64 = 12 * 3600;

#[derive(Default)]
pub struct Renewal {
    known: Updates,
    busy: bool,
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
}

impl App {
    pub(super) fn start_renewal(&mut self) {
        let mut known = update::load(&self.root);
        let done = update::last_change(&self.root);
        if let Some(bad) = done.as_ref().filter(|d| d["ok"] == false || d["back"] == true).and_then(|d| d["version"].as_str()).filter(|v| Version::read(v).is_some()) {
            known = update::change(&self.root, |u| if !u.refused.iter().any(|r| r == bad) { u.refused.push(bad.to_owned()) }).unwrap_or(known);
        }
        let there = known.ready.as_ref().and_then(|_| update::ready(&self.root)).filter(|(v, _)| !known.refused.contains(v)).map(|(v, n)| (v, n, true));
        if there.is_none() && known.ready.is_some() {
            known = update::change(&self.root, |u| u.ready = None).unwrap_or(known);
        }
        self.renewal = Renewal { known, done, there, notes: update::notes_now(&self.root), default: window::is_default_browser(), ..Default::default() };
    }

    pub(super) fn describe_renewal(&self, w: &Window) -> serde_json::Value {
        let r = &self.renewal;
        // One line at the top at most, and never in a private window or during a focus session.
        let ask = if w.private || w.work.is_some() || self.is_guest() { "" }
            else if r.done.is_some() { "done" }
            else if r.closed { "" }
            else if r.there.as_ref().is_some_and(|(_, _, ready)| *ready || r.known.how == How::Tell) { "update" }
            else if r.default == Some(false) && self.settings.default_after() <= site::now() { "default" } else { "" };
        json!({ "how": r.known.how, "channel": r.known.channel, "checked_at": r.known.checked_at, "busy": r.busy, "said": r.said, "there": r.there.as_ref().map(|(v, n, ready)| json!({ "version": v, "notes": n, "ready": ready })),
            "done": r.done, "notes": r.notes, "key": update::has_key(), "installed": update::home().is_some(), "before": update::before(), "arch": update::ARCH, "default": r.default, "ask": ask })
    }

    /// Looks at most twice a day by itself, and only in a copy that can be brought up to date.
    pub(super) fn renew_sometimes(&mut self) {
        let known = &self.renewal.known;
        if known.how != How::Off && site::now().saturating_sub(known.checked_at) > AGAIN && update::has_key() && update::home().is_some() && !self.is_guest() {
            self.look_for_update(false);
        }
    }

    fn look_for_update(&mut self, pressed: bool) {
        if self.renewal.busy {
            return;
        }
        self.renewal.known = update::load(&self.root);
        // One that was refused may come back when the person asks for it.
        let refused = if pressed { Vec::new() } else { self.renewal.known.refused.clone() };
        (self.renewal.busy, self.renewal.pressed, self.renewal.said) = (true, pressed, "");
        let whole = update::home().is_some() && self.renewal.known.how == How::Auto;
        update::look(&self.root, dispatcher().0 as isize, self.renewal.known.channel, refused, whole);
    }

    pub(super) fn update_known(&mut self, news: News) {
        self.renewal.busy = false;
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
            }
            if pressed && let Some(version) = &ready {
                u.refused.retain(|r| r != version);
            }
            u.checked_at = site::now();
        });
        match saved {
            Ok(known) => self.renewal.known = known,
            Err(e) => self.check(Err(e)),
        }
    }

    pub(super) fn update_command(&mut self, window: WindowId, command: UpdateCommand) {
        let change = |app: &mut Self, change: &dyn Fn(&mut Updates)| match update::change(&app.root, change) {
            Ok(known) => app.renewal.known = known,
            Err(e) => app.check(Err(e)),
        };
        match command {
            UpdateCommand::Check => self.look_for_update(true),
            UpdateCommand::How { how } => change(self, &|u| u.how = how),
            UpdateCommand::Channel { channel } => {
                change(self, &|u| (u.channel, u.ready) = (channel, None));
                self.renewal.there = None;
                self.look_for_update(true);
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
