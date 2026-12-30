//! The one small window in which menus, suggestions, the list of tabs and questions are drawn.

use crate::{app::PageMenu, engine::{self, OwnPage, Profile}, events::*, window};
use browser_core::{menu_watch::Watch, suggest::Found, words::{self, Language}};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::VecDeque, time::{Duration, Instant}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::Win32::{Foundation::HWND, UI::{Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*}};
use windows::core::{HSTRING, Interface, Result};

/// A page that the main menu offers.
pub enum Link {
    /// A tab that was closed, which opens as a tab again.
    Closed(String),
    Page(String),
}

/// A line below what is being typed.
pub enum Offer {
    Page(Found),
    /// Words to search for.
    Search(String),
}

pub enum Kind {
    /// The menu behind the three dots, with the pages it offers.
    Main(Vec<Link>),
    Tab(TabId),
    Page(Box<PageMenu>),
    /// A link as a picture that phones can read.
    Code(String),
    /// What was typed, and what is offered below it.
    Suggestions(String, Vec<Offer>),
    /// The open tabs, and these pages that were closed.
    Tabs(Vec<String>),
    Question,
    /// The name, colour and tabs of a group.
    Group(usize),
    /// The name and colour of a group in the bookmarks bar, open or not.
    Kept(usize),
    /// The profiles that a group can go to, and whether it also stays here.
    Carry(crate::app::Which, bool),
    /// The tabs of a group the mouse rests on, and all groups. Each line is a group, or one tab of it.
    Peek(Vec<(usize, Option<usize>)>),
    Groups(Vec<(usize, Option<usize>)>),
    Bookmark(String),
    /// The menu of the window itself, and the box for its name.
    Frame,
    /// A site on the homepage.
    Tile(String),
    WindowName,
    Person,
    /// What is being downloaded. One that opened by itself leaves the keyboard where it is.
    Files { asked: bool },
    /// Buttons of the toolbar that there is no room for.
    More(Vec<String>),
    /// Another profile in the row of profiles.
    Other(String),
    /// What is behind the lock of this tab, for this site.
    Site(TabId, String),
    /// How a focus session starts, or how it goes.
    Focus,
    /// The accounts for the box that was clicked in this tab. The number says which part of the page asked.
    Accounts { tab: TabId, context: i64, site: String },
    FormFill { tab: TabId, context: i64, site: String, key: String },
    SavePassword { tab: TabId, prompt: usize, typed: crate::app::Typed },
    /// The list of extensions, each with a pin.
    Extensions(Vec<String>),
    Extension,
    /// One button of the toolbar.
    Button(String),
    /// Every button the toolbar can have.
    Buttons,
}

/// Arabic runs from right to left, and the window with it.
pub fn from_right() -> bool {
    words::now() == Language::Ar
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    /// Always at the left, as wide as something in a page or the address bar.
    Left,
    /// Where lines begin, and where they end: the other way round in Arabic.
    Start,
    End,
    Center,
}

/// A point inside a window, and which part of the popup's top edge goes there.
#[derive(Clone, Copy)]
pub struct Anchor {
    pub x: i32,
    pub y: i32,
    pub side: Side,
}

pub struct Open {
    pub window: WindowId,
    pub anchor: Anchor,
    pub kind: Kind,
    owner: HWND,
    shown: bool,
    /// Since when it stands in its place unseen, until its page has drawn it.
    placed: Option<Instant>,
    /// Whether it has the keyboard, or gets it. Some leave it where the person is typing.
    keyed: bool,
    watch: Watch,
}

pub struct Popup {
    hwnd: HWND,
    view: Option<(ICoreWebView2Controller, ICoreWebView2)>,
    extension_view: Option<(ICoreWebView2Controller, ICoreWebView2)>,
    ready: bool,
    creating: bool,
    open: Option<Open>,
    /// Goes up with every change, so an answer to something older is never taken for an answer to this.
    turn: usize,
    /// The parts of the window that can be seen, when that is not all of it.
    shape: Vec<[i32; 4]>,
    left: Option<Instant>,
    gave_back: Option<(WindowId, Instant)>,
    started: Instant,
}

thread_local! {
    /// While a question waits for its answer the popup's messages go here instead of to the event queue.
    static ANSWERS: RefCell<Option<VecDeque<PopupCommand>>> = const { RefCell::new(None) };
}

