//! The view as a window inside another one.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use dust_css::Cursor;
use dust_html::NodeId;
use dust_layout::Rect;
use dust_net::{Download, Error as LoadError, Keep, Loader, Progress, Request, Response, Url, decode_text, may_load};
use dust_render::{DirectWrite, Surface};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::address;
use crate::history::{Entry, History, Kind};
use crate::keys;
use crate::page::{Action, Ask, Dialog, Key, Loaded, Look, Mouse, Move, Page, Store, Surroundings, Visit, referrer};

/// Where a view is in its parent window, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Something that happened in a view.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Loading a page began. The old one stays until the new one arrives.
    Started(String),
    /// The view is on another address now; going back or forward may have become possible.
    AddressChanged(String),
    TitleChanged(String),
    /// Something of the page can be seen from now on, though more may be on its way.
    Shown,
    /// The page and everything on it is there, or loading it was stopped.
    Finished,
    /// A page could not be loaded, and the view shows the reason; or a file that a page wanted to
    /// have saved could not.
    Failed { url: String, reason: String },
    /// The address of the link under the mouse, or nothing.
    LinkHovered(Option<String>),
    /// A link wants to be opened in another view: a middle click, Ctrl and click, or
    /// `target=_blank`. Nothing happens unless the program does something.
    NewViewRequested(String),
    /// A link to something that is not a page, such as `mailto:`. Ask before handing it on.
    ExternalLink(String),
    /// A server sends something that is a file and not a page. Give it to [`DustView::save`] to
    /// have it. Nothing is saved unless the program does something.
    DownloadRequested(Download),
    /// How far a file is that is being saved: a few times a second, and once at the end.
    DownloadProgress(Download, Progress),
    /// A script wrote something for its developers, or failed. The level is `log`, `info`,
    /// `debug`, `warn` or `error`.
    Console { level: String, text: String },
}

const DELIVERED: u32 = WM_APP + 1;
/// A menu is to be opened, which is not possible in the middle of a click.
const OPEN_MENU: u32 = WM_APP + 2;
/// It is time for the next picture.
const NEXT: u32 = WM_APP + 3;
const TIMER_BLINK: usize = 3;
/// What scripts have changed is to be drawn.
const TIMER_DRAW: usize = 5;
const TIMER_SHOW: usize = 1;
const TIMER_SCROLL: usize = 2;
/// Scripts want to go on.
const TIMER_SCRIPT: usize = 4;
/// How long scripts may go on before other things get their turn.
const SLICE: Duration = Duration::from_millis(8);
/// Working out how a page looks that takes longer than this is not done for each little change.
const HARD: Duration = Duration::from_millis(8);
/// How long after someone did something scripts may open other views.
const CONSENT: Duration = Duration::from_secs(5);
/// How long a page waits for its styles before it is shown without them, and how long for the
/// scripts at its beginning.
const PATIENCE: Duration = Duration::from_millis(1000);
const HASTE: Duration = Duration::from_millis(200);
/// So many downloads may begin without anyone clicking or typing in between.
const MOST_FILES: u32 = 10;
/// How far an arrow key scrolls.
const STEP: f32 = 48.0;
const ZOOMS: [f32; 13] = [0.25, 0.33, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0, 3.0, 4.0];

enum Delivery {
    Page { navigation: u64, result: std::result::Result<Response, LoadError> },
    /// `round` is there if the page is not complete without it.
    Part { page: u64, round: Option<u64>, loaded: Loaded },
    File(Download),
    /// There is no file after all.
    NoFile { url: Url, reason: String },
    Saved(Download, Progress),
    Chosen { page: u64, node: NodeId, paths: Vec<PathBuf> },
}

/// Where other threads leave what they loaded.
struct Mailbox {
    /// The window to wake, or 0 once it is gone.
    window: isize,
    letters: VecDeque<Delivery>,
}

fn post(mailbox: &Mutex<Mailbox>, letter: Delivery) {
    let mut mailbox = mailbox.lock().unwrap_or_else(|e| e.into_inner());
    if mailbox.window != 0 {
        mailbox.letters.push_back(letter);
        unsafe {
            let _ = PostMessageW(Some(HWND(mailbox.window as _)), DELIVERED, WPARAM(0), LPARAM(0));
        }
    }
}

/// All views share the threads that load.
fn loader() -> &'static Loader {
    static LOADER: OnceLock<Loader> = OnceLock::new();
    LOADER.get_or_init(Loader::new)
}

thread_local! {
    /// Views on the same thread share what they know about fonts.
    static TEXT: RefCell<Weak<DirectWrite>> = const { RefCell::new(Weak::new()) };
}

fn shared_text() -> Result<Rc<DirectWrite>> {
    TEXT.with_borrow_mut(|known| {
        if let Some(text) = known.upgrade() {
            return Ok(text);
        }
        let text = Rc::new(DirectWrite::new()?);
        *known = Rc::downgrade(&text);
        Ok(text)
    })
}

struct Navigation {
    id: u64,
    url: Url,
    kind: Kind,
    from: Option<Url>,
    cancel: Arc<AtomicBool>,
    /// Something is sent there, which should not happen twice.
    post: bool,
}

/// Where a page should be scrolled to once it is laid out.
enum Aim {
    Place((f32, f32)),
    Anchor(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    /// The button went down here; it is a click unless the mouse moves.
    Press { x: f32, y: f32 },
    /// It went down for the second time in a row.
    Double,
    /// A script takes care of it; only the click still comes.
    Held,
    Select,
    /// The same in a text field.
    Field,
    Bar { node: Option<NodeId>, vertical: bool, grab: f32 },
}

/// The page that something is about, which can be inside of the one in the window.
macro_rules! inner {
    ($state:ident, $id:expr) => {{
        let id = $id;
        $state.page.as_mut().and_then(|p| p.find_mut(id))
    }};
}

struct State {
    text: Rc<DirectWrite>,
    surface: Surface,
    size: (u32, u32),
    dpi: f32,
    zoom: f32,
    page: Option<Page>,
    page_id: u64,
    /// Parts of the page that are still on their way.
    missing: usize,
    /// Counts how often loading was stopped; what was missing before is not waited for.
    round: u64,
    /// The program was told that everything is there.
    finished: bool,
    page_cancel: Arc<AtomicBool>,
    /// What the sites keep while this view is there.
    session: Store,
    /// When the timer for scripts goes off, if it is set.
    alarm: Option<Instant>,
    /// When to draw again what scripts change. A page that is hard to draw is drawn less often
    /// while it is still being put together, or else it would never be done.
    next_draw: Option<Instant>,
    /// When someone last clicked or typed.
    input: Option<Instant>,
    /// The page where the button went down, and the one that the mouse was over last.
    grip: u64,
    over: u64,
    /// The element on which the button went down.
    pressed: Option<NodeId>,
    clicks: u32,
    /// A script does not want the character of the last key.
    mute: bool,
    /// Not until the page has its styles, or waited long enough.
    shown: bool,
    /// Whether the program knows.
    told: bool,
    /// Since when the page is there.
    since: Instant,
    aim: Option<Aim>,
    navigation: Option<Navigation>,
    last_id: u64,
    history: History,
    title: String,
    events: VecDeque<Event>,
    mouse: Option<(f32, f32)>,
    drag: Drag,
    link: Option<String>,
    cursor: Cursor,
    /// The view has the keyboard, and the text cursor is not in the dark part of its blinking.
    active: bool,
    lit: bool,
    /// The first half of a character that comes in two.
    half: u16,
    /// The `<select>` whose menu is to be opened.
    menu: Option<(u64, NodeId)>,
    /// Someone is asked for files.
    choosing: bool,
    /// How many downloads began since anyone did something.
    files: u32,
    files_input: Option<Instant>,
    mailbox: Arc<Mutex<Mailbox>>,
}

type Handler = Box<dyn FnMut(&DustView, Event)>;

struct Inner {
    window: Cell<HWND>,
    state: RefCell<State>,
    handler: RefCell<Option<Handler>>,
    /// The handler is running further up.
    busy: Cell<bool>,
}

/// A browser view. Copies are the same view; its window goes away with the last of them.
///
/// It belongs to the thread that made it. A handler given to [`DustView::on_event`] should use
/// the view it is handed and not keep a copy, or the view would keep itself alive.
#[derive(Clone)]
pub struct DustView(Rc<Inner>);

impl Drop for Inner {
    fn drop(&mut self) {
        // The program may be about to end.
        let _ = crate::profile::save_profile();
        let state = self.state.get_mut();
        state.page_cancel.store(true, Ordering::Relaxed);
        if let Some(navigation) = &state.navigation {
            navigation.cancel.store(true, Ordering::Relaxed);
        }
        close(&state.mailbox);
        let window = self.window.get();
        if !window.is_invalid() {
            unsafe {
                let _ = DestroyWindow(window);
            }
        }
    }
}

fn close(mailbox: &Mutex<Mailbox>) {
    let mut mailbox = mailbox.lock().unwrap_or_else(|e| e.into_inner());
    mailbox.window = 0;
    mailbox.letters.clear();
}

impl DustView {
    /// Makes a view inside `parent`.
    pub fn new(parent: HWND, bounds: Bounds) -> Result<Self> {
        static CLASS: Once = Once::new();
        let name = w!("DustView");
        unsafe {
            let module: HINSTANCE = GetModuleHandleW(None)?.into();
            CLASS.call_once(|| {
                let class = WNDCLASSW {
                    style: CS_DBLCLKS,
                    lpfnWndProc: Some(window_procedure),
                    hInstance: module,
                    lpszClassName: name,
                    hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                    ..Default::default()
                };
                RegisterClassW(&class);
            });
            let text = shared_text()?;
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                name,
                w!(""),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                bounds.x,
                bounds.y,
                bounds.width.max(0),
                bounds.height.max(0),
                Some(parent),
                None,
                Some(module),
                None,
            )?;
            let size = (bounds.width.max(1) as u32, bounds.height.max(1) as u32);
            let dpi = GetDpiForWindow(window).max(1) as f32 / 96.0;
            let surface = match Surface::for_window(text.clone(), window, size, dpi) {
                Ok(surface) => surface,
                Err(e) => {
                    let _ = DestroyWindow(window);
                    return Err(e);
                }
            };
            let state = State {
                text,
                surface,
                size,
                dpi,
                zoom: 1.0,
                page: None,
                page_id: 0,
                missing: 0,
                round: 0,
                finished: true,
                page_cancel: Arc::default(),
                session: Store::default(),
                alarm: None,
                next_draw: None,
                input: None,
                grip: 0,
                over: 0,
                pressed: None,
                clicks: 1,
                mute: false,
                shown: false,
                told: true,
                since: Instant::now(),
                aim: None,
                navigation: None,
                last_id: 0,
                history: History::default(),
                title: String::new(),
                events: VecDeque::new(),
                mouse: None,
                drag: Drag::None,
                link: None,
                cursor: Cursor::Default,
                active: false,
                lit: true,
                half: 0,
                menu: None,
                choosing: false,
                files: 0,
                files_input: None,
                mailbox: Arc::new(Mutex::new(Mailbox { window: window.0 as isize, letters: VecDeque::new() })),
            };
            let inner = Inner { window: Cell::new(window), state: RefCell::new(state), handler: RefCell::new(None), busy: Cell::new(false) };
            let view = DustView(Rc::new(inner));
            // The window knows its view, but does not keep it.
            let link = Box::into_raw(Box::new(Rc::downgrade(&view.0)));
            SetWindowLongPtrW(window, GWLP_USERDATA, link as isize);
            Ok(view)
        }
    }

