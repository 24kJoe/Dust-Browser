//! The one small window in which menus, suggestions, the list of tabs and questions are drawn.

use crate::{engine::{self, OwnPage, Profile}, events::*, window};
use browser_core::{menu_watch::Watch, suggest::Found};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::VecDeque, time::{Duration, Instant}};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::{Foundation::HWND, UI::{Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*}};
use windows::core::{HSTRING, Result};

pub enum Kind {
    Main,
    Tab(TabId),
    Page(MenuRequest),
    /// What was typed, and the pages offered below it.
    Suggestions(String, Vec<Found>),
    Tabs,
    Question,
    /// The name, colour and tabs of a group.
    Group(usize),
    Bookmark(String),
    Person,
    /// The list of extensions, each with a pin.
    Extensions(Vec<String>),
    /// One button of the toolbar.
    Button(String),
    /// Every button the toolbar can have.
    Buttons,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Right,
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
    watch: Watch,
}

pub struct Popup {
    hwnd: HWND,
    view: Option<(ICoreWebView2Controller, ICoreWebView2)>,
    ready: bool,
    open: Option<Open>,
    /// Goes up with every change, so an answer to something older is never taken for an answer to this.
    turn: usize,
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
    pub fn new(environment: &ICoreWebView2Environment) -> Result<Self> {
        let hwnd = window::create_popup()?;
        engine::create_view(environment, hwnd, Profile::Interface, |result| post(Event::PopupReady(result)))?;
        Ok(Self { hwnd, view: None, ready: false, open: None, turn: 0, left: None, gave_back: None, started: Instant::now() })
    }

    pub fn view_ready(&mut self, environment: &ICoreWebView2Environment, result: Result<ICoreWebView2Controller>) {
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

    pub fn loaded(&mut self) {
        self.ready = true;
    }

    pub fn crashed(&mut self) {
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
        self.open.is_some() && !self.shows_suggestions()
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
            engine::set_background(controller, core, content["dark"] == true, content["colors"]["bar"].as_str().unwrap_or_default());
        }
        let (width, height) = window::popup_space(owner);
        content["turn"] = self.turn.into();
        content["space"] = json!([width, height]);
        self.send(&content);
        let before = self.open.take().filter(|_| same);
        let shown = before.as_ref().is_some_and(|o| o.shown);
        let watch = before.map_or_else(|| Watch::new(!matches!(kind, Kind::Group(_) | Kind::Bookmark(_) | Kind::Tabs)), |o| o.watch);
        self.open = Some(Open { window, anchor, kind, owner, shown, watch });
        true
    }

    pub fn send(&self, message: &Value) {
        if let Some((_, core)) = &self.view {
            unsafe {
                let _ = core.PostWebMessageAsJson(&HSTRING::from(message.to_string()));
            }
        }
    }

    pub fn measured(&mut self, turn: usize, width: i32, height: i32) {
        let Some(open) = self.open.as_mut().filter(|_| turn == self.turn) else { return };
        // Suggestions leave the keyboard in the address bar.
        let takes_keyboard = !matches!(open.kind, Kind::Suggestions(..));
        let left = match open.anchor.side {
            Side::Left => open.anchor.x,
            Side::Right => open.anchor.x - width,
            Side::Center => open.anchor.x - width / 2,
        };
        window::place_popup(self.hwnd, open.owner, (left, open.anchor.y), (width, height), takes_keyboard && !open.shown);
        if takes_keyboard && !open.shown && !window::in_background() && let Some((controller, _)) = &self.view {
            unsafe {
                let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        open.shown = true;
        watch_menu(true);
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
        if !self.takes_keyboard() {
            return;
        }
        let Some(open) = self.open.as_mut().filter(|o| o.shown) else { return };
        let Some((distance, pressed, ours)) = window::mouse_around(self.hwnd) else { return };
        if open.watch.step(self.started.elapsed().as_millis() as u64, distance * 1000 / window::scaled(self.hwnd, 1000).max(1), pressed, ours) {
            self.left = Some(Instant::now());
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
                    PopupCommand::Size { turn, width, height } => self.measured(turn, width, height),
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