pub fn deliver(command: PopupCommand) {
    let waiting = ANSWERS.with(|a| a.borrow().is_some());
    if waiting {
        ANSWERS.with(|a| a.borrow_mut().as_mut().map(|q| q.push_back(command)));
    } else {
        post(Event::Popup(command));
    }
}

impl Popup {
    /// Without its page, which `prepare` makes once the first window has its own. Until then it would only be in the way.
    pub fn new() -> Result<Self> {
        let hwnd = window::create_popup()?;
        Ok(Self { hwnd, view: None, extension_view: None, ready: false, creating: false, open: None, turn: 0, shape: Vec::new(), left: None, gave_back: None, started: Instant::now() })
    }

    /// Initialize a controller also for --ready, which has no visible interface yet.
    pub fn prepare(&mut self, environment: &ICoreWebView2Environment) {
        if self.creating || self.view.is_some() { return }
        self.creating = true;
        if engine::create_view(environment, self.hwnd, Profile::Interface, |result| post(Event::PopupReady(result))).is_err() { self.creating = false; }
    }

    pub fn view_ready(&mut self, environment: &ICoreWebView2Environment, result: Result<ICoreWebView2Controller>) {
        self.creating = false;
        self.view = result.and_then(|controller| {
            let core = engine::setup_interface(environment, &controller, OwnPage::Popup)?;
            unsafe {
                // Larger than any popup, so the page never has to be laid out again when the window's size changes.
                controller.SetBounds(windows::Win32::Foundation::RECT { left: 0, top: 0, right: 4000, bottom: 4000 })?;
                controller.SetIsVisible(true)?;
            }
            Ok((controller, core))
        }).ok();
    }

    /// Lets the hidden page of the menus sleep, or wakes it.
    pub fn rest(&self, on: bool) {
        if on && !self.ready { return }
        let Some((controller, core)) = &self.view else { return };
        unsafe {
            let _ = controller.SetIsVisible(!on);
        }
        if on {
            let _ = engine::rest(core);
        }
    }

    pub fn loaded(&mut self) {
        self.ready = true;
    }

    pub fn is_ready(&self) -> bool { self.ready }

    pub fn start_again(&mut self) {
        self.close();
        self.ready = false;
        if let Some((_, core)) = &self.view {
            unsafe {
                let _ = core.Reload();
            }
        }
    }

    pub fn open(&self) -> Option<&Open> {
        self.open.as_ref()
    }

    pub fn shows_suggestions(&self) -> bool {
        self.open.as_ref().is_some_and(|o| matches!(o.kind, Kind::Suggestions(..)))
    }

