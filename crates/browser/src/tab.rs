use crate::{engine::{flag, text}, events::*};
use browser_core::{Url, address::display_host};
use std::collections::{HashMap, VecDeque};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
use windows::core::HSTRING;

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
    /// Asked for, but not showing yet.
    pub pending: Option<Url>,
    /// The page that is really showing.
    pub committed: Option<Url>,
    pub title: String,
    pub loading: bool,
    /// The original http address while its https version is being tried.
    pub upgrade: Option<Url>,
    pub prompts: VecDeque<Prompt>,
    pub decisions: HashMap<(String, &'static str), bool>,
    pub find: Option<ICoreWebView2Find>,
}

impl Tab {
    pub fn new(id: TabId, url: Option<Url>) -> Self {
        Self {
            id, view: if url.is_some() { View::Web } else { View::Start }, controller: None, core: None, creating: false,
            opener: None, pending: url, committed: None, title: String::new(), loading: false, upgrade: None,
            prompts: VecDeque::new(), decisions: HashMap::new(), find: None,
        }
    }

    pub fn navigate(&mut self, url: Url) {
        self.view = View::Web;
        self.set_upgrade(None);
        if let Some(core) = &self.core {
            unsafe {
                let _ = core.Navigate(&HSTRING::from(url.as_str()));
            }
        }
        self.pending = Some(url);
    }

    /// Re-reads what the engine is showing.
    pub fn sync(&mut self) {
        let Some(core) = &self.core else { return };
        self.committed = Url::parse(&text(|v| unsafe { core.Source(v) })).ok().filter(|u| u.scheme() != "about");
        if self.committed.is_some() {
            self.pending = None;
        }
        self.title = text(|v| unsafe { core.DocumentTitle(v) });
    }

    pub fn set_upgrade(&mut self, original: Option<Url>) {
        unsafe {
            if original.is_some() {
                SetTimer(Some(dispatcher()), self.id, 10_000, None);
            } else if self.upgrade.is_some() {
                let _ = KillTimer(Some(dispatcher()), self.id);
            }
        }
        self.upgrade = original;
    }

    pub fn is_web(&self) -> bool {
        self.view == View::Web
    }

    /// The address to show for this tab.
    pub fn url(&self) -> Option<&Url> {
        match &self.view {
            View::Insecure { url, .. } => Some(url),
            View::Web | View::Crashed => self.committed.as_ref().or(self.pending.as_ref()),
            _ => None,
        }
    }

    /// The page to remember for this tab, whatever is covering it now.
    pub fn page(&self) -> Option<&Url> {
        self.committed.as_ref().or(self.pending.as_ref()).filter(|u| matches!(u.scheme(), "http" | "https"))
    }

    pub fn label(&self) -> String {
        match &self.view {
            View::Start => "Start page".into(),
            View::History => "History".into(),
            View::Favorites => "Favorites".into(),
            View::Downloads => "Downloads".into(),
            View::Settings => "Settings".into(),
            View::Insecure { url, .. } => display_host(url),
            View::Web | View::Crashed if !self.title.is_empty() => self.title.clone(),
            View::Web | View::Crashed => self.url().map(display_host).unwrap_or_else(|| "New tab".into()),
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
