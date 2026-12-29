//! A small stand-in for Dust's own logic, until the Mac runs the same as Windows does. It knows neither the engine nor the Mac:
//! what happens goes in, and what has to be done comes out as actions.

use crate::files::HOST;
use browser_core::{
    address::{self, display_host},
    https_policy::{HttpsAction, HttpsPolicy},
    look::{Look, Palette, palette},
    stores::DEFAULT_SEARCH,
    words::tr,
};
use dust_view::{PageEvent, PageId, Place};
use serde_json::{Value, json};
use url::Url;

pub type TabId = PageId;

/// How much of the window's frame is around a page, see `#middle` in ui.css.
const GAP: f64 = 8.0;
/// No website needs a longer name in the row of tabs.
const TITLE_LIMIT: usize = 300;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Makes the page of a tab, which has none yet, and opens this address in it.
    Create { tab: TabId, url: String },
    Load { tab: TabId, url: String },
    Back(TabId),
    Forward(TabId),
    Reload(TabId),
    Stop(TabId),
    /// The tab is gone, and its page with it.
    Remove(TabId),
    /// This page lies over the interface now. Without one, the interface is all there is.
    Show(Option<TabId>),
    /// The place for the page has changed.
    Place,
    /// Something for the interface.
    Send(String),
    /// Something for the page of the menu.
    SendMenu(String),
    /// The menu has measured itself. Its right upper corner goes to this point; all in pixels of the screen.
    PlaceMenu { right: i32, top: i32, width: i32, height: i32 },
    CloseMenu,
    /// The keyboard goes to the page, or to the interface.
    FocusPage(TabId),
    FocusInterface,
    /// The whole window takes the screen, or no longer.
    Fullscreen(bool),
    CloseWindow,
}

#[derive(Debug, Clone, PartialEq)]
enum View {
    Start,
    Web,
    Insecure(Url),
    Failed { why: &'static str, name: String },
    Crashed,
}

impl View {
    fn name(&self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Web => "web",
            Self::Insecure(_) => "insecure",
            Self::Failed { .. } => "failed",
            Self::Crashed => "crashed",
        }
    }
}

struct Tab {
    id: TabId,
    view: View,
    /// Whether the engine has a page for it.
    made: bool,
    url: Option<Url>,
    title: String,
    loading: bool,
    back: bool,
    forward: bool,
    secure: Option<bool>,
    policy: HttpsPolicy,
    /// The http address of what is tried over https now, when https was only our idea.
    fallback: Option<Url>,
    /// A person typed this name without saying how to reach it.
    guessed: bool,
}

impl Tab {
    fn label(&self) -> String {
        match &self.view {
            View::Start => tr("New tab"),
            View::Web if !self.title.is_empty() => self.title.clone(),
            _ => self.url.as_ref().map_or_else(|| tr("New tab"), display_host),
        }
    }

    fn security(&self) -> &'static str {
        match (&self.view, &self.url) {
            (View::Start, _) | (_, None) => "none",
            (_, Some(url)) if url.scheme() == "http" => if address::is_local(url) { "local" } else { "insecure" },
            // The lock is only for a page that has really loaded and that the engine itself found secure.
            (View::Web, Some(_)) => match self.secure { Some(true) => "secure", Some(false) => "insecure", None => "none" },
            _ => "none",
        }
    }
}

pub struct Model {
    tabs: Vec<Tab>,
    active: TabId,
    last: TabId,
    dark: bool,
    look: Look,
    colors: Palette,
    /// The interface has loaded and listens.
    ready: bool,
    /// How high the toolbar is, in pixels.
    chrome: f64,
    /// The tab whose page has the whole screen.
    fullscreen: Option<TabId>,
    sent: String,
    shown: Option<TabId>,
    /// The sites that a person chose to open without a secure connection. All tabs share them.
    allowed: HttpsPolicy,
    menu_ready: bool,
    turn: usize,
    /// Where the open menu hangs.
    menu: Option<(i32, i32)>,
}

/// What one line of the menu does.
const MENU: [(&str, &str, &str, &str); 4] = [("new_tab", "tab", "New tab", "\u{2318}T"), ("reload", "reload", "Reload", "\u{2318}R"), ("home", "home", "Homepage", ""), ("close_tab", "close", "Close tab", "\u{2318}W")];

impl Model {
    pub fn new(dark: bool) -> Self {
        // What this stage can't do has no button.
        let look = Look { buttons: Vec::new(), bookmarks_bar: false, people_row: false, screen_time: false, ..Look::default() };
        let colors = palette(&look.style, dark);
        let mut model = Self {
            tabs: Vec::new(), active: 0, last: 0, dark, look, colors, ready: false, chrome: 0.0, fullscreen: None, sent: String::new(), shown: None,
            allowed: HttpsPolicy::default(), menu_ready: false, turn: 0, menu: None,
        };
        model.add_tab();
        model
    }

