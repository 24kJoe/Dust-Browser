use crate::{app::Typed, engine::{flag, text}, events::*, guard, tools::Tools};
use browser_core::{Url, address::display_host, connection::Connection, https_policy::HttpsPolicy, media::Media, reader::Article, words::tr};
use std::{cell::RefCell, collections::{HashMap, VecDeque}, rc::Rc, time::Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
use windows::core::{HSTRING, Interface};

#[derive(PartialEq)]
pub enum View {
    Web,
    Start,
    /// `after_error` means the failed attempt replaced the previous page.
    Insecure { url: Url, after_error: bool },
    /// The page could not be shown, for this reason and with this answer of the server. Without a reason another attempt has just begun.
    Failed { why: &'static str, http: i32 },
    Crashed,
    History,
    Favorites,
    Downloads,
    Settings,
    Shortcuts,
    Reader,
    Extensions,
    Profiles,
    Passwords,
    /// Screen time and focus.
    Time,
    /// The site has had its time for today.
    Enough,
}

/// An https attempt that can fall back to asking about http.
pub struct Upgrade {
    pub original: Url,
    /// The address was typed without a scheme, so https was our guess.
    pub guessed: bool,
    /// The engine's number for this attempt, once it has begun. The page before it may still finish after that.
    pub started: Option<u64>,
}

pub enum Prompt {
    Permission(PermissionRequest),
    /// A page wanted a window, or wanted to go there itself.
    Popup { from: String, url: Url, moved: bool },
    Password { typed: Typed, new: bool },
    Dialog(DialogRequest),
    SignIn(SignInRequest),
}

pub struct Tab {
    pub id: TabId,
    pub view: View,
    pub controller: Option<ICoreWebView2Controller>,
    pub core: Option<ICoreWebView2>,
    pub creating: bool,
    pub opener: Option<Opener>,
    /// Opened by a page, which can keep changing what is in it. Its address counts only once loaded.
    pub from_page: bool,
    /// The tab whose page opened this one.
    pub opened_by: Option<TabId>,
    /// What was typed to sign in here.
    pub typed: Option<Typed>,
    /// The page asked to close while a download still needs an answer here.
    pub closes_when_answered: bool,
    /// Asked for, but not showing yet.
    pub pending: Option<Url>,
    /// The page that is really showing.
    pub committed: Option<Url>,
    pub error_page: bool,
    /// What the engine says about the connection of the page that is showing. Empty until it has answered.
    pub connection: Option<Connection>,
    pub title: String,
    /// A site's name and its small picture, as a data address. Read it with `icon`.
    pub site_icon: Option<(String, String)>,
    pub pinned: bool,
    /// The number of the group it belongs to.
    pub group: Option<usize>,
    /// It has made sound since its page was opened, so it stays in the media panel while paused.
    pub heard: bool,
    pub media: Option<Media>,
    pub playing: bool,
    pub muted: bool,
    /// Dust itself took the sound away, because of a rule or a focus session.
    pub hushed: bool,
    /// How many cookies the site had when somebody last looked.
    pub cookies: Option<usize>,
    /// What the site may do was changed after its page had loaded.
    pub stale: bool,
    pub loading: bool,
    /// The page has an article, so the reader view is offered.
    pub readable: bool,
    pub article: Option<Article>,
    /// How long somebody looked at it since it was opened, in milliseconds.
    pub looked_at: u64,
    /// Since when nobody has seen this tab.
    pub hidden: Option<Instant>,
    pub asleep: bool,
    /// Set while it sleeps, if the page could be closed and loaded again without losing anything: where it was scrolled to.
    pub can_go: Option<(i32, i32)>,
    /// The page was closed to save memory. It is loaded again, to this place, when the tab is opened.
    pub put_away: Option<(i32, i32)>,
    pub upgrade: Option<Upgrade>,
    pub policy: Rc<RefCell<HttpsPolicy>>,
    /// Questions waiting for an answer, each with its own number.
    pub prompts: VecDeque<(usize, Prompt)>,
    /// What the engine calls the last failure.
    pub error_name: String,
    /// How many dialogs the page has opened, and whether it may open no more.
    pub dialogs: usize,
    pub quiet: bool,
    pub decisions: HashMap<(String, &'static str), bool>,
    pub find: Option<ICoreWebView2Find>,
    pub tools: Option<Tools>,
    /// How wide its developer tools make the page.
    pub page_width: Option<i32>,
}

impl Tab {
    pub fn new(id: TabId, url: Option<Url>, policy: HttpsPolicy) -> Self {
        Self {
            id, view: if url.is_some() { View::Web } else { View::Start }, controller: None, core: None, creating: false,
            opener: None, from_page: false, opened_by: None, typed: None, closes_when_answered: false, pending: url, committed: None, error_page: false, connection: None, policy: Rc::new(RefCell::new(policy)), title: String::new(),
            site_icon: None, pinned: false, group: None, heard: false, media: None, playing: false, muted: false, hushed: false, cookies: None, stale: false, loading: false, readable: false, article: None, looked_at: 0, hidden: None, asleep: false, can_go: None, put_away: None, upgrade: None,
            prompts: VecDeque::new(), error_name: String::new(), dialogs: 0, quiet: false, decisions: HashMap::new(), find: None, tools: None, page_width: None,
        }
    }

    /// Opens an address the person asked for.
    pub fn navigate(&mut self, url: Url) {
        self.closes_when_answered = false;
        // The engine still has its own page about what went wrong, which nobody should see on the way to the next.
        self.view = if matches!(self.view, View::Failed { .. }) { View::Failed { why: "", http: 0 } } else { View::Web };
        self.set_upgrade(None);
        self.load(&url);
        self.pending = Some(url);
    }

    /// Closes the page and keeps the tab. What the page used is free again.
    pub fn put_away(&mut self) {
        let Some(place) = self.can_go.take() else { return };
        let Some(controller) = self.controller.take() else { return };
        unsafe {
            let _ = controller.Close();
        }
        (self.core, self.find, self.hushed) = (None, None, false);
        self.pending = self.committed.clone();
        self.put_away = Some(place);
    }

    pub fn load(&self, url: &Url) {
        guard::asked(self.id, url);
        if let Some(core) = &self.core {
            unsafe {
                let _ = core.Navigate(&HSTRING::from(url.as_str()));
            }
        }
    }

    /// The current attempt is over, one way or another.
    pub fn settle(&mut self) {
        self.loading = false;
        self.pending = None;
        self.set_upgrade(None);
        self.policy.borrow_mut().settle();
    }

    /// Re-reads what the engine is showing.
    /// The picture of the site that is showing, never one left over from another site.
    pub fn icon(&self) -> Option<&str> {
        let host = self.committed.as_ref()?.host_str()?;
        self.site_icon.as_ref().filter(|(site, _)| site == host).map(|(_, icon)| icon.as_str())
    }

    pub fn sync(&mut self) {
        let Some(core) = &self.core else { return };
        let now = Url::parse(&text(|v| unsafe { core.Source(v) })).ok().filter(|u| u.scheme() != "about");
        // What was found about one site must never be shown for the next.
        if now.as_ref().map(Url::origin) != self.committed.as_ref().map(Url::origin) {
            self.connection = None;
        }
        self.committed = now;
        if self.committed.is_some() {
            self.pending = None;
        }
        self.title = text(|v| unsafe { core.DocumentTitle(v) });
        if let Ok(sound) = core.cast::<ICoreWebView2_8>() {
            self.playing = flag(|v| unsafe { sound.IsDocumentPlayingAudio(v) });
            self.heard |= self.playing;
            self.muted = flag(|v| unsafe { sound.IsMuted(v) });
        }
    }

    /// Takes the sound away, or gives it back if it was Dust that took it. What the person muted stays muted.
    pub fn hush(&mut self, silent: bool) {
        if silent == self.hushed || silent && self.muted {
            return;
        }
        let Some(sound) = self.core.as_ref().and_then(|c| c.cast::<ICoreWebView2_8>().ok()) else { return };
        if unsafe { sound.SetIsMuted(silent) }.is_ok() {
            (self.hushed, self.muted) = (silent, silent);
        }
    }

    /// Whether news from the engine is still about the page before this attempt.
    pub fn is_old_news(&self, id: u64) -> bool {
        self.upgrade.as_ref().is_some_and(|u| u.started != Some(id))
    }

    pub fn set_upgrade(&mut self, upgrade: Option<Upgrade>) {
        unsafe {
            // A guess gets no time limit: a slow secure site must not end in a warning.
            if upgrade.as_ref().is_some_and(|u| !u.guessed) {
                SetTimer(Some(dispatcher()), self.id, 10_000, None);
            } else if self.upgrade.is_some() {
                let _ = KillTimer(Some(dispatcher()), self.id);
            }
        }
        self.upgrade = upgrade;
    }

    /// Nothing covers the page, except for what Dust says about its failure.
    pub fn is_page(&self) -> bool {
        matches!(self.view, View::Web | View::Failed { .. })
    }

    pub fn is_web(&self) -> bool {
        self.view == View::Web
    }

    /// The address to show for this tab.
    pub fn url(&self) -> Option<&Url> {
        match &self.view {
            View::Insecure { url, .. } => Some(url),
            View::Failed { why: "", .. } => self.asked_for().or(self.committed.as_ref()),
            View::Web | View::Crashed | View::Reader | View::Enough | View::Failed { .. } => self.committed.as_ref().or(self.asked_for()),
            _ => None,
        }
    }

    fn asked_for(&self) -> Option<&Url> {
        self.pending.as_ref().filter(|_| !self.from_page)
    }

    /// The page to remember for this tab, whatever is covering it now.
    pub fn page(&self) -> Option<&Url> {
        self.committed.as_ref().or(self.asked_for()).filter(|u| matches!(u.scheme(), "http" | "https"))
    }

    pub fn label(&self) -> String {
        match &self.view {
            View::Start => tr("New tab"),
            View::History => tr("History"),
            View::Favorites => tr("Bookmarks"),
            View::Extensions => tr("Extensions"),
            View::Profiles => tr("Profiles"),
            View::Passwords => tr("Passwords"),
            View::Time => tr("Screen time"),
            View::Downloads => tr("Downloads"),
            View::Settings => tr("Settings"),
            View::Shortcuts => tr("Keyboard shortcuts"),
            View::Insecure { url, .. } => display_host(url),
            View::Failed { .. } => self.url().map(display_host).unwrap_or_else(|| tr("New tab")),
            View::Web | View::Crashed | View::Reader | View::Enough if !self.title.is_empty() => self.title.clone(),
            View::Web | View::Crashed | View::Reader | View::Enough => self.url().map(display_host).unwrap_or_else(|| if self.from_page { "about:blank".into() } else { tr("New tab") }),
        }
    }

    pub fn view_name(&self) -> &'static str {
        match self.view {
            View::Web => "web",
            View::Start => "start",
            View::Insecure { .. } => "insecure",
            View::Crashed => "crashed",
            View::Failed { .. } => "failed",
            View::History => "history",
            View::Favorites => "favorites",
            View::Downloads => "downloads",
            View::Settings => "settings",
            View::Shortcuts => "shortcuts",
            View::Reader => "reader",
            View::Extensions => "extensions",
            View::Profiles => "profiles",
            View::Passwords => "passwords",
            View::Time => "time",
            View::Enough => "enough",
        }
    }

    pub fn can_back(&self) -> bool {
        self.core.as_ref().is_some_and(|c| flag(|v| unsafe { c.CanGoBack(v) }))
    }

    pub fn can_forward(&self) -> bool {
        self.core.as_ref().is_some_and(|c| flag(|v| unsafe { c.CanGoForward(v) }))
    }

    pub fn wants_fullscreen(&self) -> bool {
        self.is_web() && self.core.as_ref().is_some_and(|c| flag(|v| unsafe { c.ContainsFullScreenElement(v) }))
    }
}