    /// Sets what is called when something happens. It may use the view freely.
    pub fn on_event(&self, handler: impl FnMut(&DustView, Event) + 'static) {
        *self.0.handler.borrow_mut() = Some(Box::new(handler));
        self.tell();
    }

    /// Goes to what someone typed: a whole address, `example.com`, or the path of a file.
    /// Says whether it makes sense as an address.
    pub fn navigate(&self, text: &str) -> bool {
        let Some(url) = address(text) else { return false };
        self.change(|s| s.go(url, Kind::New));
        true
    }

    /// Shows HTML that the program has itself. Relative links in it are relative to `base`, or
    /// lead nowhere. With a `file:` address as its base, it may use files on this computer.
    pub fn load_html(&self, html: &str, base: Option<&str>) {
        let url = base.and_then(address).or_else(|| Url::parse("about:blank")).expect("about:blank is an address");
        self.change(|s| s.show_html(html.into(), url, Kind::New));
    }

    pub fn back(&self) -> bool {
        self.travel(|h| h.back())
    }

    pub fn forward(&self) -> bool {
        self.travel(|h| h.forward())
    }

    fn travel(&self, to: impl Fn(&History) -> Option<usize>) -> bool {
        self.change(|s| {
            let index = to(&s.history);
            if let Some(index) = index {
                s.travel(index);
            }
            index.is_some()
        })
    }

    pub fn can_go_back(&self) -> bool {
        self.0.state.borrow().history.back().is_some()
    }

    pub fn can_go_forward(&self) -> bool {
        self.0.state.borrow().history.forward().is_some()
    }

    pub fn reload(&self) {
        self.change(|s| s.reload());
    }

    /// Saves a file that was offered with [`Event::DownloadRequested`]; what is at `path` is
    /// replaced. [`Download::free_path`] finds a place where nothing is. It goes on even if the
    /// view goes elsewhere or is dropped. [`Download::cancel`] ends it.
    pub fn save(&self, file: &Download, path: &Path) {
        let (mailbox, copy) = (self.0.state.borrow().mailbox.clone(), file.clone());
        file.save(path, move |progress| post(&mailbox, Delivery::Saved(copy.clone(), progress)));
    }

    /// Ends all loading. What is there already stays.
    pub fn stop(&self) {
        self.change(|s| s.stop());
    }

    pub fn is_loading(&self) -> bool {
        let s = self.0.state.borrow();
        s.navigation.is_some() || !s.finished
    }

    /// The address of the page that is shown.
    pub fn url(&self) -> Option<String> {
        self.0.state.borrow().history.current().map(|e| e.url.to_string())
    }

    pub fn title(&self) -> String {
        self.0.state.borrow().title.clone()
    }

    /// The window of the view, to be placed among others. Messages to it are the view's own.
    pub fn hwnd(&self) -> HWND {
        self.0.window.get()
    }

    pub fn set_bounds(&self, bounds: Bounds) {
        unsafe {
            let _ = MoveWindow(self.hwnd(), bounds.x, bounds.y, bounds.width.max(0), bounds.height.max(0), true);
        }
    }