    /// Something from Dust's own page in the window.
    pub fn heard(&mut self, message: &str) -> Vec<Action> {
        let Ok(message) = serde_json::from_str::<Value>(message) else { return Vec::new() };
        let mut todo = Vec::new();
        let text = |name: &str| message[name].as_str().unwrap_or_default().to_owned();
        let id = message["id"].as_u64().and_then(|id| TabId::try_from(id).ok());
        match message["cmd"].as_str().unwrap_or_default() {
            "ready" => {
                // Also after its page was loaded again, when it knows nothing any more.
                self.ready = true;
                self.sent.clear();
            }
            "chrome_height" => {
                let chrome = message["height"].as_f64().filter(|n| (0.0..=20000.0).contains(n)).unwrap_or_default();
                if self.chrome != chrome {
                    self.chrome = chrome;
                    todo.push(Action::Place);
                }
            }
            "new_tab" => self.open_start(&mut todo),
            "go" => {
                if message["new_tab"] == true {
                    self.add_tab();
                }
                self.go(&text("text"), &mut todo);
            }
            "open" => {
                if let Some(url) = web_address(&text("url")) {
                    self.navigate(url, None, &mut todo);
                }
            }
            "select_tab" => if let Some(id) = id { self.select(id, &mut todo) },
            "close_tab" => if let Some(id) = id { self.close(id, &mut todo) },
            "move_tab" => if let (Some(id), Some(to)) = (id, message["to"].as_u64()) { self.move_tab(id, to as usize) },
            "back" => self.step(true, &mut todo),
            "forward" => self.step(false, &mut todo),
            "reload" => self.reload(&mut todo),
            "stop" => if self.tab().made { todo.push(Action::Stop(self.active)) },
            "insecure_back" => self.leave_warning(&mut todo),
            "insecure_continue" => {
                if let View::Insecure(url) = &self.tab().view
                    && url.as_str() == text("url")
                {
                    let url = url.clone();
                    self.allowed.allow_insecure(url.host_str().unwrap_or_default());
                    self.navigate(url, None, &mut todo);
                }
            }
            "focus_page" => if self.tab().view == View::Web { todo.push(Action::FocusPage(self.active)) },
            "shortcut" => return self.shortcut(&text("name")),
            "menu" => {
                let at = |name: &str| message[name].as_i64().and_then(|n| i32::try_from(n).ok());
                if let (Some(right), Some(top)) = (at("x"), at("y")) {
                    self.open_menu(right, top, &mut todo);
                }
            }
            _ => {}
        }
        self.finish(todo)
    }

    /// Something from the page of the menu.
    pub fn menu_heard(&mut self, message: &str) -> Vec<Action> {
        let Ok(message) = serde_json::from_str::<Value>(message) else { return Vec::new() };
        let number = |name: &str| message[name].as_i64().unwrap_or(-1);
        let current = number("turn") == self.turn as i64;
        match message["cmd"].as_str().unwrap_or_default() {
            "ready" => self.menu_ready = true,
            "size" if current => {
                if let Some((right, top)) = self.menu {
                    let size = |name: &str| number(name).clamp(1, 4000) as i32;
                    return vec![Action::PlaceMenu { right, top, width: size("width"), height: size("height") }];
                }
            }
            "choose" if current && self.menu.is_some() => {
                let chosen = usize::try_from(number("id")).ok().and_then(|id| MENU.get(id));
                let mut todo = self.close_menu();
                if let Some((name, ..)) = chosen {
                    todo.extend(self.shortcut(name));
                }
                return todo;
            }
            "close" => return self.close_menu(),
            _ => {}
        }
        Vec::new()
    }

    /// The menu lost the keyboard, or was closed from outside.
    pub fn close_menu(&mut self) -> Vec<Action> {
        if self.menu.take().is_none() {
            return Vec::new();
        }
        self.turn += 1;
        vec![Action::CloseMenu, Action::SendMenu(json!({ "type": "clear" }).to_string())]
    }

    /// A key or a line of a menu.
    pub fn shortcut(&mut self, name: &str) -> Vec<Action> {
        let mut todo = Vec::new();
        match name {
            "new_tab" => self.open_start(&mut todo),
            "close_tab" => self.close(self.active, &mut todo),
            "reload" => self.reload(&mut todo),
            "back" => self.step(true, &mut todo),
            "forward" => self.step(false, &mut todo),
            "home" => {
                if self.tab().loading {
                    todo.push(Action::Stop(self.active));
                }
                let tab = self.tab_mut();
                (tab.view, tab.fallback) = (View::Start, None);
            }
            "address" => {
                todo.push(Action::FocusInterface);
                todo.push(Action::Send(json!({ "type": "focus", "id": "address" }).to_string()));
            }
            "next_tab" | "previous_tab" => {
                let (at, count) = (self.at(self.active).unwrap_or(0), self.tabs.len());
                let to = if name == "next_tab" { at + 1 } else { at + count - 1 } % count;
                self.select(self.tabs[to].id, &mut todo);
            }
            _ => {}
        }
        self.finish(todo)
    }

