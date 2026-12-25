//! Engine and window callbacks only queue events. They are handled one at a time, never nested.

use crate::{extensions::Candidate, shortcuts::Shortcut, tools::ToolsSide};
use browser_core::{Url, look::Look, media::Media, reader::Article, stores::{Choice, PageEntry, Theme}};
use serde::Deserialize;
use std::{cell::{Cell, RefCell}, collections::VecDeque, sync::Mutex};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::{Foundation::{HWND, LPARAM, WPARAM}, UI::WindowsAndMessaging::{PostMessageW, WM_APP}};
use windows::core::Result;

pub type TabId = usize;
pub type WindowId = usize;
pub const WM_DRAIN: u32 = WM_APP + 1;
pub const WM_ACTIVATE_EXISTING: u32 = WM_APP + 2;
/// Between the Dusts of several profiles. The first and the last go to a window, the other to a dispatcher.
pub const WM_TAKEN: u32 = WM_APP + 3;
pub const WM_OTHERS_GONE: u32 = WM_APP + 4;
pub const WM_COME_BACK: u32 = WM_APP + 5;

/// A profile is wanted in the place of this window of another one, perhaps with a page from there.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct Arrival {
    pub from: isize,
    pub url: Option<String>,
}

pub enum Event {
    Arrival(Arrival),
    /// The other profile shows what was wanted, in the place of this window or in one of its own.
    Taken { window: WindowId, stays: bool },
    /// A window of some profile was closed.
    OthersGone,
    /// The clipboard has something new in it.
    Copied,
    /// The only window that was left is this one.
    ComeBack(WindowId),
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
    /// The guard stopped a page from going there. The person may be asked whether they want to.
    Astray { tab: TabId, url: Url, ask: bool },
    /// Someone signed in on a page.
    Login { tab: TabId, site: String, user: String, secret: String },
    /// The page has no box for a password.
    Calm(TabId),
    /// A box for a name or a password was clicked, at this place inside the page's view.
    Field { tab: TabId, context: i64, site: String, place: [i32; 4] },
    /// The list below the box gets the keyboard, or is not wanted any more.
    FieldKeys,
    FieldLeft,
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
    /// What a page looks like now, as PNG. Empty when that didn't work.
    Picture { tab: TabId, png: Vec<u8> },
    PopupReady(Result<ICoreWebView2Controller>),
    Popup(PopupCommand),
    /// A site has something to tell.
    Notified { tab: TabId, id: usize, text: crate::engine::NoticeText },
    NoticeGone(usize),
    NoticesReady(Result<ICoreWebView2Controller>),
    Notice(NoticeCommand),
    /// A page was right-clicked, at this point inside its view.
    PageMenu { tab: TabId, request: MenuRequest, items: Vec<MenuItem>, under: Under, x: i32, y: i32 },
    /// The readable part of a page, to show or only to know that there is one.
    Article { tab: TabId, article: Option<Article>, show: bool },
    /// Time to look for tabs that nobody has used for a while.
    Nap,
    /// Time to look whether an open menu should go.
    MenuTick,
    Slept(TabId),
    /// Where a page that is about to sleep is scrolled to, if loading it again would lose nothing.
    CanGo { tab: TabId, place: Option<(i32, i32)> },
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
    Distant(Distant),
    /// How many cookies the page's site has.
    Cookies { tab: TabId, count: usize },
    SiteCleared { tab: TabId, ok: bool },
    /// A tab in focus mode was about to leave its sites.
    Strayed { tab: TabId, url: Url },
    /// The time of a focus session may be up.
    FocusTick,
    /// A file waits until the person says where it goes.
    DownloadPlace { tab: TabId, request: PlaceRequest },
    /// The engine opened or closed a window with developer tools.
    ToolsOpened(HWND),
    ToolsClosed(HWND),
}