    pub fn set_visible(&self, visible: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd(), if visible { SW_SHOW } else { SW_HIDE });
        }
    }

    /// Sends the keyboard to the view.
    pub fn focus(&self) {
        unsafe {
            let _ = SetFocus(Some(self.hwnd()));
        }
    }

    pub fn zoom(&self) -> f32 {
        self.0.state.borrow().zoom
    }

    /// Makes everything larger or smaller; 1 is the usual size.
    pub fn set_zoom(&self, zoom: f32) {
        self.change(|s| s.set_zoom(zoom));
    }

    /// Where the page is scrolled to, in CSS pixels.
    pub fn scroll_position(&self) -> (f32, f32) {
        self.0.state.borrow().page.as_ref().map_or((0.0, 0.0), |p| p.scroll())
    }

    pub fn scroll_to(&self, x: f32, y: f32) {
        self.change(|s| {
            s.update();
            s.aim = None;
            if let Some(page) = &mut s.page {
                page.scroll_to((x, y));
            }
        });
    }

    pub fn select_all(&self) {
        self.change(|s| {
            s.update();
            if let Some(page) = s.active() {
                page.select_all();
            }
        });
    }

    pub fn selected_text(&self) -> String {
        self.0.state.borrow().page.as_ref().and_then(|p| p.find(p.active())).map_or(String::new(), |p| p.selected_text())
    }

    /// Puts the selected text on the clipboard. Says whether there was any.
    pub fn copy(&self) -> bool {
        let text = self.selected_text();
        !text.is_empty() && set_clipboard(self.hwnd(), &text).is_ok()
    }

    /// Cuts the selected text out of the field it is in.
    pub fn cut(&self) -> bool {
        let editing = self.0.state.borrow_mut().active().is_some_and(|p| p.is_editing());
        editing && self.copy() && self.change(|s| s.edit(None, "deleteByCut", |p| p.delete(Move::Left)))
    }

    /// Puts the text of the clipboard into the field with the focus.
    pub fn paste(&self) -> bool {
        let Some(text) = clipboard(self.hwnd()) else { return false };
        self.change(|s| s.edit(Some(&text), "insertFromPaste", |p| p.insert(&text)))
    }

    /// Types text into the field with the focus. Says whether there is one that takes it.
    pub fn insert_text(&self, text: &str) -> bool {
        self.change(|s| s.edit(Some(text), "insertText", |p| p.insert(text)))
    }

    /// Offers the options of a `<select>`, and waits for the choice.
    fn open_menu(&self) {
        let (choices, place, page, scale) = {
            let s = &mut *self.0.state.borrow_mut();
            let (Some((id, node)), Some(all)) = (s.menu.take(), &s.page) else { return };
            let Some(page) = all.find(id) else { return };
            let Some(place) = page.place_of(node).and_then(|place| all.place_out(id, place)) else { return };
            (page.choices(node), place, id, s.scale())
        };
        let window = self.hwnd();
        // Nothing is borrowed while the menu is open, since other messages arrive meanwhile.
        let chosen = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (i, choice) in choices.iter().enumerate() {
                let mut flags = MF_STRING;
                if !choice.enabled {
                    flags |= MF_GRAYED;
                }
                if choice.selected {
                    flags |= MF_CHECKED;
                }
                let _ = AppendMenuW(menu, flags, i + 1, &HSTRING::from(choice.label.replace('&', "&&").replace('\t', " ")));
            }
            let mut corner = POINT { x: (place.x * scale) as i32, y: (place.bottom() * scale) as i32 };
            let _ = ClientToScreen(window, &mut corner);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN, corner.x, corner.y, None, window, None);
            let _ = DestroyMenu(menu);
            chosen.0 as usize
        };
        if let Some(option) = chosen.checked_sub(1).and_then(|i| choices.get(i)?.option) {
            self.change(|s| {
                if let Some(page) = inner!(s, page) {
                    page.pick(option);
                }
            });
        }
    }

    /// Changes something, has it drawn, and tells about what happened.
    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let result = change(&mut self.0.state.borrow_mut());
        self.after_change();
        result
    }

    fn after_change(&self) {
        self.after(true);
    }

    /// Unless it is said to look different, the page is only drawn again if it changed itself.
    fn after(&self, redraw: bool) {
        self.0.state.borrow_mut().follow();
        let window = self.hwnd();
        if window.is_invalid() {
            return;
        }
        let waiting = {
            let s = self.0.state.borrow();
            // Styles count for more than the scripts.
            let patience = if s.page.as_ref().is_some_and(|p| p.is_waiting_for_styles()) { PATIENCE } else { HASTE };
            (s.page.is_some() && !s.shown).then(|| patience.saturating_sub(s.since.elapsed()).as_millis() as u32 + 1)
        };
        unsafe {
            if self.0.state.borrow().menu.is_some() {
                let _ = PostMessageW(Some(window), OPEN_MENU, WPARAM(0), LPARAM(0));
            }
            if let Some(patience) = waiting {
                SetTimer(Some(window), TIMER_SHOW, patience, None);
            } else if redraw {
                let _ = InvalidateRect(Some(window), None, false);
            } else if self.0.state.borrow().page.as_ref().is_some_and(|p| p.is_stale()) {
                let now = Instant::now();
                let (next, input) = { let s = self.0.state.borrow(); (s.next_draw, s.input) };
                // Whoever has just done something wants to see what comes of it.
                let hurry = input.is_some_and(|i| now - i < Duration::from_millis(500));
                match next.filter(|&n| n > now && !hurry) {
                    Some(next) => _ = SetTimer(Some(window), TIMER_DRAW, (next - now).as_millis() as u32 + 1, None),
                    None => _ = InvalidateRect(Some(window), None, false),
                }
            }
        }
        self.set_alarm();
        self.tell();
    }

    /// Makes sure that scripts get to go on when they want to.
    fn set_alarm(&self) {
        let s = &mut *self.0.state.borrow_mut();
        let window = self.hwnd();
        let Some(page) = &mut s.page else { return };
        page.set_in_sight(unsafe { IsWindowVisible(window).as_bool() && !IsIconic(GetAncestor(window, GA_ROOT)).as_bool() });
        let Some(wake) = page.wake_at() else { return };
        let now = Instant::now();
        let wake = wake.max(now + Duration::from_millis(4));
        if s.alarm.is_none_or(|a| wake < a) {
            s.alarm = Some(wake);
            if wake - now < Duration::from_millis(40) {
                wake_soon(self.hwnd(), wake);
                return;
            }
            unsafe {
                SetTimer(Some(self.hwnd()), TIMER_SCRIPT, (wake - now).as_millis().min(i32::MAX as u128) as u32, None);
            }
        }
    }

    fn run_scripts(&self) {
        let redraw = {
            let s = &mut *self.0.state.borrow_mut();
            s.alarm = None;
            let Some(page) = &mut s.page else { return };
            let (before, start) = (page.scroll(), Instant::now());
            while start.elapsed() < SLICE && page.wake_at().is_some_and(|w| w <= Instant::now()) {
                page.run_timers();
            }
            let scrolled = page.scroll() != before;
            let shown = s.shown;
            if !s.finished {
                s.fetch_parts();
                s.settle();
            }
            scrolled || shown != s.shown
        };
        self.after(redraw);
    }

    /// Hands events to the handler, while nothing here is borrowed.
    fn tell(&self) {
        if self.0.busy.replace(true) {
            return;
        }
        loop {
            let Some(mut handler) = self.0.handler.borrow_mut().take() else { break };
            let event = self.0.state.borrow_mut().events.pop_front();
            let done = event.is_none();
            if let Some(event) = event {
                handler(self, event);
            }
            // Unless the handler itself put another in its place.
            self.0.handler.borrow_mut().get_or_insert(handler);
            if done {
                break;
            }
        }
        self.0.busy.set(false);
    }
}

fn clipboard(window: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(window)).ok()?;
        let text = (|| {
            let memory = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
            let place = GlobalLock(memory) as *const u16;
            if place.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(place, GlobalSize(memory) / 2);
            let text = String::from_utf16_lossy(&all[..all.iter().position(|&c| c == 0).unwrap_or(all.len())]);
            let _ = GlobalUnlock(memory);
            Some(text)
        })();
        let _ = CloseClipboard();
        text
    }
}

