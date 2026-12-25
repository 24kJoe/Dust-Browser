//! Engine and window callbacks only queue events. They are handled one at a time, never nested.

use crate::{extensions::Candidate, shortcuts::Shortcut, tools::ToolsSide};
use browser_core::{Url, look::Look, media::Media, reader::Article, stores::{PageEntry, Theme}};
use serde::Deserialize;
use std::{cell::{Cell, RefCell}, collections::VecDeque, sync::Mutex};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::{PostMessageW, WM_APP}};
use windows::core::Result;

pub type TabId = usize;
pub type WindowId = usize;
pub const WM_DRAIN: u32 = WM_APP + 1;
pub const WM_ACTIVATE_EXISTING: u32 = WM_APP + 2;

pub enum Event {
    SecondLaunch { private: bool },
    ThemeChanged,
    Resized(WindowId),
    Focused(WindowId),
    CloseWindow(WindowId),
    Shortcut(WindowId, Shortcut),
    /// From a page: it may have moved to another window since it was opened.
    TabShortcut(TabId, Shortcut),
    /// The person let go of a window they were moving, with the mouse at this point on the screen.
    WindowDropped { window: WindowId, canceled: bool },
    WindowMoved { window: WindowId, mouse: windows::Win32::Foundation::POINT },
    UiReady(WindowId, Result<ICoreWebView2Controller>),
    UiCrashed(WindowId),
    Ui(WindowId, Command),
    TabReady(TabId, Result<ICoreWebView2Controller>),
    Started { tab: TabId, id: u64, url: Option<Url> },
    Upgrade { tab: TabId, url: Url },
    UpgradeTimeout(TabId),
    Insecure { tab: TabId, url: Url },
    Loaded { tab: TabId, id: u64, error_page: bool },
    Finished { tab: TabId, id: u64, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS },
    Changed(TabId),
    /// The engine's verdict on the connection of the page that is showing.
    Connection { tab: TabId, message: String },
    BadCertificate { tab: TabId, host: String },
    Permission { tab: TabId, request: PermissionRequest },
    NewWindow { tab: TabId, opener: Opener, behind: bool },
    PopupBlocked { tab: TabId, url: String },
    PageClosedItself(TabId),
    Download { tab: TabId, operation: ICoreWebView2DownloadOperation, path: String },
    DownloadChanged,
    PageCrashed(TabId),
    EngineExited,
    FindChanged,
    /// The small picture of a page, as PNG. Empty when it has none.
    Icon { tab: TabId, page: String, png: Vec<u8> },
    SavePage { tab: TabId, request: SaveRequest },
    SaveFailed(TabId),
    PopupReady(Result<ICoreWebView2Controller>),
    Popup(PopupCommand),
    /// A page was right-clicked, at this point inside its view.
    PageMenu { tab: TabId, request: MenuRequest, items: Vec<MenuItem>, x: i32, y: i32 },
    /// The readable part of a page, to show or only to know that there is one.
    Article { tab: TabId, article: Option<Article>, show: bool },
    /// Time to look for tabs that nobody has used for a while.
    Nap,
    /// Time to look whether an open menu should go.
    MenuTick,
    Slept(TabId),
    /// A hidden view that belongs to no tab, for work on the whole profile.
    HelperReady(Result<ICoreWebView2Controller>),
    /// Something was deleted from the profile, or not. The text says what it was.
    Cleared { ok: bool, what: Cleared },
    Media { tab: TabId, media: Option<Media> },
    /// The engine accepted an extension under this number, or said why not.
    ExtensionAdded(std::result::Result<String, String>),
    ExtensionRemoved { id: String, ok: bool },
    /// The button on a page that may be one of Chrome's store was pressed.
    StorePressed(TabId),
    /// A file from Chrome's store was checked and unpacked, or not.
    Fetched(std::result::Result<Candidate, String>),
    /// The engine opened or closed a window with developer tools.
    ToolsOpened(HWND),
    ToolsClosed(HWND),
}

static FETCHED: Mutex<Vec<std::result::Result<Candidate, String>>> = Mutex::new(Vec::new());

