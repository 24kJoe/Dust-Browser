//! Engine and window callbacks only queue events. They are handled one at a time, never nested.

use crate::shortcuts::Shortcut;
use browser_core::{Url, stores::{PageEntry, Theme}};
use serde::Deserialize;
use std::{cell::{Cell, RefCell}, collections::VecDeque};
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
    WindowDropped { window: WindowId, x: i32, y: i32 },
    UiReady(WindowId, Result<ICoreWebView2Controller>),
    UiCrashed(WindowId),
    Ui(WindowId, Command),
    TabReady(TabId, Result<ICoreWebView2Controller>),
    Started { tab: TabId, url: Option<Url> },
    Upgrade { tab: TabId, url: Url },
    UpgradeTimeout(TabId),
    Insecure { tab: TabId, url: Url },
    Loaded { tab: TabId, error_page: bool },
    Finished { tab: TabId, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS },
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
    CleanerReady(Result<ICoreWebView2Controller>),
    DataCleared(bool),
}

/// Held while the person chooses where to save the page.
pub struct SaveRequest {
    pub args: ICoreWebView2SaveAsUIShowingEventArgs,
    pub deferral: ICoreWebView2Deferral,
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
    ChromeHeight { height: i32 },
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
    /// Opens or closes the details behind the lock.
    Connection,
    NewTab,
    CloseTab { id: TabId },
    SelectTab { id: TabId },
    MoveTab { id: TabId, to: usize },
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
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}