fn set_clipboard(window: HWND, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(Some(window))?;
        let result = (|| {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let place = GlobalLock(memory) as *mut u16;
            if place.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), place, wide.len());
            let _ = GlobalUnlock(memory);
            // From here on the memory belongs to Windows, unless it was refused.
            if let Err(e) = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))) {
                let _ = GlobalFree(Some(memory));
                return Err(e);
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

impl State {
    fn scale(&self) -> f32 {
        self.dpi * self.zoom
    }

    /// The size of the window in CSS pixels.
    fn window(&self) -> (f32, f32) {
        (self.size.0 as f32 / self.scale(), self.size.1 as f32 / self.scale())
    }

    // Navigation

    /// The size of the whole screen in CSS pixels.
    fn screen(&self) -> (f32, f32) {
        let size = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        (size.0 as f32 / self.scale(), size.1 as f32 / self.scale())
    }

    fn handle(&self) -> HWND {
        HWND(self.mailbox.lock().unwrap_or_else(|e| e.into_inner()).window as _)
    }

    /// Does what scripts asked for, and passes on what they said.
    fn follow(&mut self) {
        let Some(page) = &mut self.page else { return };
        self.events.extend(page.take_log().into_iter().map(|(level, text)| Event::Console { level, text }));
        let consent = self.input.is_some_and(|i| i.elapsed() < CONSENT);
        let asks = page.follow(consent);
        if page.is_live() {
            let title = page.title();
            if title != self.title {
                self.title = title.clone();
                self.events.push_back(Event::TitleChanged(title));
            }
        }
        self.fetch_parts();
        let page_id = self.page_id;
        for ask in asks {
            // The rest was for a page that is gone.
            if self.page_id != page_id {
                break;
            }
            let from = self.page.as_ref().map(|p| p.url.clone());
            match ask {
                Ask::Act(action, elsewhere) => self.act(action, elsewhere, from),
                Ask::Away { visit, from, elsewhere } => {
                    if consent || !visit.own && !elsewhere {
                        self.act(Action::Go(visit), elsewhere, Some(from));
                    }
                }
                Ask::Menu(page, node) => self.menu = Some((page, node)),
                Ask::Files(page, node) => self.ask_files(page, node),
                Ask::Steer { .. } => {}
                Ask::Go { url, replace } => {
                    let kind = if replace { Kind::Replace } else { Kind::New };
                    let here = from.as_ref().is_some_and(|f| f.same_page(&url) && (url.fragment.is_some() || f.fragment.is_some()));
                    if here { self.move_within(url, kind) } else { self.visit(Visit::to(url), from, kind) }
                }
                Ask::Open(url) if consent => self.events.push_back(Event::NewViewRequested(url.to_string())),
                Ask::Open(_) => {}
                Ask::Reload => self.reload(),
                Ask::Travel(by) => {
                    if let Some(index) = self.history.step(by) {
                        self.travel(index);
                    }
                }
                Ask::Push { url, state, replace } => {
                    self.save_scroll();
                    if let Some(here) = self.history.current().cloned() {
                        let changed = here.url != url;
                        self.history.commit(if replace { Kind::Replace } else { Kind::New }, Entry { url: url.clone(), state: Some(state), ..here });
                        if changed || !replace {
                            self.events.push_back(Event::AddressChanged(url.to_string()));
                        }
                    }
                }
                Ask::Copy(text) => {
                    let _ = set_clipboard(self.handle(), &text);
                }
            }
        }
        let length = self.history.len();
        if let Some(page) = &mut self.page {
            page.set_history(length);
        }
    }

    /// Goes to another place on the same page.
    fn move_within(&mut self, url: Url, kind: Kind) {
        let Some(here) = self.history.current().cloned() else { return };
        self.cancel_navigation();
        self.save_scroll();
        self.aim = Some(url.anchor().map_or(Aim::Place((0.0, 0.0)), Aim::Anchor));
        self.history.commit(kind, Entry { url: url.clone(), state: None, ..here });
        self.events.push_back(Event::AddressChanged(url.to_string()));
        if let Some(page) = &mut self.page {
            page.moved_to(url, None, true);
        }
        self.update();
    }

    fn go(&mut self, url: Url, kind: Kind) {
        self.visit(Visit::to(url), None, kind);
    }

    /// `from` is the page that leads there, if it was not the person using the view.
    fn visit(&mut self, visit: Visit, from: Option<Url>, kind: Kind) {
        let Visit { url, post, .. } = visit;
        let here = self.history.current().is_some_and(|e| kind == Kind::New && post.is_none() && e.url.same_page(&url));
        if here && url.anchor().is_some() {
            return self.move_within(url, Kind::New);
        }
        self.cancel_navigation();
        self.last_id += 1;
        let (id, cancel) = (self.last_id, Arc::<AtomicBool>::default());
        self.navigation = Some(Navigation { id, url: url.clone(), kind, from: from.clone(), cancel: cancel.clone(), post: post.is_some() });
        self.events.push_back(Event::Started(url.to_string()));
        let mailbox = self.mailbox.clone();
        // Whoever loads a page again wants to know what is new.
        let fresh = from.is_none() && kind == Kind::Replace;
        let mut request = Request { cancel, from, visit: true, fresh, keep: Keep::Files, ..Request::new(url) };
        if let Some((content, body)) = post {
            request.method = "POST".into();
            request.headers.push(("Content-Type".into(), content));
            request.body = Some(body);
        }
        loader().load(request, move |result| self::post(&mailbox, Delivery::Page { navigation: id, result }));
    }

    fn travel(&mut self, index: usize) {
        let Some(entry) = self.history.get(index).cloned() else { return };
        // Between places on one page, nothing has to be loaded.
        if self.page.is_some() && self.history.current().is_some_and(|e| e.page == entry.page) {
            self.cancel_navigation();
            self.save_scroll();
            self.aim = Some(Aim::Place(entry.scroll));
            self.events.push_back(Event::AddressChanged(entry.url.to_string()));
            self.history.commit(Kind::Go(index), entry.clone());
            if let Some(page) = &mut self.page {
                page.moved_to(entry.url, entry.state.as_deref(), true);
            }
            self.update();
            return;
        }
        match entry.html {
            Some(html) => self.show_html(html, entry.url, Kind::Go(index)),
            None => self.go(entry.url, Kind::Go(index)),
        }
    }

    fn reload(&mut self) {
        self.save_scroll();
        let Some(entry) = self.history.current().cloned() else { return };
        match entry.html {
            Some(html) => self.show_html(html, entry.url, Kind::Replace),
            None => self.go(entry.url, Kind::Replace),
        }
    }

    fn cancel_navigation(&mut self) {
        if let Some(navigation) = self.navigation.take() {
            navigation.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn stop(&mut self) {
        let was_loading = self.navigation.is_some() || !self.finished;
        self.cancel_navigation();
        self.page_cancel.store(true, Ordering::Relaxed);
        // What scripts ask for from now on is something new.
        self.page_cancel = Arc::default();
        (self.missing, self.round, self.finished) = (0, self.round + 1, true);
        self.shown = self.page.is_some();
        if was_loading {
            self.events.push_back(Event::Finished);
        }
    }

    fn save_scroll(&mut self) {
        if let Some(page) = &self.page {
            self.history.save_scroll(page.scroll());
        }
    }

    /// What measures and draws the text of the page that comes now.
    fn new_text(&mut self) -> Rc<DirectWrite> {
        let text = DirectWrite::for_page(&self.text);
        self.surface.set_text(text.clone());
        text
    }

    fn show_html(&mut self, html: Rc<str>, url: Url, kind: Kind) {
        self.cancel_navigation();
        self.events.push_back(Event::Started(url.to_string()));
        let page = Page::with_scripts(&html, url, self.new_text(), self.window(), self.scale());
        self.commit(page, kind, Some(html), None);
    }

    fn arrived(&mut self, id: u64, result: std::result::Result<Response, LoadError>) {
        // An answer to a question nobody asks any more.
        let Some(navigation) = self.navigation.take_if(|n| n.id == id) else { return };
        let result = match result {
            Err(LoadError::Cancelled) => return,
            // Everything stays as it is.
            Err(LoadError::Download(file)) => {
                self.offer(file);
                return self.events.extend(self.finished.then_some(Event::Finished));
            }
            Ok(r) if matches!(r.status, 204 | 205) => return self.events.extend(self.finished.then_some(Event::Finished)),
            result => result,
        };
        let (text, window, scale) = (self.new_text(), self.window(), self.scale());
        let mut html = None;
        let page = match result {
            Ok(response) => {
                // Going back to the answer to a form, or reloading it, must not send the form again.
                if navigation.post && response.url.same_page(&navigation.url) && response.content_type.to_ascii_lowercase().starts_with("text/html") {
                    html = Some(decode_text(&response.body, &response.content_type).into());
                }
                // A redirect keeps the fragment of the address that was asked for.
                let mut url = response.url.clone();
                if url.anchor().is_none() && navigation.url.anchor().is_some() {
                    let fragment = navigation.url.to_string();
                    let fragment = &fragment[fragment.find('#').unwrap_or(fragment.len())..];
                    url = Url::parse(&format!("{url}{fragment}")).unwrap_or(url);
                }
                Page::from_response(&response, url, text, window, scale)
            }
            Err(e) => {
                let reason = e.to_string();
                self.events.push_back(Event::Failed { url: navigation.url.to_string(), reason: reason.clone() });
                Page::message("This page could not be loaded", &reason, navigation.url, text, window, scale)
            }
        };
        self.commit(page, navigation.kind, html, navigation.from);
    }

    /// Tells the program about a file, unless a page overdoes it.
    fn offer(&mut self, file: Download) {
        if self.files_input != self.input {
            (self.files, self.files_input) = (0, self.input);
        }
        if self.files >= MOST_FILES {
            return file.cancel();
        }
        self.files += 1;
        self.events.push_back(Event::DownloadRequested(file));
    }

    /// Loads what is to be saved, while the page stays.
    fn fetch_file(&mut self, visit: Visit, name: String, from: Url) {
        let (mailbox, url) = (self.mailbox.clone(), visit.url.clone());
        let request = Request { from: Some(from), keep: Keep::Always(name), ..Request::new(visit.url) };
        loader().load(request, move |result| match result {
            Err(LoadError::Download(file)) => post(&mailbox, Delivery::File(file)),
            Err(e) => post(&mailbox, Delivery::NoFile { url, reason: e.to_string() }),
            Ok(_) => {}
        });
    }

    fn ask_files(&mut self, page: u64, node: NodeId) {
        let wish = self.page.as_ref().and_then(|p| p.find(page)).map(|p| p.wish(node));
        let Some(wish) = wish.filter(|_| !self.choosing) else { return };
        self.choosing = true;
        let mailbox = self.mailbox.clone();
        crate::choose::choose(self.handle(), wish, move |paths| post(&mailbox, Delivery::Chosen { page, node, paths }));
    }

    /// The new page takes the place of the old one.
    fn commit(&mut self, page: Page, kind: Kind, html: Option<Rc<str>>, from: Option<Url>) {
        if let Some(old) = &mut self.page {
            old.leave();
        }
        self.last_id += 1;
        let old = match kind {
            Kind::New => None,
            Kind::Replace => self.history.current(),
            Kind::Go(index) => self.history.get(index),
        };
        if let Some(old) = old.filter(|e| e.url.same_page(&page.url)).map(|e| e.page) {
            self.history.renew(old, self.last_id);
        }
        let scroll = match kind {
            Kind::New => None,
            Kind::Replace => self.history.current().map(|e| e.scroll),
            Kind::Go(index) => self.history.get(index).map(|e| e.scroll),
        };
        if kind != Kind::Replace {
            self.save_scroll();
        }
        let url = page.url.clone();
        self.aim = scroll.map(Aim::Place).or_else(|| url.anchor().map(Aim::Anchor));
        self.history.commit(kind, Entry { url: url.clone(), scroll: scroll.unwrap_or_default(), html, page: self.last_id, state: None });
        self.page_cancel.store(true, Ordering::Relaxed);
        self.page_cancel = Arc::default();
        self.page_id = self.last_id;
        (self.missing, self.finished) = (0, false);
        self.title = page.title();
        self.page = Some(page);
        // What the old one took would hardly be used again.
        dust_memory::trim();
        (self.shown, self.told) = (false, false);
        self.since = Instant::now();
        self.drag = Drag::None;
        self.events.push_back(Event::AddressChanged(url.to_string()));
        self.events.push_back(Event::TitleChanged(self.title.clone()));
        self.start_scripts(from);
        self.fetch_parts();
        self.settle();
    }

    fn start_scripts(&mut self, from: Option<Url>) {
        let (screen, window) = (self.screen(), self.handle());
        let Some(page) = &mut self.page else { return };
        let name = if page.url.host.is_empty() { "This page".to_string() } else { page.url.host.clone() };
        let dialog: Dialog = Rc::new(move |question, text| crate::dialog::show(window, &format!("{name} says"), question, text));
        // As much as the server was told, too.
        let referrer = from.map_or(String::new(), |f| referrer(&f, &page.url));
        page.start_scripts(Surroundings { dialog: Some(dialog), session: self.session.clone(), referrer, history: self.history.len(), screen: Some(screen), slice: Some(SLICE) });
    }

    fn fetch_parts(&mut self) {
        let Some(page) = &mut self.page else { return };
        for wanted in page.take_wanted() {
            let (mailbox, id) = (self.mailbox.clone(), self.page_id);
            let mut request = wanted.request(&page.url);
            let round = wanted.holds_up().then_some(self.round);
            if round.is_some() {
                self.missing += 1;
                request.cancel = self.page_cancel.clone();
            }
            loader().load(request, move |result| {
                let result = match result {
                    Err(LoadError::Download(file)) => {
                        let nothing = Response { url: file.url().clone(), status: 204, content_type: String::new(), headers: Vec::new(), body: Vec::new() };
                        post(&mailbox, Delivery::File(file));
                        Ok(nothing)
                    }
                    result => result,
                };
                post(&mailbox, Delivery::Part { page: id, round, loaded: wanted.finish(result.map_err(|e| e.to_string())) });
            });
        }
    }

    /// Shows the page as soon as it is worth showing, and notices when it is complete.
    fn settle(&mut self) {
        if !self.shown && self.page.as_ref().is_some_and(|p| !p.is_waiting_for_styles() && (!p.is_waiting_for_scripts() || self.since.elapsed() >= HASTE)) {
            self.shown = true;
        }
        if self.shown && !self.page.as_ref().is_some_and(|p| p.is_paused()) {
            // Laying the page out can bring up more to load.
            if self.missing == 0 {
                self.update();
            }
            if self.missing == 0 && self.navigation.is_none() {
                if let Some(page) = &mut self.page {
                    page.finish_loading();
                    if page.is_paused() {
                        return;
                    }
                }
                self.fetch_parts();
                if self.missing > 0 || self.page.as_ref().is_some_and(|p| !p.is_whole()) {
                    return;
                }
                if !std::mem::replace(&mut self.finished, true) {
                    self.events.push_back(Event::Finished);
                    self.aim = None;
                }
            }
        }
    }

    /// Takes in what was loaded. Says whether there is more, for which there was no time.
    fn deliver(&mut self) -> bool {
        let start = Instant::now();
        while start.elapsed() < SLICE {
            let letter = self.mailbox.lock().unwrap_or_else(|e| e.into_inner()).letters.pop_front();
            match letter {
                None => return false,
                Some(Delivery::Page { navigation, result }) => self.arrived(navigation, result),
                Some(Delivery::Part { page, round, loaded }) if page == self.page_id => {
                    if let Some(page) = &mut self.page {
                        page.receive(loaded);
                    }
                    if round == Some(self.round) {
                        self.missing = self.missing.saturating_sub(1);
                    }
                    self.fetch_parts();
                    self.settle();
                }
                Some(Delivery::Part { .. }) => {}
                Some(Delivery::File(file)) => self.offer(file),
                Some(Delivery::NoFile { url, reason }) => self.events.push_back(Event::Failed { url: url.to_string(), reason }),
                Some(Delivery::Saved(file, progress)) => self.events.push_back(Event::DownloadProgress(file, progress)),
                Some(Delivery::Chosen { page, node, paths }) => {
                    self.choosing = false;
                    let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
                    if let Some(page) = inner!(self, page) {
                        page.put_files(node, &paths);
                    }
                }
            }
        }
        true
    }

    // Drawing

    /// Brings the page up to date with everything that changed.
    fn update(&mut self) {
        let (window, scale) = (self.window(), self.scale());
        let Some(page) = &mut self.page else { return };
        page.resize(window, scale);
        if !page.is_stale() && self.aim.is_none() {
            return;
        }
        page.update();
        match &self.aim {
            Some(Aim::Place(place)) => {
                page.scroll_to(*place);
            }
            Some(Aim::Anchor(name)) => {
                if let Some(y) = page.anchor(name) {
                    page.scroll_to((0.0, y));
                }
            }
            None => {}
        }
        // While more is on its way, the place may still move.
        if self.missing == 0 {
            self.aim = None;
        }
        self.fetch_parts();
    }

    fn draw(&mut self) {
        if !self.shown {
            return;
        }
        let start = Instant::now();
        self.update();
        let took = start.elapsed();
        self.next_draw = (took > HARD).then(|| start + took + (took * 3).min(Duration::from_millis(250)));
        if !std::mem::replace(&mut self.told, true) {
            self.events.push_back(Event::Shown);
        }
        let Some(page) = &self.page else { return };
        let grabbed = if let Drag::Bar { node, vertical, .. } = self.drag { Some((self.grip, node, vertical)) } else { None };
        let surface = &mut self.surface;
        page.show(&Look { active: self.active, lit: self.lit, bars: true, grabbed }, &mut |frame| {
            // Nothing can be done here about a picture that fails; the next one may well work.
            let _ = surface.draw(frame);
        });
    }

    fn resize(&mut self, size: (u32, u32), dpi: f32) {
        (self.size, self.dpi) = (size, dpi);
        self.surface.resize(size, self.scale());
    }

    fn set_zoom(&mut self, zoom: f32) {
        if !zoom.is_finite() {
            return;
        }
        // The same part of the page stays in view.
        let at = self.page.as_ref().map_or(0.0, |p| p.scroll().1 / p.size().1.max(1.0));
        self.zoom = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        self.surface.resize(self.size, self.scale());
        self.update();
        if let Some(page) = &mut self.page {
            page.scroll_to((page.scroll().0, at * page.size().1));
        }
    }

    fn step_zoom(&mut self, closer: bool) {
        let zoom = self.zoom;
        let next = if closer { ZOOMS.iter().find(|&&z| z > zoom + 0.01) } else { ZOOMS.iter().rev().find(|&&z| z < zoom - 0.01) };
        if let Some(&next) = next {
            self.set_zoom(next);
        }
    }

    // Input

    /// The page that the keyboard is on.
    fn active(&mut self) -> Option<&mut Page> {
        let id = self.page.as_ref()?.active();
        self.page.as_mut()?.find_mut(id)
    }

    /// The page that the mouse is over, and where it is on that one.
    fn under(&self, m: &Mouse) -> (u64, Mouse) {
        let (id, at) = self.page.as_ref().map_or((0, m.at), |p| p.under(m.at));
        (id, Mouse { at, ..*m })
    }

    /// The page where the button went down, and where the mouse is as seen from there.
    fn held(&self, m: &Mouse) -> (u64, Mouse) {
        let at = self.page.as_ref().and_then(|p| p.place_in(self.grip, m.at)).unwrap_or(m.at);
        (self.grip, Mouse { at, ..*m })
    }

    fn scroll_by(&mut self, at: Option<(f32, f32)>, by: (f32, f32)) {
        self.update();
        self.aim = None;
        if let Some(page) = &mut self.page {
            match at {
                Some(at) => page.scroll_at(at, by),
                None => page.scroll_active(by),
            };
        }
        self.look();
    }

    /// Notices what is under the mouse.
    fn look(&mut self) {
        self.update();
        let Some(page) = &mut self.page else { return };
        let on_bar = |page: &Page, (x, y): (f32, f32)| page.bars().iter().any(|b| b.track.contains(x, y));
        let at = self.mouse.filter(|&m| self.drag == Drag::None && !on_bar(page, m));
        if matches!(self.drag, Drag::None) {
            page.hover(at);
            self.cursor = at.map_or(Cursor::Default, |at| page.cursor(at));
            let link = at.and_then(|at| page.link_at(at)).map(|(url, _)| url.to_string());
            if link != self.link {
                self.link = link.clone();
                self.events.push_back(Event::LinkHovered(link));
            }
        }
    }

    fn mouse_move(&mut self, m: &Mouse) {
        self.mouse = Some(m.at);
        let (id, m) = if self.drag == Drag::None { self.under(m) } else { self.held(m) };
        let at = m.at;
        if !matches!(self.drag, Drag::Bar { .. }) {
            let old = std::mem::replace(&mut self.over, id);
            if old != id && let Some(page) = &mut self.page {
                page.tell_crossing(old, id, &Mouse { at: self.mouse.unwrap_or(at), ..m });
            }
            if let Some(page) = inner!(self, id) {
                page.tell_mouse("move", &m);
            }
        }
        match self.drag {
            Drag::Press { x, y } if (at.0 - x).abs() + (at.1 - y).abs() > 4.0 => {
                self.drag = Drag::Select;
                self.cursor = Cursor::Text;
                if let Some(page) = inner!(self, id) {
                    page.start_selection((x, y));
                    page.extend_selection(at);
                }
            }
            Drag::Press { .. } | Drag::Double | Drag::Held => {}
            Drag::Select => {
                if let Some(page) = inner!(self, id) {
                    page.extend_selection(at);
                }
            }
            Drag::Field => {
                if let Some(page) = inner!(self, id) {
                    page.drag_caret(at);
                }
            }
            Drag::Bar { node, vertical, grab } => {
                self.aim = None;
                if let Some(page) = inner!(self, id) {
                    page.drag_bar(node, vertical, if vertical { at.1 } else { at.0 } - grab);
                }
            }
            Drag::None => self.look(),
        }
    }

    fn mouse_down(&mut self, m: &Mouse) {
        self.update();
        (self.mouse, self.input, self.clicks) = (Some(m.at), Some(Instant::now()), m.count);
        let (id, m) = &self.under(m);
        let (at, extend) = (m.at, m.shift);
        self.grip = *id;
        let Some(page) = inner!(self, *id) else { return };
        // The bars inside the page lie under the page's own.
        if let Some(bar) = page.bars().into_iter().rev().find(|b| b.track.contains(at.0, at.1)) {
            let along = |r: &Rect| if bar.vertical { (r.y, r.height) } else { (r.x, r.width) };
            let (mouse, (thumb, size)) = (if bar.vertical { at.1 } else { at.0 }, along(&bar.thumb));
            if bar.thumb.contains(at.0, at.1) {
                self.drag = Drag::Bar { node: bar.node, vertical: bar.vertical, grab: mouse - thumb };
            } else {
                // A page further, or back.
                self.drag = Drag::Bar { node: bar.node, vertical: bar.vertical, grab: size / 2.0 };
                self.aim = None;
                page.drag_bar(bar.node, bar.vertical, mouse - size / 2.0);
            }
            return;
        }
        self.lit = true;
        self.pressed = page.element_at(at);
        if page.tell_mouse("down", m) {
            self.drag = Drag::Held;
            return;
        }
        // The page may be another one by now.
        if let Some(all) = &mut self.page {
            all.focus_in(*id);
        }
        let Some(page) = inner!(self, *id) else { return };
        page.update();
        let field = page.press(at, extend);
        page.tell_focus();
        if m.count > 1 {
            page.select_word(at);
            self.drag = Drag::Double;
            return;
        }
        if field {
            self.drag = Drag::Field;
            return;
        }
        if extend && page.selection().is_some() {
            page.extend_selection(at);
            self.drag = Drag::Select;
        } else {
            page.clear_selection();
            self.drag = Drag::Press { x: at.0, y: at.1 };
        }
    }

    fn mouse_up(&mut self, m: &Mouse) {
        let m = &Mouse { count: self.clicks, ..*m };
        self.input = Some(Instant::now());
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        let (id, m) = &self.held(m);
        let page = inner!(self, *id);
        let live = page.as_ref().is_some_and(|p| p.is_live());
        if live && !matches!(drag, Drag::None | Drag::Bar { .. }) {
            self.release(*id, m, drag);
        } else if matches!(drag, Drag::Press { .. }) || drag == Drag::Double && page.is_some_and(|p| p.link_at(m.at).is_none()) {
            self.click(*id, m, m.ctrl);
        }
        self.look();
    }

    /// The same for pages with scripts, which hear of clicks everywhere.
    fn release(&mut self, id: u64, m: &Mouse, drag: Drag) {
        let Some(page) = inner!(self, id) else { return };
        page.tell_mouse("up", m);
        page.update();
        // Selecting text that has a link in it does not follow the link.
        let same = page.element_at(m.at) == self.pressed && (drag != Drag::Select || page.target_at(m.at).is_none());
        if same {
            page.tell_click(m, m.ctrl);
            if m.count == 2 {
                page.tell_mouse("dblclick", m);
            }
        }
        page.tell_focus();
    }

    /// Another button than the first went down or up. Says whether scripts took care of it.
    fn other_button(&mut self, m: &Mouse, down: bool) -> bool {
        self.input = Some(Instant::now());
        self.update();
        let (id, m) = &self.under(m);
        let Some(page) = inner!(self, *id) else { return false };
        if down {
            self.pressed = page.element_at(m.at);
            return page.tell_mouse("down", m);
        }
        page.tell_mouse("up", m);
        if m.button == 2 {
            return page.tell_mouse("contextmenu", m);
        }
        if !page.is_live() || page.element_at(m.at) == self.pressed {
            self.click(*id, m, true);
        }
        false
    }

    fn click(&mut self, id: u64, m: &Mouse, elsewhere: bool) {
        let at = m.at;
        self.update();
        let Some(page) = inner!(self, id) else { return };
        if page.is_live() {
            return page.tell_click(m, elsewhere);
        }
        let Some(target) = page.target_at(at) else { return };
        // The middle button is only for links.
        if elsewhere && page.link_at(at).is_none() {
            return;
        }
        let action = page.activate(target);
        page.ask_in(id, Ask::Act(action, elsewhere));
    }

    /// Does what the page asks for.
    fn act(&mut self, action: Action, elsewhere: bool, from: Option<Url>) {
        let visit = match action {
            Action::Go(visit) => visit,
            Action::Refused => {
                unsafe {
                    let _ = MessageBeep(MB_OK);
                }
                return;
            }
            Action::Menu(_) | Action::Files(_) | Action::Nothing => return,
        };
        let Some(from) = from else { return };
        if let Some(name) = visit.save.clone() {
            if may_load(&from, &visit.url) {
                self.fetch_file(visit, name, from);
            }
            return;
        }
        let (url, own) = (visit.url.clone(), visit.own);
        match url.scheme.as_str() {
            "http" | "https" | "file" | "about" => {
                if !may_load(&from, &url) {
                    return;
                }
                // What a form sends goes along only in this view; there, an address is all there is.
                if (own || elsewhere) && visit.post.is_none() {
                    self.events.push_back(Event::NewViewRequested(url.to_string()));
                } else {
                    self.visit(visit, Some(from), Kind::New);
                }
            }
            // Pages posing as others would be easy to make with these.
            "data" | "javascript" | "blob" | "vbscript" => {}
            _ => self.events.push_back(Event::ExternalLink(url.to_string())),
        }
    }

    /// Changes something in the field with the focus.
    fn edit(&mut self, data: Option<&str>, kind: &str, change: impl FnOnce(&mut Page) -> bool) -> bool {
        (self.lit, self.input) = (true, Some(Instant::now()));
        self.update();
        self.active().is_some_and(|p| p.edit_with(data, kind, change))
    }

    /// Keys that mean something else where the focus is than on the rest of the page.
    fn field_key(&mut self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        if key == VK_TAB && !ctrl {
            if let Some(page) = &mut self.page {
                page.tab(shift);
            }
            self.lit = true;
            return true;
        }
        let Some(page) = self.active() else { return false };
        let id = page.id();
        let Some(node) = page.focused() else { return false };
        if !page.is_editing() {
            let action = match key {
                VK_RETURN => page.enter(),
                VK_SPACE if page.is_control(node) => page.press_key(node),
                VK_UP | VK_LEFT if page.step_choice(true) => return true,
                VK_DOWN | VK_RIGHT if page.step_choice(false) => return true,
                _ => return false,
            };
            page.ask_in(id, Ask::Act(action, ctrl));
            return true;
        }
        let movement = match key {
            VK_LEFT if ctrl => Move::WordLeft,
            VK_RIGHT if ctrl => Move::WordRight,
            VK_LEFT => Move::Left,
            VK_RIGHT => Move::Right,
            VK_UP => Move::Up,
            VK_DOWN => Move::Down,
            VK_HOME if ctrl => Move::Start,
            VK_END if ctrl => Move::End,
            VK_HOME => Move::LineStart,
            VK_END => Move::LineEnd,
            VK_BACK | VK_DELETE => {
                let (how, kind) = match (key == VK_BACK, ctrl) {
                    (true, false) => (Move::Left, "deleteContentBackward"),
                    (true, true) => (Move::WordLeft, "deleteWordBackward"),
                    (false, false) => (Move::Right, "deleteContentForward"),
                    (false, true) => (Move::WordRight, "deleteWordForward"),
                };
                self.edit(None, kind, |p| p.delete(how));
                return true;
            }
            VK_Z if ctrl => return self.edit(None, if shift { "historyRedo" } else { "historyUndo" }, |p| { p.undo(shift); true }),
            VK_Y if ctrl => return self.edit(None, "historyRedo", |p| { p.undo(true); true }),
            VK_RETURN if page.takes_lines() => return self.edit(None, "insertLineBreak", |p| { p.insert("\n"); true }),
            VK_RETURN => {
                let action = page.enter();
                page.ask_in(id, Ask::Act(action, false));
                return true;
            }
            VK_ESCAPE => {
                page.focus(None, false);
                page.tell_focus();
                return true;
            }
            // Letters come as characters; here they only must not scroll the page.
            VK_SPACE => return true,
            _ => return false,
        };
        page.move_caret(movement, shift);
        self.lit = true;
        true
    }

    /// A character was typed.
    fn character(&mut self, unit: u16) {
        let units = if (0xDC00..0xE000).contains(&unit) { vec![self.half, unit] } else { vec![unit] };
        self.half = if (0xD800..0xDC00).contains(&unit) { unit } else { 0 };
        if self.half != 0 {
            return;
        }
        let Ok(text) = String::from_utf16(&units) else { return };
        if self.mute || text.chars().any(char::is_control) {
            return;
        }
        self.input = Some(Instant::now());
        if let Some(page) = self.active() {
            let number = text.chars().next().map_or(0, |c| c as u32);
            if page.tell_key("keypress", &Key { name: text.clone(), number, ..Key::default() }) {
                return;
            }
        }
        let editing = self.active().is_some_and(|p| p.is_editing());
        if editing {
            self.edit(Some(&text), "insertText", |p| p.insert(&text));
        } else if let (Some(page), Some(letter)) = (self.active(), text.chars().next().filter(|c| !c.is_whitespace())) {
            page.find_choice(letter);
        }
    }

    /// Tells scripts about a key. Says whether nothing else should happen.
    fn told_key(&mut self, key: &Key) -> bool {
        self.input = Some(Instant::now());
        self.update();
        let Some(page) = self.active() else { return false };
        let enter = key.number == VK_RETURN.0 as u32;
        let mute = page.tell_key("keydown", key) || enter && page.tell_key("keypress", key);
        self.mute = mute;
        mute
    }

    /// Whether the key means something here.
    fn key(&mut self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        self.update();
        if self.field_key(key, ctrl, shift) {
            return true;
        }
        let page = self.active().map_or(0.0, |p| p.window().1) * 0.9;
        match key {
            VK_UP => self.scroll_by(None, (0.0, -STEP)),
            VK_DOWN => self.scroll_by(None, (0.0, STEP)),
            VK_LEFT => self.scroll_by(None, (-STEP, 0.0)),
            VK_RIGHT => self.scroll_by(None, (STEP, 0.0)),
            VK_PRIOR => self.scroll_by(None, (0.0, -page)),
            VK_NEXT => self.scroll_by(None, (0.0, page)),
            VK_SPACE => self.scroll_by(None, (0.0, if shift { -page } else { page })),
            VK_HOME => self.scroll_by(None, (0.0, -1e9)),
            VK_END => self.scroll_by(None, (0.0, 1e9)),
            VK_F5 => self.reload(),
            VK_R if ctrl => self.reload(),
            VK_ESCAPE => self.stop(),
            VK_A if ctrl => {
                self.update();
                if let Some(page) = self.active() {
                    page.select_all();
                }
            }
            VK_OEM_PLUS | VK_ADD if ctrl => self.step_zoom(true),
            VK_OEM_MINUS | VK_SUBTRACT if ctrl => self.step_zoom(false),
            VK_0 | VK_NUMPAD0 if ctrl => self.set_zoom(1.0),
            _ => return false,
        }
        true
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

unsafe extern "system" fn window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let link = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Weak<Inner>;
        if link.is_null() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let inner = (*link).upgrade();
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            drop(Box::from_raw(link));
            // The parent went away first; what is left of the view does nothing any more.
            if let Some(inner) = inner {
                inner.window.set(HWND::default());
                if let Ok(mut state) = inner.state.try_borrow_mut() {
                    close(&state.mailbox);
                    state.surface.forget_target();
                }
            }
            return DefWindowProcW(window, message, wparam, lparam);
        }
        let Some(inner) = inner else { return DefWindowProcW(window, message, wparam, lparam) };
        // Some calls send messages at once. None is made while the state is in use, but should
        // that ever happen, the message is left out rather than bringing down the program.
        if inner.state.try_borrow_mut().is_err() {
            return DefWindowProcW(window, message, wparam, lparam);
        }
        DustView(inner).handle(window, message, wparam, lparam).unwrap_or_else(|| DefWindowProcW(window, message, wparam, lparam))
    }
}

impl DustView {
    /// Handles a message, or leaves it to Windows.
    unsafe fn handle(&self, window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        let state = &self.0.state;
        let scale = state.borrow().scale();
        let coordinates = || ((lparam.0 & 0xffff) as i16 as i32, ((lparam.0 >> 16) & 0xffff) as i16 as i32);
        let place = |(x, y): (i32, i32)| (x as f32 / scale, y as f32 / scale);
        // The mouse, with the button that the message is about.
        let mouse = |button: u8, count: u32| {
            let held = |bit: usize, value: u8| if wparam.0 & bit != 0 { value } else { 0 };
            Mouse { at: place(coordinates()), button, buttons: held(1, 1) | held(2, 2) | held(0x10, 4), count, ctrl: wparam.0 & 8 != 0, shift: wparam.0 & 4 != 0, alt: is_down(VK_MENU) }
        };
        unsafe {
            match message {
                WM_PAINT => {
                    let mut paint = PAINTSTRUCT::default();
                    BeginPaint(window, &mut paint);
                    state.borrow_mut().draw();
                    let _ = EndPaint(window, &paint);
                    self.set_alarm();
                    self.tell();
                }
                // Drawing covers everything; before there is a page, Windows paints it white.
                WM_ERASEBKGND if state.borrow().shown => return Some(LRESULT(1)),
                WM_ERASEBKGND => return None,
                WM_SIZE | WM_DPICHANGED_AFTERPARENT => {
                    let mut rect = RECT::default();
                    let _ = GetClientRect(window, &mut rect);
                    let size = ((rect.right - rect.left).max(1) as u32, (rect.bottom - rect.top).max(1) as u32);
                    let dpi = GetDpiForWindow(window).max(1) as f32 / 96.0;
                    self.change(|s| s.resize(size, dpi));
                }
                DELIVERED => {
                    let shown = state.borrow().shown;
                    let more = state.borrow_mut().deliver();
                    let redraw = shown != state.borrow().shown;
                    self.after(redraw);
                    if more {
                        let _ = UpdateWindow(window);
                        let _ = PostMessageW(Some(window), DELIVERED, WPARAM(0), LPARAM(0));
                    }
                }
                WM_TIMER if wparam.0 == TIMER_SHOW => {
                    let _ = KillTimer(Some(window), TIMER_SHOW);
                    {
                        let s = &mut *state.borrow_mut();
                        s.shown = s.page.is_some();
                    }
                    self.after_change();
                }
                NEXT => {
                    // One that was asked for before may come early.
                    if state.borrow().alarm.is_some_and(|a| a <= Instant::now()) {
                        self.run_scripts();
                        // Messages like this one come before drawing, and would keep it waiting.
                        let _ = UpdateWindow(window);
                    }
                }
                WM_TIMER if wparam.0 == TIMER_DRAW => {
                    let _ = KillTimer(Some(window), TIMER_DRAW);
                    let _ = InvalidateRect(Some(window), None, false);
                }
                WM_TIMER if wparam.0 == TIMER_SCRIPT => {
                    let _ = KillTimer(Some(window), TIMER_SCRIPT);
                    self.run_scripts();
                }
                WM_TIMER if wparam.0 == TIMER_SCROLL => self.change(|s| {
                    // Selecting past the edge scrolls on.
                    if let (Drag::Select, Some(at)) = (s.drag, s.mouse) {
                        let (id, Mouse { at: (x, y), .. }) = s.held(&Mouse { at, ..Mouse::default() });
                        let Some(page) = inner!(s, id) else { return };
                        let height = page.window().1;
                        let by = if y < 0.0 { y } else { (y - height).max(0.0) };
                        if by != 0.0 {
                            let (left, top) = page.scroll();
                            page.scroll_to((left, top + by.clamp(-60.0, 60.0)));
                            page.extend_selection((x, y.clamp(0.0, height)));
                        }
                    }
                }),
                WM_MOUSEMOVE => {
                    let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut leave);
                    let m = mouse(0, 0);
                    let idle = {
                        let s = &mut *state.borrow_mut();
                        s.mouse_move(&m);
                        s.drag == Drag::None && s.page.as_ref().is_none_or(|p| !p.is_stale())
                    };
                    self.after(!idle);
                }
                WM_MOUSELEAVE => self.change(|s| {
                    s.mouse = None;
                    let over = std::mem::take(&mut s.over);
                    if let Some(page) = &mut s.page {
                        page.tell_crossing(over, 0, &Mouse::default());
                        page.tell_leave();
                    }
                    s.look();
                }),
                OPEN_MENU => self.open_menu(),
                WM_SETFOCUS | WM_KILLFOCUS => {
                    let active = message == WM_SETFOCUS;
                    if active {
                        SetTimer(Some(window), TIMER_BLINK, GetCaretBlinkTime().clamp(200, 5000), None);
                    } else {
                        let _ = KillTimer(Some(window), TIMER_BLINK);
                    }
                    self.change(|s| (s.active, s.lit) = (active, true));
                }
                WM_TIMER if wparam.0 == TIMER_BLINK => {
                    let blinks = {
                        let s = &mut *state.borrow_mut();
                        s.lit = !s.lit;
                        s.shown && s.active().is_some_and(|p| p.is_editing())
                    };
                    if blinks {
                        let _ = InvalidateRect(Some(window), None, false);
                    }
                }
                WM_CHAR => self.change(|s| s.character(wparam.0 as u16)),
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    let _ = SetFocus(Some(window));
                    SetCapture(window);
                    SetTimer(Some(window), TIMER_SCROLL, 50, None);
                    self.change(|s| s.mouse_down(&mouse(0, if message == WM_LBUTTONDOWN { 1 } else { 2 })));
                }
                WM_LBUTTONUP => {
                    self.change(|s| s.mouse_up(&mouse(0, 1)));
                    let _ = KillTimer(Some(window), TIMER_SCROLL);
                    let _ = ReleaseCapture();
                }
                WM_CAPTURECHANGED => {
                    let _ = KillTimer(Some(window), TIMER_SCROLL);
                    self.change(|s| s.drag = Drag::None);
                }
                WM_MBUTTONDOWN | WM_MBUTTONUP => {
                    self.change(|s| s.other_button(&mouse(1, 1), message == WM_MBUTTONDOWN));
                }
                WM_RBUTTONDOWN | WM_RBUTTONUP => {
                    // Otherwise the program may show a menu of its own.
                    if !self.change(|s| s.other_button(&mouse(2, 1), message == WM_RBUTTONDOWN)) {
                        return None;
                    }
                }
                WM_XBUTTONUP => {
                    if (wparam.0 >> 16) & 0xffff == 1 { self.back() } else { self.forward() };
                    return Some(LRESULT(1));
                }
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                    let turned = ((wparam.0 >> 16) & 0xffff) as i16 as f32 / WHEEL_DELTA as f32;
                    let (x, y) = coordinates();
                    let mut point = POINT { x, y };
                    let _ = ScreenToClient(window, &mut point);
                    let at = place((point.x, point.y));
                    self.change(|s| {
                        let sideways = message == WM_MOUSEHWHEEL || is_down(VK_SHIFT);
                        let by = if sideways { (if message == WM_MOUSEHWHEEL { turned } else { -turned } * 100.0, 0.0) } else { (0.0, -turned * 100.0) };
                        let m = Mouse { at, ..mouse(0, 0) };
                        let (id, inside) = s.under(&m);
                        if !m.ctrl && inner!(s, id).is_some_and(|p| p.tell_wheel(&inside, by)) {
                            return;
                        }
                        if message == WM_MOUSEHWHEEL {
                            s.scroll_by(Some(at), (turned * 100.0, 0.0));
                        } else if is_down(VK_CONTROL) {
                            s.step_zoom(turned > 0.0);
                        } else if is_down(VK_SHIFT) {
                            s.scroll_by(Some(at), (-turned * 100.0, 0.0));
                        } else {
                            s.scroll_by(Some(at), (0.0, -turned * 100.0));
                        }
                    });
                }
                WM_KEYDOWN => {
                    let (key, ctrl) = (VIRTUAL_KEY(wparam.0 as u16), is_down(VK_CONTROL));
                    if self.change(|s| s.told_key(&keys::read(key, lparam.0))) {
                        return Some(LRESULT(0));
                    }
                    if ctrl && (key == VK_C || key == VK_INSERT) {
                        self.copy();
                    } else if ctrl && key == VK_X {
                        self.cut();
                    } else if ctrl && key == VK_V || key == VK_INSERT && is_down(VK_SHIFT) {
                        self.paste();
                    } else if !self.change(|s| s.key(key, ctrl, is_down(VK_SHIFT))) {
                        return None;
                    }
                }
                WM_KEYUP => {
                    let key = keys::read(VIRTUAL_KEY(wparam.0 as u16), lparam.0);
                    self.change(|s| s.active().is_some_and(|p| p.tell_key("keyup", &key)));
                }
                WM_SYSKEYDOWN if wparam.0 as u16 == VK_LEFT.0 => {
                    self.back();
                }
                WM_SYSKEYDOWN if wparam.0 as u16 == VK_RIGHT.0 => {
                    self.forward();
                }
                WM_GETDLGCODE => return Some(LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS | DLGC_WANTTAB) as isize)),
                WM_SETCURSOR if (lparam.0 & 0xffff) as u32 == HTCLIENT => {
                    let name = match state.borrow().cursor {
                        Cursor::Pointer => IDC_HAND,
                        Cursor::Text => IDC_IBEAM,
                        Cursor::Move => IDC_SIZEALL,
                        Cursor::NotAllowed => IDC_NO,
                        Cursor::Wait => IDC_WAIT,
                        Cursor::Help => IDC_HELP,
                        Cursor::Crosshair => IDC_CROSS,
                        Cursor::Auto | Cursor::Default => IDC_ARROW,
                    };
                    SetCursor(LoadCursorW(None, name).ok());
                    return Some(LRESULT(1));
                }
                _ => return None,
            }
        }
        Some(LRESULT(0))
    }
}

/// Has a window told [`NEXT`] at a time that is near. The timers of Windows only go every 16
/// milliseconds or so, which is too coarse for smooth movement.
fn wake_soon(window: HWND, at: Instant) {
    static SENDER: OnceLock<std::sync::mpsc::Sender<(isize, Instant)>> = OnceLock::new();
    let sender = SENDER.get_or_init(|| {
        let (sender, asked) = std::sync::mpsc::channel::<(isize, Instant)>();
        std::thread::spawn(move || {
            let mut waiting: Vec<(isize, Instant)> = Vec::new();
            loop {
                if waiting.is_empty() {
                    let Ok(first) = asked.recv() else { return };
                    waiting.push(first);
                }
                waiting.extend(asked.try_iter());
                let now = Instant::now();
                for (window, _) in waiting.extract_if(.., |w| w.1 <= now) {
                    // A window that is gone does not mind.
                    let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), NEXT, WPARAM(0), LPARAM(0)) };
                }
                if let Some(next) = waiting.iter().map(|w| w.1).min() {
                    std::thread::sleep((next - now).min(Duration::from_millis(3)));
                }
            }
        });
        sender
    });
    let _ = sender.send((window.0 as isize, at));
}