    /// True while the keyboard belongs, or is about to belong, to the popup.
    pub fn takes_keyboard(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.keyed)
    }

    /// The window got the keyboard back because something was chosen, which decides itself where it goes.
    pub fn gave_back(&mut self, window: WindowId) -> bool {
        self.gave_back.take_if(|(to, _)| *to == window).is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(300))
    }

    /// The click that closed a menu must not open it again.
    pub fn just_left(&self) -> bool {
        self.left.is_some_and(|at| at.elapsed() < Duration::from_millis(250))
    }

    /// The popup measures itself first, and is shown once its size is known.
    pub fn show(&mut self, window: WindowId, owner: HWND, anchor: Anchor, kind: Kind, mut content: Value) -> bool {
        if !self.ready {
            return false;
        }
        // The same kind of popup in the same place changes without blinking.
        let same = self.open.as_ref().is_some_and(|o| o.window == window && std::mem::discriminant(&o.kind) == std::mem::discriminant(&kind));
        if !same {
            self.close();
            window::own_popup(self.hwnd, Some(owner));
        }
        self.turn += 1;
        if let Some((controller, core)) = &self.view {
            window::set_look(self.hwnd, content["dark"] == true, content["colors"]["bar"].as_str().unwrap_or_default());
            engine::set_background(controller, core, content["dark"] == true, content["colors"]["bar"].as_str().unwrap_or_default());
        }
        let (width, height) = window::popup_space(owner);
        content["turn"] = self.turn.into();
        content["space"] = json!([width, height]);
        self.send(&content);
        let before = self.open.take().filter(|_| same);
        let shown = before.as_ref().is_some_and(|o| o.shown);
        let watch = before.map_or_else(|| Watch::new(!matches!(kind, Kind::Group(_) | Kind::Kept(_) | Kind::Groups(_) | Kind::Bookmark(_) | Kind::Tabs(_) | Kind::Site(..) | Kind::Focus | Kind::Files { .. })), |o| o.watch);
        let keyed = !matches!(kind, Kind::Suggestions(..) | Kind::Accounts { .. } | Kind::FormFill { .. } | Kind::Peek(_) | Kind::Files { asked: false });
        self.open = Some(Open { window, anchor, kind, owner, shown, placed: None, keyed, watch });
        true
    }

    /// Uses the browsing profile so the action shares its extension's login and storage.
    pub fn show_extension(&mut self, environment: &ICoreWebView2Environment, window: WindowId, owner: HWND, anchor: Anchor, url: &str) {
        self.close();
        self.turn += 1;
        let turn = self.turn;
        window::own_popup(self.hwnd, Some(owner));
        if let Some((controller, _)) = &self.view {
            unsafe { let _ = controller.SetIsVisible(false); }
        }
        self.open = Some(Open { window, anchor, kind: Kind::Extension, owner, shown: false, placed: None, keyed: true, watch: Watch::new(false) });
        let url = url.to_owned();
        if engine::create_view(environment, self.hwnd, Profile::Normal, move |result| {
            post(Event::ExtensionPopupReady { turn, url: url.clone(), result });
        }).is_err() { self.close(); }
    }

    pub fn extension_ready(&mut self, turn: usize, url: &str, result: Result<ICoreWebView2Controller>) {
        let Ok(controller) = result else { if turn == self.turn { self.close(); } return };
        if self.current(turn).is_none() {
            unsafe { let _ = controller.Close(); }
            return;
        }
        let configured = (|| -> Result<ICoreWebView2> { unsafe {
            let core = controller.CoreWebView2()?;
            // Extension content never receives the interface's command bridge.
            core.Settings()?.SetAreDevToolsEnabled(false)?;
            let origin = browser_core::Url::parse(url).ok().map(|u| (u.scheme().to_owned(), u.host_str().unwrap_or_default().to_owned()));
            core.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let url = engine::text(|v| args.Uri(v));
                    if browser_core::Url::parse(&url).ok().map(|u| (u.scheme().to_owned(), u.host_str().unwrap_or_default().to_owned())) != origin {
                        args.SetCancel(true)?;
                        post(Event::ExtensionPopupLink { turn, url });
                    }
                }
                Ok(())
            })), &mut 0)?;
            core.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    args.SetHandled(true)?;
                    post(Event::ExtensionPopupLink { turn, url: engine::text(|v| args.Uri(v)) });
                }
                Ok(())
            })), &mut 0)?;
            controller.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut key = 0;
                    args.VirtualKey(&mut key)?;
                    if key == 27 { args.SetHandled(true)?; post(Event::ExtensionPopupClose { turn }); }
                }
                Ok(())
            })), &mut 0)?;
            let expected = browser_core::Url::parse(url).ok().map(|u| (u.scheme().to_owned(), u.host_str().unwrap_or_default().to_owned()));
            core.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let source = engine::text(|v| args.Source(v));
                if browser_core::Url::parse(&source).ok().map(|u| (u.scheme().to_owned(), u.host_str().unwrap_or_default().to_owned())) != expected { return Ok(()) }
                let text = engine::text(|v| args.WebMessageAsJson(v));
                if text == "\"close\"" { post(Event::ExtensionPopupClose { turn }); }
                if let Ok(size) = serde_json::from_str::<[i32; 2]>(&text) {
                    post(Event::ExtensionPopupSize { turn, width: size[0], height: size[1] });
                }
                Ok(())
            })), &mut 0)?;
            core.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |core, _| {
                if let Some(core) = core { core.ExecuteScript(&HSTRING::from(include_str!("extension-popup.js")), None)?; }
                Ok(())
            })), &mut 0)?;
            core.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if args.is_some_and(|a| !engine::flag(|v| a.IsSuccess(v))) {
                    post(Event::ExtensionPopupClose { turn });
                }
                Ok(())
            })), &mut 0)?;
            controller.SetBounds(windows::Win32::Foundation::RECT { left: 0, top: 0, right: window::scaled(self.hwnd, 400), bottom: window::scaled(self.hwnd, 600) })?;
            controller.SetIsVisible(true)?;
            core.Navigate(&HSTRING::from(url))?;
            Ok(core)
        }})();
        match configured {
            Ok(core) => {
                self.extension_view = Some((controller, core));

            }
            Err(_) => { unsafe { let _ = controller.Close(); } self.close(); }
        }
    }

    pub fn extension_size(&mut self, turn: usize, width: i32, height: i32) {
        let Some(open) = self.current(turn).filter(|o| matches!(o.kind, Kind::Extension)) else { return };
        let (space_x, space_y) = window::popup_space(open.owner);
        let width = window::scaled(self.hwnd, width.clamp(160, 800)).min(space_x);
        let height = window::scaled(self.hwnd, height.clamp(80, 600)).min(space_y);
        if let Some((controller, _)) = &self.extension_view {
            unsafe { let _ = controller.SetBounds(windows::Win32::Foundation::RECT { left: 0, top: 0, right: width, bottom: height }); }
        }
        self.measured(turn, width, height, Vec::new());
        self.drawn(turn);
    }

    pub fn send(&self, message: &Value) {
        if let Some((_, core)) = &self.view {
            unsafe {
                let _ = core.PostWebMessageAsJson(&HSTRING::from(message.to_string()));
            }
        }
    }

    pub fn measured(&mut self, turn: usize, width: i32, height: i32, shape: Vec<[i32; 4]>) {
        let Some(open) = self.open.as_mut().filter(|_| turn == self.turn) else { return };
        let left = match open.anchor.side {
            Side::Left => open.anchor.x,
            Side::Start | Side::End if (open.anchor.side == Side::Start) != from_right() => open.anchor.x,
            Side::Start | Side::End => open.anchor.x - width,
            Side::Center => open.anchor.x - width / 2,
        };
        if self.shape != shape || !open.shown {
            window::shape(self.hwnd, &shape);
            self.shape = shape;
        }
        // First it stands there unseen. A window that shows before its page is drawn is an empty plate for a moment.
        if !open.shown {
            window::cloak(self.hwnd, true);
            open.placed.get_or_insert_with(Instant::now);
        }
        window::place_popup(self.hwnd, open.owner, (left, open.anchor.y), (width, height));
        watch_menu(true);
    }

    /// The page has drawn what is open, or takes too long for it.
    pub fn drawn(&mut self, turn: usize) {
        let Some(open) = self.open.as_mut().filter(|o| turn == self.turn && !o.shown && o.placed.is_some()) else { return };
        open.shown = true;
        let takes_keyboard = open.keyed;
        window::cloak(self.hwnd, false);
        if takes_keyboard && !window::in_background() {
            window::take_keyboard(self.hwnd);
        }
        if takes_keyboard && !window::in_background() && let Some((controller, _)) = self.extension_view.as_ref().or(self.view.as_ref()) {
            unsafe {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    /// Gives the keyboard to what is open without it.
    pub fn enter(&mut self) {
        let Some(open) = self.open.as_mut().filter(|o| o.shown && !o.keyed) else { return };
        open.keyed = true;
        if window::in_background() {
            return;
        }
        window::take_keyboard(self.hwnd);
        if let Some((controller, _)) = self.extension_view.as_ref().or(self.view.as_ref()) {
            unsafe {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    /// What is open, if this message belongs to it.
    pub fn current(&self, turn: usize) -> Option<&Open> {
        self.open.as_ref().filter(|_| turn == self.turn)
    }

    /// Takes what was open if this answer belongs to it.
    pub fn chosen(&mut self, turn: usize) -> Option<Open> {
        if turn != self.turn {
            return None;
        }
        self.gave_back = self.open.as_ref().filter(|_| self.takes_keyboard()).map(|o| (o.window, Instant::now()));
        self.close()
    }

    /// Looks where the mouse is, many times a second. Windows only tells a menu about leaving if it ever had the keyboard.
    pub fn look(&mut self) {
        if self.open.as_ref().is_some_and(|o| !o.shown && o.placed.is_some_and(|at| at.elapsed() > Duration::from_millis(200))) {
            self.drawn(self.turn);
        }
        if !self.takes_keyboard() && !self.peeks() && !self.shows_files() {
            return;
        }
        let Some(open) = self.open.as_mut().filter(|o| o.shown) else { return };
        let Some((distance, pressed, ours)) = window::mouse_around(self.hwnd, &self.shape) else { return };
        if open.watch.step(self.started.elapsed().as_millis() as u64, distance * 1000 / window::scaled(self.hwnd, 1000).max(1), pressed, ours) {
            self.left = Some(Instant::now());
            self.close();
        }
    }

    /// A press anywhere but on the menu closes it, and its lists with it.
    pub fn pressed(&mut self) {
        if !self.takes_keyboard() && !self.peeks() && !self.shows_files() || !self.open.as_ref().is_some_and(|o| o.shown) {
            return;
        }
        if window::mouse_around(self.hwnd, &self.shape).is_some_and(|(distance, ..)| distance > 0) {
            self.left = Some(Instant::now());
            self.close();
        }
    }

    pub fn peeks(&self) -> bool {
        self.open.as_ref().is_some_and(|o| matches!(o.kind, Kind::Peek(_)))
    }

    pub fn shows_files(&self) -> bool {
        self.open.as_ref().is_some_and(|o| matches!(o.kind, Kind::Files { .. }))
    }

    /// The mouse has left the group. What it shows stays only if the mouse went there.
    pub fn peek_over(&mut self) {
        if self.peeks() && window::mouse_around(self.hwnd, &self.shape).is_none_or(|(distance, ..)| distance > 0) {
            self.close();
        }
    }

    pub fn left(&mut self) {
        // Suggestions never had the keyboard, so they cannot lose it.
        // What is only about to be shown has not lost it either: this was about the popup before it.
        if self.takes_keyboard() && self.open.as_ref().is_some_and(|o| o.shown) && !window::in_front(self.hwnd) {
            self.left = Some(Instant::now());
            self.close();
        }
    }

    pub fn close(&mut self) -> Option<Open> {
        let open = self.open.take()?;
        self.turn += 1;
        if let Some((controller, _)) = self.extension_view.take() {
            unsafe { let _ = controller.Close(); }
        }
        if let Some((controller, _)) = &self.view {
            unsafe { let _ = controller.SetIsVisible(true); }
        }
        watch_menu(false);
        window::hide(self.hwnd);
        // Windows destroys a popup together with its owner, and this one is used again.
        window::own_popup(self.hwnd, None);
        self.send(&json!({ "type": "clear" }));
        Some(open)
    }

    /// Asks a question and waits. Anything but a clear yes means no.
    pub fn ask(&mut self, owner: HWND, mut content: Value, question: &str, yes: &str) -> bool {
        (content["type"], content["text"], content["yes"]) = ("question".into(), question.into(), yes.into());
        let anchor = Anchor { x: window::client_size(owner).0 / 2, y: window::scaled(owner, 96), side: Side::Center };
        ANSWERS.with(|a| *a.borrow_mut() = Some(VecDeque::new()));
        if !self.show(0, owner, anchor, Kind::Question, content) {
            ANSWERS.with(|a| *a.borrow_mut() = None);
            return window::confirm(owner, question);
        }
        unsafe {
            let _ = EnableWindow(owner, false);
        }
        crate::problems::asked();
        let mut answer = None;
        let mut message = MSG::default();
        while answer.is_none() {
            unsafe {
                if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                    PostQuitMessage(0);
                    break;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            while let Some(command) = ANSWERS.with(|a| a.borrow_mut().as_mut().and_then(VecDeque::pop_front)) {
                match command {
                    PopupCommand::Size { turn, width, height, shape } => self.measured(turn, width, height, shape),
                    PopupCommand::Drawn { turn } => self.drawn(turn),
                    PopupCommand::Choose { turn, id } if turn == self.turn => answer = Some(id == 1),
                    PopupCommand::Close | PopupCommand::Crashed => answer = Some(false),
                    _ => {}
                }
            }
        }
        ANSWERS.with(|a| *a.borrow_mut() = None);
        unsafe {
            // First, so that hiding the popup gives the keyboard back to it.
            let _ = EnableWindow(owner, true);
        }
        self.close();
        answer == Some(true)
    }
}
