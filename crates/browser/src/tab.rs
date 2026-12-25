use crate::{engine::{flag, text}, events::*};
use browser_core::{Url, address::display_host, https_policy::HttpsPolicy};
use std::{cell::RefCell, collections::{HashMap, VecDeque}, rc::Rc};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
use windows::core::{HSTRING, Interface};

#[derive(PartialEq)]
pub enum View {
    Web,
    Start,
    /// `after_error` means the failed attempt replaced the previous page.
    Insecure { url: Url, after_error: bool },
    Crashed,
    History,
    Favorites,
    Downloads,
    Settings,
    Shortcuts,
}

/// An https attempt that can fall back to asking about http.
pub struct Upgrade {
    pub original: Url,
    /// The address was typed without a scheme, so https was our guess.
    pub guessed: bool,
}

pub enum Prompt {
    Permission(PermissionRequest),
    Popup { from: String, url: Url },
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
    /// The page asked to close while a download still needs an answer here.
    pub closes_when_answered: bool,
    /// Asked for, but not showing yet.
    pub pending: Option<Url>,
    /// The page that is really showing.
    pub committed: Option<Url>,
    pub error_page: bool,
    pub title: String,
    /// The site's small picture, as a data address.
    pub icon: Option<String>,
    pub pinned: bool,
    pub playing: bool,
    pub muted: bool,
    pub loading: bool,
    pub upgrade: Option<Upgrade>,
    pub policy: Rc<RefCell<HttpsPolicy>>,
    /// Questions waiting for an answer, each with its own number.
    pub prompts: VecDeque<(usize, Prompt)>,
    pub decisions: HashMap<(String, &'static str), bool>,
    pub find: Option<ICoreWebView2Find>,
}

impl Tab {
    pub fn new(id: TabId, url: Option<Url>, policy: HttpsPolicy) -> Self {
        Self {
            id, view: if url.is_some() { View::Web } else { View::Start }, controller: None, core: None, creating: false,
            opener: None, from_page: false, closes_when_answered: false, pending: url, committed: None, error_page: false, policy: Rc::new(RefCell::new(policy)), title: String::new(),
            icon: None, pinned: false, playing: false, muted: false, loading: false, upgrade: None,
            prompts: VecDeque::new(), decisions: HashMap::new(), find: None,
        }
    }

    /// Opens an address the person asked for.
    pub fn navigate(&mut self, url: Url) {
        self.closes_when_answered = false;
        self.view = View::Web;
        self.set_upgrade(None);
        self.load(&url);
        self.pending = Some(url);
    }

    pub fn load(&self, url: &Url) {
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
    pub fn sync(&mut self) {
        let Some(core) = &self.core else { return };
        self.committed = Url::parse(&text(|v| unsafe { core.Source(v) })).ok().filter(|u| u.scheme() != "about");
        if self.committed.is_some() {
            self.pending = None;
        }
        self.title = text(|v| unsafe { core.DocumentTitle(v) });
        if let Ok(sound) = core.cast::<ICoreWebView2_8>() {
            self.playing = flag(|v| unsafe { sound.IsDocumentPlayingAudio(v) });
            self.muted = flag(|v| unsafe { sound.IsMuted(v) });
        }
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

    pub fn is_web(&self) -> bool {
        self.view == View::Web
    }

    /// The address to show for this tab.
    pub fn url(&self) -> Option<&Url> {
        match &self.view {
            View::Insecure { url, .. } => Some(url),
            View::Web | View::Crashed => self.committed.as_ref().or(self.asked_for()),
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
            View::Start => "New tab".into(),
            View::History => "History".into(),
            View::Favorites => "Favorites".into(),
            View::Downloads => "Downloads".into(),
            View::Settings => "Settings".into(),
            View::Shortcuts => "Keyboard shortcuts".into(),
            View::Insecure { url, .. } => display_host(url),
            View::Web | View::Crashed if !self.title.is_empty() => self.title.clone(),
            View::Web | View::Crashed => self.url().map(display_host).unwrap_or_else(|| if self.from_page { "about:blank".into() } else { "New tab".into() }),
        }
    }

    pub fn view_name(&self) -> &'static str {
        match self.view {
            View::Web => "web",
            View::Start => "start",
            View::Insecure { .. } => "insecure",
            View::Crashed => "crashed",
            View::History => "history",
            View::Favorites => "favorites",
            View::Downloads => "downloads",
            View::Settings => "settings",
            View::Shortcuts => "shortcuts",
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