    /// Something happened in the page of a tab.
    pub fn page(&mut self, id: TabId, event: PageEvent) -> Vec<Action> {
        let mut todo = Vec::new();
        // The page of a tab that was closed may still have something to say.
        let Some(at) = self.at(id) else { return todo };
        let tab = &mut self.tabs[at];
        match event {
            PageEvent::Address(url) => {
                if let Some(url) = web_address(&url) {
                    if tab.url.as_ref().map(Url::origin) != Some(url.origin()) {
                        (tab.title, tab.secure) = (String::new(), None);
                    }
                    tab.url = Some(url);
                }
            }
            PageEvent::Title(title) => tab.title = title.chars().take(TITLE_LIMIT).collect(),
            PageEvent::Loading { on, back, forward } => {
                (tab.loading, tab.back, tab.forward) = (on, back, forward);
                if on && matches!(tab.view, View::Failed { .. } | View::Crashed) {
                    tab.view = View::Web;
                }
            }
            PageEvent::Loaded { secure } => {
                tab.secure = Some(secure);
                tab.fallback = None;
                tab.policy.settle();
            }
            PageEvent::Failed { name, url } => {
                // A download, or an attempt that was stopped, leaves the page that was there.
                if name == "ERR_ABORTED" || !matches!(tab.view, View::Web) {
                    return todo;
                }
                tab.loading = false;
                let why = why(&name);
                // Without a connection at all, or for a name that doesn't exist, a plain one would be no better.
                // And a bad certificate on a name typed without a scheme keeps its stronger warning.
                let plain = tab.fallback.take().filter(|_| !matches!(why, "name" | "offline") && !(tab.guessed && why == "certificate"));
                if let Some(plain) = plain {
                    tab.policy.upgrade_failed(plain.host_str().unwrap_or_default());
                    tab.view = View::Insecure(plain);
                } else {
                    tab.url = web_address(&url).or(tab.url.take());
                    tab.policy.settle();
                    tab.view = View::Failed { why, name };
                }
            }
            PageEvent::Crashed => {
                (tab.loading, tab.view) = (false, View::Crashed);
            }
            PageEvent::Open(url) => {
                if let Some(url) = web_address(&url) {
                    // Beside the tab that it came from.
                    self.insert_tab(at + 1);
                    self.navigate(url, None, &mut todo);
                }
            }
            PageEvent::Fullscreen(on) => {
                if on != (self.fullscreen == Some(id)) && (!on || self.shown == Some(id)) {
                    self.fullscreen = on.then_some(id);
                    todo.extend([Action::Fullscreen(on), Action::Place]);
                }
            }
            PageEvent::Closed => self.close(id, &mut todo),
        }
        self.finish(todo)
    }

    /// Whether a page may go to this address. Every way to another page comes through here, also those that websites choose.
    pub fn may_go(&mut self, id: TabId, url: &str, by_person: bool) -> (bool, Vec<Action>) {
        let Some(at) = self.at(id) else { return (false, Vec::new()) };
        let Ok(url) = Url::parse(url) else { return (false, Vec::new()) };
        // Pages that a site made itself, without an address of their own.
        if matches!(url.scheme(), "about" | "blob") {
            return (true, Vec::new());
        }
        let Some(url) = web_address(url.as_str()) else { return (false, Vec::new()) };
        let allowed = self.allowed.may_send(&url);
        let tab = &mut self.tabs[at];
        match if allowed { HttpsAction::Allow } else { tab.policy.decide(&url, by_person) } {
            HttpsAction::Allow => (true, Vec::new()),
            HttpsAction::Upgrade => {
                let secure = secured(&url);
                (tab.fallback, tab.guessed) = (Some(url), false);
                (false, vec![Action::Load { tab: id, url: secure.into() }])
            }
            HttpsAction::Warn => {
                (tab.view, tab.loading, tab.fallback) = (View::Insecure(url), false, None);
                (false, self.finish(Vec::new()))
            }
        }
    }

    pub fn set_dark(&mut self, dark: bool) -> Vec<Action> {
        self.dark = dark;
        self.colors = palette(&self.look.style, dark);
        self.finish(Vec::new())
    }

    /// Where the page goes in a window of this size, all in points. The interface measures in pixels, of which a point has `scale`.
    pub fn place(&self, width: i32, height: i32, scale: f64) -> Place {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let (width, height) = (f64::from(width.max(1)), f64::from(height.max(1)));
        if self.fullscreen.is_some() {
            return Place { x: 0, y: 0, width: width as i32, height: height as i32 };
        }
        let gap = if self.look.style.frame == "float" { GAP } else { 0.0 };
        let top = (self.chrome / scale).min(height - 1.0);
        Place { x: gap as i32, y: top.round() as i32, width: (width - 2.0 * gap).max(1.0).round() as i32, height: (height - top - gap).max(1.0).round() as i32 }
    }

    pub fn title(&self) -> String {
        format!("{} - Dust", self.tab().label())
    }

    /// The page of this menu, for the engine's window that shows it.
    pub fn menu_color(&self) -> &str {
        &self.colors["bar"]
    }

    pub fn page_color(&self) -> &str {
        &self.colors["page"]
    }

