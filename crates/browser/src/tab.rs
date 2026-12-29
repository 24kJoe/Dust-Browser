use crate::{app::Typed, engine::{self, flag, text}, events::*, guard, tools::Tools};
use browser_core::{Url, address::display_host, connection::Connection, https_policy::HttpsPolicy, media::Media, reader::Article, site_rules::CookieSite, trail::Trail, words::tr};
use std::{cell::RefCell, collections::{HashMap, VecDeque}, rc::Rc, time::Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
use windows::core::Interface;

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
    Source,
    Extensions,
    Profiles,
    Passwords,
    /// Screen time and focus.
    Time,
    /// The site has had its time for today.
    Enough,
}

impl View {
    pub fn is_own(&self) -> bool {
        matches!(self, Self::History | Self::Favorites | Self::Downloads | Self::Settings | Self::Shortcuts | Self::Extensions | Self::Profiles | Self::Passwords | Self::Time | Self::Source)
    }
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
    /// Whether the person wants to hear of what is new on this site. Asked by Dust itself.
    News { site: String },
}

pub struct Tab {
    pub source: Option<(String, String)>,
    pub login_name: Option<(String, String, Instant)>,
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
    /// The tab in front when this one was opened for a page of Dust's own. Leaving that page goes back there.
    pub came_from: Option<TabId>,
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
    /// The sites that had cookies on the page when somebody last looked.
    pub cookies: Option<Vec<CookieSite>>,
    /// What the site may do was changed after its page had loaded.
    pub stale: bool,
    /// The site whose size the page has.
    pub zoomed: Option<String>,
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
    pub can_go: Option<Place>,
    /// The page was closed to save memory. It is loaded again, to this place, when the tab is opened.
    pub put_away: Option<Place>,
    /// How much memory that freed, in bytes, as far as it is known.
    pub freed: u64,
    /// The steps back and forward that the engine forgot when the page was closed.
    pub trail: Trail,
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
    /// What its title said about messages that wait, and whether the site tells them by itself.
    pub news: browser_core::news::News,
    pub tells: bool,
    pub find: Option<ICoreWebView2Find>,
    pub tools: Option<Tools>,
    /// How wide its developer tools make the page.
    pub page_width: Option<i32>,
}

impl Tab {
    /// Restores internal pages without starting a website controller for them.
    pub fn restore(id: TabId, url: Url, policy: HttpsPolicy) -> Self {
        let own = (url.as_str() == browser_core::stores::HOME).then_some("home")
            .or_else(|| browser_core::address::own_page(url.as_str()).map(|(p,_)| p));
        let Some(page) = own else { return Self::new(id, Some(url), policy) };
        let mut tab = Self::new(id, None, policy);
        tab.view = match page {
            "settings" => View::Settings, "history" => View::History, "bookmarks" => View::Favorites,
            "downloads" => View::Downloads, "extensions" => View::Extensions, "profiles" => View::Profiles,
            "passwords" => View::Passwords, "time" => View::Time, "shortcuts" => View::Shortcuts, _ => View::Start,
        };
        tab
    }
    pub fn new(id: TabId, url: Option<Url>, policy: HttpsPolicy) -> Self {
        Self {
            source: None,
            login_name: None,
            id, view: if url.is_some() { View::Web } else { View::Start }, controller: None, core: None, creating: false,
            opener: None, from_page: false, opened_by: None, came_from: None, typed: None, closes_when_answered: false, pending: url, committed: None, error_page: false, connection: None, policy: Rc::new(RefCell::new(policy)), title: String::new(),
            site_icon: None, pinned: false, group: None, heard: false, media: None, playing: false, muted: false, hushed: false, cookies: None, stale: false, zoomed: None, loading: false, readable: false, article: None, looked_at: 0, hidden: None, asleep: false, can_go: None, freed: 0, trail: Trail::default(), put_away: None, upgrade: None,
            prompts: VecDeque::new(), error_name: String::new(), dialogs: 0, quiet: false, decisions: HashMap::new(), news: Default::default(), tells: false, find: None, tools: None, page_width: None,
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

    /// Whether the page sleeps and could be loaded again as it is: nothing typed, and no other page that talks to it. Its way back is kept.
    pub fn loses_nothing(&self) -> bool {
        self.asleep && self.can_go.is_some() && self.is_web() && !self.heard && !self.muted && !self.from_page && !self.error_page && self.tools.is_none() && self.prompts.is_empty()
            && self.committed.as_ref().is_some_and(|u| matches!(u.scheme(), "http" | "https"))
    }

    /// Closes the page and keeps the tab. What the page used is free again.
    pub fn put_away(&mut self, weights: &Weights) {
        let Some(place) = self.can_go.take() else { return };
        let Some(controller) = self.controller.take() else { return };
        self.freed = self.core.as_ref().and_then(engine::frame_of).and_then(|f| weights.pages.get(&f)).copied().unwrap_or(0);
        self.trail.join(place.trail.clone());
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
            guard::open(core, self.id, url);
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
        if self.steps(true) {
            self.trail.went_on();
        }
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

    /// One of the pages that are Dust's own and have an address of their own.
    pub fn is_own(&self) -> bool {
        self.view.is_own()
    }

    pub fn is_web(&self) -> bool {
        self.view == View::Web
    }

    /// The address to show for this tab.
    pub fn url(&self) -> Option<&Url> {
        match &self.view {
            View::Source => self.pending.as_ref(),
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
            View::Source => tr("Page source"),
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
            View::Source => "source",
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

    /// Whether the engine itself knows a step in this direction.
    fn steps(&self, back: bool) -> bool {
        self.core.as_ref().is_some_and(|c| flag(|v| unsafe { if back { c.CanGoBack(v) } else { c.CanGoForward(v) } }))
    }

    pub fn can_back(&self) -> bool {
        self.steps(true) || self.trail.has(true)
    }

    pub fn can_forward(&self) -> bool {
        self.steps(false) || self.trail.has(false)
    }

    /// One step back or forward, also over a time when the page was closed to save memory.
    pub fn step(&mut self, back: bool) {
        let Some(core) = self.core.clone() else { return };
        if self.steps(back) {
            let _ = unsafe { if back { core.GoBack() } else { core.GoForward() } };
        } else if let Some(here) = self.committed.clone() && let Some(to) = self.trail.step(back, here.as_str()) && let Ok(to) = Url::parse(&to) {
            guard::asked(self.id, &to);
            engine::open_instead(&core, &to);
        }
    }

    pub fn set_zoom(&self, percent: u32) {
        if let Some(controller) = &self.controller {
            let _ = unsafe { controller.SetZoomFactor(f64::from(percent) / 100.0) };
        }
    }

    pub fn wants_fullscreen(&self) -> bool {
        self.is_web() && self.core.as_ref().is_some_and(|c| flag(|v| unsafe { c.ContainsFullScreenElement(v) }))
    }
}