/// Runs slow work beside the program, which carries on meanwhile. The answer comes back as an event.
pub fn fetch(work: impl FnOnce() -> std::result::Result<Candidate, String> + Send + 'static) {
    let window = dispatcher().0 as isize;
    std::thread::spawn(move || {
        let answer = work();
        FETCHED.lock().unwrap_or_else(|e| e.into_inner()).push(answer);
        unsafe {
            let _ = PostMessageW(Some(HWND(window as _)), WM_DRAIN, WPARAM(0), LPARAM(0));
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cleared {
    Browsing,
    Passwords,
    Autofill,
}

/// Held while the person chooses where to save the page.
pub struct SaveRequest {
    pub args: ICoreWebView2SaveAsUIShowingEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

/// One line of the engine's own menu for a page. Without a number it is a line between groups.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub id: i32,
    pub name: String,
    pub label: String,
    pub keys: String,
    pub enabled: bool,
    pub checked: bool,
}

/// Held while the menu is open. Dropping it without a choice does nothing to the page.
pub struct MenuRequest {
    pub args: ICoreWebView2ContextMenuRequestedEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

impl MenuRequest {
    pub fn choose(self, id: i32) {
        unsafe {
            let _ = self.args.SetSelectedCommandId(id);
        }
    }
}

impl Drop for MenuRequest {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

/// Requests from the popup. `turn` says which content it was showing.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PopupCommand {
    Ready,
    Size { turn: usize, width: i32, height: i32 },
    Choose { turn: usize, id: usize },
    /// The name or colour in the popup changed.
    Edit { turn: usize, name: String, color: String },
    Close,
    /// The keyboard went to another window.
    #[serde(skip)]
    Left,
    #[serde(skip)]
    Crashed,
}

/// Held until the person answers. Dropping it without an answer denies the request.
pub struct PermissionRequest {
    pub kind: &'static str,
    pub origin: Url,
    pub args: ICoreWebView2PermissionRequestedEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

impl PermissionRequest {
    pub fn allow(self) {
        unsafe {
            let _ = self.args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
        }
    }
}

impl Drop for PermissionRequest {
    fn drop(&mut self) {
        // The state starts as "deny"; only allow() changes it.
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

/// A page waiting for the tab it opened.
pub struct Opener {
    pub args: ICoreWebView2NewWindowRequestedEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

impl Drop for Opener {
    fn drop(&mut self) {
        unsafe {
            let _ = self.args.SetHandled(true);
            let _ = self.deferral.Complete();
        }
    }
}

/// Requests from our own interface page.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Ready,
    /// How tall the toolbar is, and how wide the side panel, in screen pixels.
    ChromeHeight {
        height: i32,
        #[serde(default)]
        panel: i32,
    },
    SetLook { look: Box<Look> },
    SetBackground { picture: Option<String> },
    /// The homepage wants its picture.
    Background,
    /// Opens a side panel, or closes it if it is already open.
    Panel { name: Option<Panel> },
    ShowView { name: OwnView },
    CopyLink,
    NoticeDone,
    OpenBehind { url: String },
    RenameFavorite { url: String, title: String },
    FavoriteMenu { url: String, x: i32, y: i32 },
    FoldGroup { group: usize },
    GroupMenu { group: usize, x: i32, y: i32 },
    Media,
    MediaAction {
        id: TabId,
        action: MediaAction,
        #[serde(default)]
        value: f64,
    },
    GoToTab { id: TabId },
    SetPasswords { on: bool },
    SetAutofill { on: bool },
    ForgetPasswords,
    ForgetAutofill,
    ExtensionAdd { folder: bool },
    /// Adds the extension whose page in Chrome's store is showing.
    StoreAdd,
    OpenStore,
    ExtensionUpdate { id: String },
    ExtensionsMenu { x: i32, y: i32 },
    /// A button of the toolbar was right-clicked, or the toolbar itself.
    ToolbarMenu { name: Option<String>, x: i32, y: i32 },
    PlaceButton { name: String, to: usize },
    /// The edge of the developer tools was moved, in screen pixels.
    ToolsSize { size: i32 },
    ToolsSide { side: ToolsSide },
    ToolsClose,
    ExtensionOn { id: String, on: bool },
    ExtensionRemove { id: String },
    ExtensionOpen { id: String, page: ExtensionPage },
    ProfileMenu { x: i32, y: i32 },
    ProfileAdd { name: String, color: String, open: bool },
    ProfileEdit { id: String, name: String, color: String },
    ProfileOpen { id: String },
    ProfileStart { id: String },
    ProfileDelete { id: String },
    Go {
        text: String,
        #[serde(default)]
        new_tab: bool,
    },
    Shortcut { name: Shortcut },
    Home,
    Open { url: String },
    Back,
    Forward,
    Reload,
    Stop,
    FocusPage,
    /// Something was typed in a box at this place, in screen pixels inside the window.
    Suggest { text: String, x: i32, y: i32, width: i32 },
    /// The arrow keys moved to this suggestion.
    SuggestMark { index: usize },
    SuggestPick { index: usize },
    SuggestClose,
    /// The reader view wants its text.
    Article,
    SetSleep { on: bool },
    /// Opens or closes the details behind the lock.
    Connection,
    NewTab,
    CloseTab { id: TabId },
    SelectTab { id: TabId },
    /// Without a group its new neighbors decide. A negative one stands for none.
    MoveTab { id: TabId, to: usize, group: Option<i64> },
    /// A tab was pulled out of the row, held at this point inside the new window.
    TearTab { id: TabId, x: i32, y: i32 },
    Menu { x: i32, y: i32 },
    TabMenu { id: TabId, x: i32, y: i32 },
    TabAction { id: TabId, action: TabAction },
    CloseView,
    InsecureBack,
    InsecureContinue { url: String },
    Answer { id: usize, allow: bool },
    Find { text: String },
    FindNext,
    FindPrevious,
    FindClose,
    Library { kind: ListKind, query: String },
    Remove { kind: ListKind, entry: PageEntry },
    ClearHistory,
    SetSearch { name: String },
    SetTheme { theme: Theme },
    SetRestore { on: bool },
    SetFrequent { on: bool },
    ClearData,
    ShowDownloads,
    DownloadCancel { id: usize },
    DownloadReview { id: usize },
    DownloadOpen { id: usize },
    DownloadShow { id: usize },
    DownloadPause { id: usize },
    DownloadRemove { id: usize },
    DownloadsClear,
    DownloadsFolder,
    Minimize,
    Maximize,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabAction {
    Pin,
    Mute,
    Reload,
    Duplicate,
    Close,
    CloseOthers,
    CloseRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    History,
    Bookmarks,
    Media,
    Customize,
}

/// Those of our own pages that have no shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnView {
    Extensions,
    Profiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    Look,
    Toggle,
    Skip,
    Seek,
    Volume,
    Float,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionPage {
    Options,
    Popup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    History,
    Favorites,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static DISPATCHER: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

pub fn set_dispatcher(hwnd: HWND) {
    DISPATCHER.set(hwnd);
}

pub fn dispatcher() -> HWND {
    DISPATCHER.get()
}

pub fn post(event: Event) {
    QUEUE.with_borrow_mut(|q| q.push_back(event));
    unsafe {
        let _ = PostMessageW(Some(dispatcher()), WM_DRAIN, WPARAM(0), LPARAM(0));
    }
}

pub fn next() -> Option<Event> {
    if let Some(answer) = FETCHED.lock().unwrap_or_else(|e| e.into_inner()).pop() {
        return Some(Event::Fetched(answer));
    }
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}

pub const MENU_TIMER: usize = usize::MAX - 1;

/// Starts or stops looking after an open menu, so that nothing runs without one.
pub fn watch_menu(on: bool) {
    unsafe {
        if on {
            windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(dispatcher()), MENU_TIMER, 40, None);
        } else {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(dispatcher()), MENU_TIMER);
        }
    }
}