    fn at(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn tab(&self) -> &Tab {
        self.tabs.iter().find(|t| t.id == self.active).expect("there is always a tab in front")
    }

    fn tab_mut(&mut self) -> &mut Tab {
        let active = self.active;
        self.tabs.iter_mut().find(|t| t.id == active).expect("there is always a tab in front")
    }

    fn add_tab(&mut self) {
        self.insert_tab(self.tabs.len());
    }

    fn insert_tab(&mut self, at: usize) {
        self.last += 1;
        let policy = self.allowed.for_another_tab();
        self.tabs.insert(at, Tab { id: self.last, view: View::Start, made: false, url: None, title: String::new(), loading: false, back: false, forward: false, secure: None, policy, fallback: None, guessed: false });
        self.active = self.last;
    }

    fn open_start(&mut self, todo: &mut Vec<Action>) {
        self.add_tab();
        todo.push(Action::FocusInterface);
    }

    fn select(&mut self, id: TabId, todo: &mut Vec<Action>) {
        if self.at(id).is_some() {
            self.active = id;
            todo.push(if self.tab().view == View::Web { Action::FocusPage(id) } else { Action::FocusInterface });
        }
    }

    fn move_tab(&mut self, id: TabId, to: usize) {
        if let Some(at) = self.at(id) {
            let tab = self.tabs.remove(at);
            self.tabs.insert(to.min(self.tabs.len()), tab);
        }
    }

    fn close(&mut self, id: TabId, todo: &mut Vec<Action>) {
        let Some(at) = self.at(id) else { return };
        if self.tabs.len() == 1 {
            return todo.push(Action::CloseWindow);
        }
        let tab = self.tabs.remove(at);
        if self.active == id {
            self.active = self.tabs[at.min(self.tabs.len() - 1)].id;
        }
        if tab.made {
            todo.push(Action::Remove(id));
        }
    }

    fn go(&mut self, text: &str, todo: &mut Vec<Action>) {
        if text.trim().is_empty() || address::own_page(text).is_some() {
            return;
        }
        let (url, fallback) = address::resolve_typed(text, DEFAULT_SEARCH);
        self.navigate(url, fallback, todo);
    }

    /// Opens an address that a person chose in the tab in front.
    fn navigate(&mut self, url: Url, guessed: Option<Url>, todo: &mut Vec<Action>) {
        let Some(url) = web_address(url.as_str()) else { return };
        let allowed = self.allowed.may_send(&url);
        let tab = self.tab_mut();
        tab.title.clear();
        tab.secure = None;
        tab.guessed = guessed.is_some();
        let (url, fallback) = match if allowed { HttpsAction::Allow } else { tab.policy.decide(&url, true) } {
            HttpsAction::Allow => (url, guessed),
            HttpsAction::Upgrade => (secured(&url), Some(url)),
            HttpsAction::Warn => {
                (tab.url, tab.view) = (Some(url.clone()), View::Insecure(url));
                return;
            }
        };
        (tab.view, tab.loading, tab.url, tab.fallback) = (View::Web, true, Some(url.clone()), fallback);
        let (id, url) = (tab.id, url.into());
        todo.push(if std::mem::replace(&mut tab.made, true) { Action::Load { tab: id, url } } else { Action::Create { tab: id, url } });
        todo.push(Action::FocusPage(id));
    }

    fn step(&mut self, back: bool, todo: &mut Vec<Action>) {
        let tab = self.tab_mut();
        match (&tab.view, back) {
            (View::Insecure(_), true) => self.leave_warning(todo),
            // The homepage lies over the page that was there before.
            (View::Start, true) if tab.made => tab.view = View::Web,
            (View::Start, _) | (View::Insecure(_), false) => {}
            (_, true) if tab.back => {
                tab.view = View::Web;
                todo.push(Action::Back(tab.id));
            }
            (_, false) if tab.forward => {
                tab.view = View::Web;
                todo.push(Action::Forward(tab.id));
            }
            _ => {}
        }
    }

    fn leave_warning(&mut self, todo: &mut Vec<Action>) {
        let tab = self.tab_mut();
        if !matches!(tab.view, View::Insecure(_)) {
            return;
        }
        if tab.back {
            tab.view = View::Web;
            todo.push(Action::Back(tab.id));
        } else {
            tab.view = View::Start;
        }
    }

    fn reload(&mut self, todo: &mut Vec<Action>) {
        let tab = self.tab_mut();
        match (&tab.view, &tab.url) {
            (View::Web, _) => todo.push(Action::Reload(tab.id)),
            // What failed never became a page that could be loaded again.
            (View::Failed { .. } | View::Crashed, Some(url)) => {
                todo.push(Action::Load { tab: tab.id, url: url.as_str().to_owned() });
                (tab.view, tab.loading) = (View::Web, true);
            }
            _ => {}
        }
    }

    fn open_menu(&mut self, right: i32, top: i32, todo: &mut Vec<Action>) {
        if !self.menu_ready || self.menu.is_some() {
            return todo.extend(self.close_menu());
        }
        self.turn += 1;
        self.menu = Some((right, top));
        let web = self.tab().view == View::Web;
        let lines: Vec<_> = MENU.iter().enumerate().map(|(id, (name, icon, label, keys))| json!({ "id": id, "icon": icon, "label": tr(label), "keys": keys, "disabled": *name == "reload" && !web })).collect();
        todo.push(Action::SendMenu(json!({
            "type": "menu", "turn": self.turn, "space": [4000, 4000], "groups": [lines], "dark": self.dark, "private": false, "colors": self.colors, "corners": self.look.style.corners, "font": self.look.style.font, "light": false, "bare": false,
        }).to_string()));
    }

    /// Tells the interface what has changed, and brings the right page to the front.
    fn finish(&mut self, mut todo: Vec<Action>) -> Vec<Action> {
        let front = (self.ready && (self.chrome > 0.0 || self.fullscreen.is_some()) && self.tab().view == View::Web && self.tab().made).then_some(self.active);
        if self.fullscreen.is_some() && self.fullscreen != front {
            // Something else came to the front, which needs the toolbar.
            self.fullscreen = None;
            todo.extend([Action::Fullscreen(false), Action::Place]);
        }
        if front != self.shown {
            self.shown = front;
            // Before the keyboard goes to it.
            let at = todo.iter().position(|a| matches!(a, Action::FocusPage(_) | Action::FocusInterface)).unwrap_or(todo.len());
            todo.insert(at, Action::Show(front));
        }
        if self.ready {
            let state = self.state().to_string();
            if state != self.sent {
                todo.push(Action::Send(state.clone()));
                self.sent = state;
            }
        }
        todo
    }

    /// The same description that `send_state` in the Windows app's `app.rs` gives, with everything empty that this stage doesn't have.
    fn state(&self) -> Value {
        let t = self.tab();
        let url = match &t.view {
            View::Start => None,
            View::Insecure(url) => Some(url),
            _ => t.url.as_ref(),
        };
        let security = t.security();
        let search = url.filter(|_| t.view == View::Web && security == "secure").and_then(|u| address::search_words(u, DEFAULT_SEARCH)).map(|words| json!({ "engine": "Google", "words": words }));
        let profile = json!({ "id": "default", "name": "Dust", "color": "blue" });
        json!({
            "type": "state", "welcome": false, "private": false, "dark": self.dark, "maximized": false, "fullscreen": self.fullscreen.is_some(), "active": self.active, "view": t.view.name(),
            "focus": null, "enough": null, "panel": null, "colors": self.colors, "look": self.look, "groups": [], "saved": [], "profile": profile, "profiles": [profile], "row": ["default"], "alone": false,
            "light": false, "bare": false, "paced": false, "start": "default",
            "failed": match &t.view { View::Failed { why, name } => Some(json!({ "why": why, "http": 0, "name": name })), _ => None },
            "tools": null, "split": null, "store": null, "updating": null, "playing": false, "extensions": [], "log": [],
            "tabs": self.tabs.iter().map(|t| json!({ "id": t.id, "title": t.label(), "view": t.view.name(), "loading": t.loading, "asleep": false, "pinned": false, "split": false, "group": null, "asks": false, "playing": false, "muted": false,
                "web": t.view == View::Web, "private": false })).collect::<Vec<_>>(),
            "address": url.map_or("", Url::as_str), "host": url.map(display_host).unwrap_or_default(), "search": search, "security": security, "loading": t.loading,
            "can_back": match &t.view { View::Start => t.made, View::Insecure(_) => true, _ => t.back }, "can_forward": t.forward && !matches!(t.view, View::Start | View::Insecure(_)),
            "prompt": null, "find": null, "notice": null, "readable": false, "favorites": [], "favorites_mark": 0, "blocked": null, "trap": null, "favorite": false, "can_favorite": false,
            "update": { "ask": "", "there": null, "done": null, "bring": false, "about": null }, "downloads": [],
            "settings": { "engines": ["Google"], "engine": "Google", "used": "Google", "theme": "System", "language": "en", "frequent": false, "count_time": false, "assistant": { "on": false }, "account": {}, "swatches": [], "buttons": [], "tunes": [],
                "version": env!("CARGO_PKG_VERSION"), "engine_version": "" },
        })
    }
}

/// An address of a website. Dust's own pages are none.
fn web_address(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let host = url.host_str()?.trim_end_matches('.');
    (!host.is_empty() && host != HOST && !host.ends_with(".invalid")).then_some(url)
}

fn secured(url: &Url) -> Url {
    let mut secure = url.clone();
    let _ = secure.set_scheme("https");
    secure
}

/// What the interface calls this failure, see `error_named` in the Windows app's `frame.rs`.
fn why(name: &str) -> &'static str {
    match name {
        "ERR_CONNECTION_REFUSED" | "ERR_ADDRESS_UNREACHABLE" | "ERR_CONNECTION_FAILED" => "refused",
        "ERR_CONNECTION_RESET" | "ERR_CONNECTION_CLOSED" | "ERR_CONNECTION_ABORTED" => "broken",
        "ERR_TOO_MANY_REDIRECTS" => "circle",
        "ERR_INTERNET_DISCONNECTED" | "ERR_NETWORK_CHANGED" => "offline",
        "ERR_TIMED_OUT" | "ERR_CONNECTION_TIMED_OUT" => "slow",
        "ERR_EMPTY_RESPONSE" | "ERR_INVALID_HTTP_RESPONSE" => "answer",
        n if n.starts_with("ERR_CERT") || n.starts_with("ERR_SSL") => "certificate",
        n if n.starts_with("ERR_NAME") || n.starts_with("ERR_DNS") || n.starts_with("DNS_") => "name",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window whose interface has loaded and measured itself.
    fn window() -> Model {
        let mut m = Model::new(false);
        m.heard(r#"{"cmd":"ready"}"#);
        m.heard(r#"{"cmd":"chrome_height","height":184,"panel":0,"side":0,"rest":null}"#);
        m
    }

    fn go(m: &mut Model, text: &str) -> Vec<Action> {
        m.heard(&json!({ "cmd": "go", "text": text }).to_string())
    }

    /// The same as `go`, and the page arrives.
    fn visit(m: &mut Model, url: &str) -> TabId {
        go(m, url);
        let id = m.active;
        assert!(m.may_go(id, url, true).0);
        m.page(id, PageEvent::Loading { on: true, back: false, forward: false });
        m.page(id, PageEvent::Address(url.into()));
        m.page(id, PageEvent::Loaded { secure: true });
        m.page(id, PageEvent::Loading { on: false, back: false, forward: false });
        id
    }

    fn opened(todo: &[Action]) -> Option<&str> {
        todo.iter().find_map(|a| match a { Action::Create { url, .. } | Action::Load { url, .. } => Some(url.as_str()), _ => None })
    }

    fn state(m: &Model) -> Value {
        m.state()
    }

    #[test]
    fn the_first_answer_is_the_state() {
        let mut m = Model::new(true);
        assert_eq!(m.shortcut("nothing"), []);
        let todo = m.heard(r#"{"cmd":"ready"}"#);
        let [Action::Send(text)] = &todo[..] else { panic!("{todo:?}") };
        let said: Value = serde_json::from_str(text).unwrap();
        assert_eq!((&said["type"], &said["view"], &said["dark"]), (&json!("state"), &json!("start"), &json!(true)));
        assert_eq!(said["tabs"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn an_address_makes_a_page_in_front() {
        let mut m = window();
        let todo = go(&mut m, "example.com/a");
        assert_eq!(todo[..3], [Action::Create { tab: 1, url: "https://example.com/a".into() }, Action::Show(Some(1)), Action::FocusPage(1)]);
        let todo = go(&mut m, "https://example.org/");
        assert_eq!(todo[0], Action::Load { tab: 1, url: "https://example.org/".into() });
    }

    #[test]
    fn typed_words_become_a_search() {
        let mut m = window();
        assert_eq!(opened(&go(&mut m, "dust browser")), Some("https://www.google.com/search?q=dust%20browser"));
        assert_eq!(opened(&go(&mut m, "javascript:alert(1)")).map(|u| u.starts_with("https://www.google.com/search?q=")), Some(true));
        assert_eq!(opened(&go(&mut m, "  ")), None);
    }

    #[test]
    fn a_page_waits_for_the_toolbar() {
        let mut m = Model::new(false);
        m.heard(r#"{"cmd":"ready"}"#);
        assert!(!go(&mut m, "example.com").contains(&Action::Show(Some(1))));
        assert!(m.heard(r#"{"cmd":"chrome_height","height":92,"panel":0}"#).contains(&Action::Show(Some(1))));
    }

    #[test]
    fn a_new_tab_is_in_front() {
        let mut m = window();
        visit(&mut m, "https://example.com/");
        let todo = m.heard(r#"{"cmd":"new_tab"}"#);
        assert!(todo.contains(&Action::Show(None)));
        assert_eq!((m.active, state(&m)["view"].as_str()), (2, Some("start")));
        // And the first one comes back.
        let todo = m.heard(r#"{"cmd":"select_tab","id":1}"#);
        assert_eq!(todo[..2], [Action::Show(Some(1)), Action::FocusPage(1)]);
    }

    #[test]
    fn closing_picks_a_neighbour() {
        let mut m = window();
        visit(&mut m, "https://one.example.com/");
        m.heard(r#"{"cmd":"go","text":"two.example.com","new_tab":true}"#);
        m.heard(r#"{"cmd":"go","text":"three.example.com","new_tab":true}"#);
        m.heard(r#"{"cmd":"select_tab","id":2}"#);
        assert!(m.heard(r#"{"cmd":"close_tab","id":2}"#).contains(&Action::Remove(2)));
        assert_eq!(m.active, 3);
        m.heard(r#"{"cmd":"close_tab","id":3}"#);
        assert_eq!(m.active, 1);
    }

    #[test]
    fn closing_a_tab_behind_leaves_the_front_alone() {
        let mut m = window();
        visit(&mut m, "https://one.example.com/");
        m.heard(r#"{"cmd":"new_tab"}"#);
        m.heard(r#"{"cmd":"close_tab","id":1}"#);
        assert_eq!((m.active, m.tabs.len()), (2, 1));
    }

    #[test]
    fn closing_the_last_tab_closes_the_window() {
        let mut m = window();
        assert_eq!(m.heard(r#"{"cmd":"close_tab","id":1}"#), [Action::CloseWindow]);
        // The window may still ask the page, so nothing is gone yet.
        assert_eq!(m.tabs.len(), 1);
    }

    #[test]
    fn events_of_a_closed_tab_do_nothing() {
        let mut m = window();
        visit(&mut m, "https://example.com/");
        m.heard(r#"{"cmd":"new_tab"}"#);
        m.heard(r#"{"cmd":"close_tab","id":1}"#);
        assert_eq!(m.page(1, PageEvent::Title("late".into())), []);
        assert_eq!(m.page(1, PageEvent::Open("https://example.com/".into())), []);
        assert_eq!(m.may_go(1, "https://example.com/", true), (false, vec![]));
        assert_eq!(m.heard(r#"{"cmd":"select_tab","id":1}"#), []);
        assert_eq!(m.active, 2);
    }

    #[test]
    fn unknown_messages_do_nothing() {
        let mut m = window();
        for message in ["", "{", "null", "[]", "7", r#"{"cmd":7}"#, r#"{"cmd":"format_disk"}"#, r#"{"cmd":"select_tab"}"#, r#"{"cmd":"select_tab","id":-1}"#, r#"{"cmd":"close_tab","id":4294967297}"#,
            r#"{"cmd":"move_tab","id":1,"to":99999999999}"#, r#"{"cmd":"go"}"#, r#"{"cmd":"open","url":"file:///etc/passwd"}"#, r#"{"cmd":"menu","x":"a"}"#, r#"{"cmd":"insecure_continue","url":"http://example.com/"}"#] {
            assert_eq!(m.heard(message), [], "{message}");
            assert_eq!(m.menu_heard(message), [], "{message}");
        }
        assert_eq!(m.heard(r#"{"cmd":"chrome_height","height":-5}"#), [Action::Place]);
        assert_eq!(m.place(800, 600, 0.0).y, 0);
    }

    #[test]
    fn an_http_address_is_upgraded() {
        let mut m = window();
        assert_eq!(opened(&go(&mut m, "http://example.com/x")), Some("https://example.com/x"));
        // Also when a link leads there, or a site sends us on.
        let (may, todo) = m.may_go(1, "http://example.org/y", false);
        assert!(!may);
        assert_eq!(opened(&todo), Some("https://example.org/y"));
        // What runs on this computer has no certificate.
        assert!(m.may_go(1, "http://127.0.0.1:8000/", true).0);
    }

    #[test]
    fn a_failed_upgrade_asks() {
        let mut m = window();
        go(&mut m, "http://example.com/x");
        let todo = m.page(1, PageEvent::Failed { name: "ERR_CONNECTION_REFUSED".into(), url: "https://example.com/x".into() });
        assert!(todo.contains(&Action::Show(None)));
        let said = state(&m);
        assert_eq!((said["view"].as_str(), said["address"].as_str(), said["security"].as_str()), (Some("insecure"), Some("http://example.com/x"), Some("none")).to_owned());
        // Only this very address was agreed to, but for its whole site and in every tab.
        assert_eq!(m.heard(r#"{"cmd":"insecure_continue","url":"http://example.org/"}"#), []);
        let todo = m.heard(r#"{"cmd":"insecure_continue","url":"http://example.com/x"}"#);
        assert_eq!(opened(&todo), Some("http://example.com/x"));
        assert!(m.may_go(1, "http://example.com/x", false).0);
        assert_eq!(state(&m)["security"], "insecure");
        assert!(!m.may_go(1, "http://example.org/", false).0);
    }

    #[test]
    fn a_plain_connection_is_not_offered_where_it_would_not_help() {
        for (typed, name, view) in [
            ("example.com", "ERR_CONNECTION_REFUSED", "insecure"),
            ("example.com", "ERR_NAME_NOT_RESOLVED", "failed"),
            ("http://example.com/", "ERR_INTERNET_DISCONNECTED", "failed"),
            ("example.com", "ERR_CERT_DATE_INVALID", "failed"),
            ("http://example.com/", "ERR_CERT_DATE_INVALID", "insecure"),
        ] {
            let mut m = window();
            go(&mut m, typed);
            m.page(1, PageEvent::Failed { name: name.into(), url: "https://example.com/".into() });
            assert_eq!(state(&m)["view"], view, "{typed} {name}");
        }
    }

    #[test]
    fn a_warning_can_be_left() {
        let mut m = window();
        go(&mut m, "http://example.com/x");
        m.page(1, PageEvent::Failed { name: "ERR_TIMED_OUT".into(), url: "https://example.com/x".into() });
        m.heard(r#"{"cmd":"insecure_back"}"#);
        assert_eq!(state(&m)["view"], "start");
    }

    #[test]
    fn websites_never_reach_own_pages() {
        let mut m = window();
        visit(&mut m, "https://example.com/");
        for url in ["https://browser-ui.invalid/", "http://browser-ui.invalid/", "https://BROWSER-UI.invalid./menu", "https://x:y@browser-ui.invalid/", "https://a.browser-ui.invalid/", "file:///etc/passwd", "chrome://settings", "data:text/html,x", "javascript:1", "view-source:https://a.com", "nonsense"] {
            assert!(!m.may_go(1, url, true).0, "{url}");
            assert!(m.page(1, PageEvent::Open(url.into())).is_empty(), "{url}");
            assert_eq!(opened(&m.heard(&json!({ "cmd": "open", "url": url }).to_string())), None, "{url}");
        }
        assert_eq!(opened(&go(&mut m, "https://browser-ui.invalid/")), None);
        assert_eq!(m.tabs.len(), 1);
    }

    #[test]
    fn the_lock_needs_a_loaded_secure_page() {
        let mut m = window();
        go(&mut m, "https://example.com/");
        assert_eq!(state(&m)["security"], "none");
        m.page(1, PageEvent::Address("https://example.com/".into()));
        assert_eq!(state(&m)["security"], "none");
        m.page(1, PageEvent::Loaded { secure: true });
        assert_eq!(state(&m)["security"], "secure");
        // Another site has to earn it again.
        m.page(1, PageEvent::Address("https://example.org/".into()));
        assert_eq!(state(&m)["security"], "none");
        m.page(1, PageEvent::Loaded { secure: false });
        assert_eq!(state(&m)["security"], "insecure");
    }

    #[test]
    fn a_failure_is_explained_and_tried_again() {
        let mut m = window();
        go(&mut m, "https://nowhere.example.com/");
        assert_eq!(m.page(1, PageEvent::Failed { name: "ERR_ABORTED".into(), url: "https://nowhere.example.com/".into() }), []);
        m.page(1, PageEvent::Failed { name: "ERR_NAME_NOT_RESOLVED".into(), url: "https://nowhere.example.com/".into() });
        assert_eq!(state(&m)["failed"], json!({ "why": "name", "http": 0, "name": "ERR_NAME_NOT_RESOLVED" }));
        assert_eq!(opened(&m.heard(r#"{"cmd":"reload"}"#)), Some("https://nowhere.example.com/"));
        assert_eq!(state(&m)["view"], "web");
    }

    #[test]
    fn a_crashed_page_loads_again() {
        let mut m = window();
        visit(&mut m, "https://example.com/");
        assert!(m.page(1, PageEvent::Crashed).contains(&Action::Show(None)));
        assert_eq!(opened(&m.shortcut("reload")), Some("https://example.com/"));
    }

    #[test]
    fn a_link_opens_beside_its_tab() {
        let mut m = window();
        visit(&mut m, "https://example.com/");
        m.heard(r#"{"cmd":"new_tab"}"#);
        m.heard(r#"{"cmd":"select_tab","id":1}"#);
        assert_eq!(m.page(1, PageEvent::Open("https://example.org/".into()))[0], Action::Create { tab: 3, url: "https://example.org/".into() });
        assert_eq!(m.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [1, 3, 2]);
    }

    #[test]
    fn steps_follow_the_engine() {
        let mut m = window();
        let id = visit(&mut m, "https://example.com/");
        assert_eq!(m.heard(r#"{"cmd":"back"}"#), []);
        m.page(id, PageEvent::Loading { on: false, back: true, forward: true });
        assert_eq!(m.heard(r#"{"cmd":"back"}"#), [Action::Back(id)]);
        assert_eq!(m.heard(r#"{"cmd":"forward"}"#), [Action::Forward(id)]);
        // From the homepage, back means the page that it hides.
        m.shortcut("home");
        assert_eq!(state(&m)["can_back"], true);
        assert!(m.heard(r#"{"cmd":"back"}"#).contains(&Action::Show(Some(id))));
    }

    #[test]
    fn only_changes_are_sent() {
        let mut m = window();
        visit(&mut m, "https://example.com/");
        assert!(matches!(&m.page(1, PageEvent::Title("One".into()))[..], [Action::Send(_)]));
        assert_eq!(m.page(1, PageEvent::Title("One".into())), []);
        // A page of the interface that starts again needs everything again.
        assert!(matches!(&m.heard(r#"{"cmd":"ready"}"#)[..], [Action::Send(_)]));
    }

    #[test]
    fn a_title_stays_text_of_a_sane_length() {
        let mut m = window();
        visit(&mut m, "https://example.com/");
        m.page(1, PageEvent::Title("\"},<b>".repeat(1000)));
        assert_eq!(state(&m)["tabs"][0]["title"].as_str().unwrap().chars().count(), TITLE_LIMIT);
    }

    #[test]
    fn the_page_goes_below_the_toolbar() {
        let m = window();
        // 184 pixels are 92 points on a MacBook's screen.
        assert_eq!(m.place(1200, 800, 2.0), Place { x: 8, y: 92, width: 1184, height: 700 });
        // However small the window is, the page keeps a size.
        let tiny = m.place(1, 1, 2.0);
        assert!(tiny.width >= 1 && tiny.height >= 1);
    }

    #[test]
    fn a_video_takes_the_whole_screen_and_gives_it_back() {
        let mut m = window();
        let id = visit(&mut m, "https://example.com/");
        let todo = m.page(id, PageEvent::Fullscreen(true));
        assert_eq!(todo[..2], [Action::Fullscreen(true), Action::Place]);
        assert_eq!(m.place(1200, 800, 2.0), Place { x: 0, y: 0, width: 1200, height: 800 });
        // The interface hides its toolbar then, which must not take the page away.
        assert!(!m.heard(r#"{"cmd":"chrome_height","height":0}"#).contains(&Action::Show(None)));
        assert_eq!(m.page(id, PageEvent::Fullscreen(false))[..2], [Action::Fullscreen(false), Action::Place]);
        m.heard(r#"{"cmd":"chrome_height","height":184}"#);
        m.page(id, PageEvent::Fullscreen(true));
        assert!(m.shortcut("new_tab").contains(&Action::Fullscreen(false)));
        // Behind, it can't have it.
        assert_eq!(m.page(id, PageEvent::Fullscreen(true)), []);
    }

    #[test]
    fn a_page_can_close_its_tab() {
        let mut m = window();
        let id = visit(&mut m, "https://example.com/");
        m.shortcut("new_tab");
        assert!(m.page(id, PageEvent::Closed).contains(&Action::Remove(id)));
    }

    #[test]
    fn the_menu_measures_itself_and_answers_once() {
        let mut m = window();
        assert_eq!(m.heard(r#"{"cmd":"menu","x":900,"y":90}"#), []);
        m.menu_heard(r#"{"cmd":"ready"}"#);
        let todo = m.heard(r#"{"cmd":"menu","x":900,"y":90}"#);
        let [Action::SendMenu(text)] = &todo[..] else { panic!("{todo:?}") };
        let turn = serde_json::from_str::<Value>(text).unwrap()["turn"].as_u64().unwrap();
        let said = |cmd: &str, more: &str, turn: u64| format!(r#"{{"cmd":"{cmd}","turn":{turn},{more}}}"#);
        assert_eq!(m.menu_heard(&said("size", r#""width":300,"height":200"#, turn)), [Action::PlaceMenu { right: 900, top: 90, width: 300, height: 200 }]);
        assert_eq!(m.menu_heard(&said("choose", r#""id":0"#, turn - 1)), []);
        assert_eq!(m.menu_heard(&said("choose", r#""id":0"#, turn))[0], Action::CloseMenu);
        assert_eq!(m.tabs.len(), 2);
        assert_eq!(m.menu_heard(&said("choose", r#""id":0"#, turn)), []);
        assert_eq!(m.tabs.len(), 2);
    }
}