/// What work beside the program found out.
pub enum Distant {
    /// A file from Chrome's store was checked and unpacked, or not.
    Fetched(std::result::Result<Candidate, String>),
    /// What the search engine with this address thinks someone may be typing.
    Guessed { prefix: String, text: String, words: Vec<String> },
    /// The rules against advertisements, and when they were made. None if they could not be fetched.
    Shield { shield: Option<std::sync::Arc<browser_core::shield::Shield>>, at: Option<u64> },
    /// Whether Windows knows the person. None if it cannot tell.
    Owner(Option<bool>),
}

static FROM_AFAR: Mutex<VecDeque<Distant>> = Mutex::new(VecDeque::new());

/// Tells the program something from another thread, where its own queue cannot be reached.
pub fn tell_from_afar(window: isize, news: Distant) {
    FROM_AFAR.lock().unwrap_or_else(|e| e.into_inner()).push_back(news);
    unsafe {
        let _ = PostMessageW(Some(HWND(window as _)), WM_DRAIN, WPARAM(0), LPARAM(0));
    }
}

/// Runs slow work beside the program, which carries on meanwhile. The answer comes back as an event.
pub fn fetch(work: impl FnOnce() -> std::result::Result<Candidate, String> + Send + 'static) {
    let window = dispatcher().0 as isize;
    std::thread::spawn(move || {
        tell_from_afar(window, Distant::Fetched(work()));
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

/// Held while the person chooses where one file goes.
pub struct PlaceRequest {
    pub args: ICoreWebView2DownloadStartingEventArgs,
    pub operation: ICoreWebView2DownloadOperation,
    pub path: String,
    pub deferral: ICoreWebView2Deferral,
}

impl Drop for PlaceRequest {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

/// One line of the engine's own menu for a page. Without a number it is a line between groups.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub id: i32,
    pub name: String,
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum UnderKind {
    Page,
    Picture,
    Sound,
    Video,
}

/// What is under the mouse where a menu opens.
pub struct Under {
    pub kind: UnderKind,
    pub link: Option<String>,
    pub source: Option<String>,
    pub selection: Option<String>,
    pub editable: bool,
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

/// What the cards in the corner of the screen say.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum NoticeCommand {
    Ready,
    Size { width: i32, height: i32 },
    Open { id: usize },
    Close { id: usize },
    CloseAll,
    /// Nothing more from the site this one came from.
    Off { id: usize },
    #[serde(skip)]
    Crashed,
}

/// Requests from the popup. `turn` says which content it was showing.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PopupCommand {
    Ready,
    Size {
        turn: usize,
        width: i32,
        height: i32,
        /// Left, top, right and bottom of each part that is drawn. Without any, all of it is.
        #[serde(default)]
        shape: Vec<[i32; 4]>,
    },
    Choose { turn: usize, id: usize },
    /// The name or colour in the popup changed.
    Edit { turn: usize, name: String, color: String },
    /// A focus session starts.
    Focus { turn: usize, goal: String, minutes: u32, stay: bool, hush: bool },
    /// Something is done with a download, or with all of them.
    File { turn: usize, id: usize, act: String },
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
    /// A kept group in the bookmarks bar: opens it, goes to it, or puts it away.
    KeptPress { group: usize },
    /// The mouse rests on one, or has left it.
    KeptPeek { group: usize, x: i32, y: i32 },
    KeptPeekEnd,
    /// All of them, with a search.
    KeptList { x: i32, y: i32 },
    KeptMenu { group: usize, x: i32, y: i32 },
    /// A tab was dropped on one.
    KeptTake { group: usize, id: TabId },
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
    /// Keys are being pressed for the list of shortcuts, so they do nothing else.
    KeyListen { on: bool },
    KeySet {
        name: String,
        key: u32,
        ctrl: bool,
        shift: bool,
        alt: bool,
        /// Also if another shortcut has these keys.
        #[serde(default)]
        take: bool,
    },
    KeyClear { name: String },
    /// Without a name, every one of them.
    KeyReset { name: Option<String> },
    Keys,
    /// The settings show the saved passwords.
    Passwords,
    PasswordShow { id: usize },
    PasswordCopy { id: usize },
    PasswordRemove { id: usize },
    PasswordsImport,
    /// Offers again to save passwords for this site.
    PasswordsAgain { site: String },
    /// Fetches the lists against advertisements now.
    ShieldUpdate,
    /// Blocks advertisements again on this site.
    AdsOff { host: String },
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
    /// Shows the page as narrow as on a phone or a tablet while its developer tools are open, or as wide as there is room.
    PageWidth { width: Option<i32> },
    ExtensionOn { id: String, on: bool },
    ExtensionRemove { id: String },
    ExtensionOpen { id: String, page: ExtensionPage },
    ProfileMenu { x: i32, y: i32 },
    ProfileAdd { name: String, color: String, open: bool },
    ProfileEdit { id: String, name: String, color: String },
    /// In a window of its own.
    ProfileOpen { id: String },
    /// In the place of this window.
    ProfileSwitch { id: String },
    /// The toolbar's buttons that there is no room for.
    /// Shows how notifications look.
    NoticeTry,
    /// The list of downloads below its button. `asked` when the button was pressed, and not when a download began or ended.
    FilesMenu { x: i32, y: i32, asked: bool },
    MoreMenu { names: Vec<String>, labels: Vec<String>, x: i32, y: i32 },
    PersonMenu { id: String, x: i32, y: i32 },
    ProfileStart { id: String },
    ProfileDelete { id: String },
    ProfileShortcut { id: String },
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
    SetLiveSearch { on: bool },
    /// The engine for private windows, or none to use the same one.
    SetPrivateSearch { name: Option<String> },
    /// The engine that is showing wants proof that no robot is searching, so another one is asked.
    SearchElsewhere { name: String },
    /// What to do with a command that a page put into the clipboard.
    Trap { keep: bool },
    /// Tests never touch the real clipboard.
    #[cfg(debug_assertions)]
    TestCopied { text: String },
    /// Adds a site to the homepage, or changes the one that had the address `old`.
    SitePut { old: Option<String>, name: String, url: String },
    SiteRemove { url: String },
    /// Opens what is behind the lock.
    SiteMenu { x: i32, y: i32 },
    /// Asks for the rules of all sites, or changes one.
    Rules { change: RuleChange },
    Choose { choice: Choice },
    /// Another folder for downloads, or the usual one again.
    DownloadFolder { change: bool },
    ClearSome { what: Clearing },
    ResetSettings,
    /// What the running focus session is about.
    FocusMenu { x: i32, y: i32 },
    FocusMore { minutes: u32 },
    FocusStray { answer: StrayAnswer },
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
    Answer {
        id: usize,
        allow: bool,
        /// From now on, not only in this tab.
        #[serde(default)]
        always: bool,
    },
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
    /// Whether a program that waits is wanted.
    DownloadKeep { id: usize, keep: bool },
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleChange {
    Look,
    Everywhere { kind: String, block: bool },
    Site { site: String, kind: String, allow: Option<bool> },
    Forget { site: String },
    ForgetAll,
}

/// What to delete, and how many hours back. None at all means everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Clearing {
    pub history: bool,
    pub cookies: bool,
    pub cache: bool,
    pub downloads: bool,
    pub rules: bool,
    pub hours: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrayAnswer {
    Stay,
    Later,
    Allow,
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
    if let Some(news) = FROM_AFAR.lock().unwrap_or_else(|e| e.into_inner()).pop_front() {
        return Some(Event::Distant(news));
    }
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}

pub const MENU_TIMER: usize = usize::MAX - 1;

pub const FOCUS_TIMER: usize = usize::MAX - 2;

/// Wakes us once after this many milliseconds, or not at all.
pub fn focus_timer(after: Option<u64>) {
    use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
    unsafe {
        match after {
            Some(ms) => {
                SetTimer(Some(dispatcher()), FOCUS_TIMER, ms.clamp(10, 24 * 3_600_000) as u32, None);
            }
            None => {
                let _ = KillTimer(Some(dispatcher()), FOCUS_TIMER);
            }
        }
    }
}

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
