//! Engine and window callbacks only queue events. They are handled one at a time, never nested.

use crate::{extensions::Candidate, shortcuts::Shortcut, tools::ToolsSide};
use browser_core::{Url, look::Look, media::Media, reader::Article, site_rules::CookieSite, stores::{Choice, PageEntry, Theme}};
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
/// The window of another profile is carried over the row of this one, or has left it.
pub const WM_GUEST_NEAR: u32 = WM_APP + 6;
/// The person wants this window back behind that of another profile.
pub const WM_GO_BEHIND: u32 = WM_APP + 7;
/// A window of some profile came, went, or got a place of its own.
pub const WM_FAMILY: u32 = WM_APP + 8;
/// To a dispatcher: the person closed this profile from another one.
pub const WM_LEAVE: u32 = WM_APP + 9;

/// A profile is wanted in the place of this window of another one, perhaps with a page from there.
#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct Arrival {
    pub from: isize,
    pub url: Option<String>,
    /// Where on the screen its own window goes, when it should not take the other's place.
    #[serde(default)]
    pub beside: Option<(i32, i32)>,
    /// A group of tabs comes along. It waits in a file of the profile.
    #[serde(default)]
    pub group: bool,
}

#[derive(Debug)]
pub enum Event {
    WarmProfiles,
    /// The person closed this profile from another one.
    Leave,
    Arrival(Arrival),
    /// The other profile shows what was wanted, in the place of this window or in one of its own.
    Taken { window: WindowId, stays: bool },
    /// With the window that is near.
    GuestNear(WindowId, bool, isize),
    Family,
    /// The keyboard went into the page of this tab.
    PageEntered(TabId),
    /// A window of some profile was closed.
    OthersGone,
    /// The clipboard has something new in it.
    Copied,
    /// The only window that was left is this one.
    ComeBack(WindowId),
    GoBehind(WindowId, windows::Win32::Foundation::HWND),
    SecondLaunch(Launch),
    /// The bar at the top was right-clicked, or Windows was about to open its own menu for this window. A point on the screen.
    FrameMenu(WindowId, windows::Win32::Foundation::POINT),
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
    Finished { tab: TabId, id: u64, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS, http: i32 },
    ErrorName { tab: TabId, name: String },
    /// A page says or asks something with a dialog, or a server wants a name and a password.
    Dialog { tab: TabId, request: DialogRequest },
    SignIn { tab: TabId, request: SignInRequest },
    Changed(TabId),
    /// Something changed a moment ago in tabs that nobody sees.
    Stirred,
    /// The engine's verdict on the connection of the page that is showing.
    Connection { tab: TabId, message: String },
    BadCertificate { tab: TabId, host: String },
    Permission { tab: TabId, request: PermissionRequest },
    NewWindow { tab: TabId, opener: Opener, behind: bool },
    /// The guard stopped a page from going there. The person may be asked whether they want to.
    Astray { tab: TabId, url: Url, ask: bool },
    /// Someone signed in on a page.
    Login { tab: TabId, site: String, user: String, secret: String },
    LoginName { tab: TabId, site: String, user: String },
    /// The page has no box for a password.
    Calm(TabId),
    /// Nothing works on this page, perhaps because of what was stopped there.
    Broken { tab: TabId, page: String, why: browser_core::mended::Broken },
    /// A box for a name or a password was clicked, at this place inside the page's view.
    /// `fresh` when the page wants a new password there.
    Field { tab: TabId, context: i64, site: String, place: [i32; 4], fresh: bool, key: String, query: String },
    /// The list below the box gets the keyboard, or is not wanted any more.
    FieldKeys,
    FormField { tab: TabId, context: i64, site: String, key: String, query: String, place: [i32; 4] },
    FormValues { tab: TabId, site: String, fields: Vec<browser_core::form_fill::Value> },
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
    /// Cutting, copying or pasting from the menu found nothing to work on. What to do instead.
    NothingToEdit { tab: TabId, advice: &'static str },
    /// What a page looks like now, as PNG. Empty when that didn't work.
    Picture { tab: TabId, png: Vec<u8> },
    ExtensionPopupReady { turn: usize, url: String, result: Result<ICoreWebView2Controller> },
    ExtensionPopupClose { turn: usize },
    ExtensionPopupSize { turn: usize, width: i32, height: i32 },
    ExtensionPopupLink { turn: usize, url: String },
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
    SourceReady { window: WindowId, url: String, text: Option<String> },
    /// Time to look for tabs that nobody has used for a while.
    Nap,
    /// Time to look whether too many pages are open at once.
    Crowded,
    /// Time to look whether an open menu should go.
    MenuTick,
    /// A button of the mouse went down somewhere while a menu is open.
    Pressed,
    Slept(TabId),
    /// Where a page that is about to sleep is scrolled to, if loading it again would lose nothing.
    CanGo { tab: TabId, place: Option<Place> },
    /// How much memory the pages take, by the number of their frame. Those that waited for it are closed now.
    Weighed(Weights),
    /// What everything takes, for the list in this window.
    Tasks(WindowId, Weights),
    /// The words of the page that go with a question to the assistant.
    PageText { window: WindowId, number: u64, text: String, page: Option<browser_core::assistant::Page> },
    /// A hidden view that belongs to no tab, for work on the whole profile.
    HelperReady(Result<ICoreWebView2Controller>),
    /// Something was deleted from the profile, or not. The text says what it was.
    Cleared { ok: bool, what: Cleared },
    /// The view that clears up after the last window is there.
    SweepReady(Result<ICoreWebView2Controller>),
    /// What should go with the last window is gone, or could not go.
    Swept,
    Media { tab: TabId, media: Option<Media> },
    /// Whether a video of the page took the screen, or gave it back, after F11.
    FilmScreen { tab: TabId, done: bool },
    /// The engine accepted an extension under this number, or said why not.
    ExtensionAdded(std::result::Result<String, String>),
    ExtensionRemoved { id: String, ok: bool },
    /// The button on a page that may be one of Chrome's store was pressed.
    StorePressed(TabId),
    /// A page of Dust's website handed over the key of an account.
    KeyGiven(TabId, Secret),
    Distant(Distant),
    /// Which sites have cookies on the page.
    Cookies { tab: TabId, sites: Vec<CookieSite> },
    SiteCleared { tab: TabId, ok: bool, whole: bool },
    /// A tab in focus mode was about to leave its sites.
    Strayed { tab: TabId, url: Url },
    /// The time of a focus session may be up.
    FocusTick,
    /// Time to see again which page is being looked at.
    Look,
    /// A file waits until the person says where it goes.
    DownloadPlace { tab: TabId, request: PlaceRequest },
    /// The engine opened or closed a window with developer tools.
    ToolsOpened(HWND),
    ToolsClosed(HWND),
}

/// What a page that is closed to save memory needs to come back as it was. It is never written to the disk.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Place {
    pub at: (i32, i32),
    pub origin: String,
    /// What the site keeps for this tab alone, such as that someone is signed in.
    pub kept: Vec<(String, String)>,
    #[serde(skip)]
    pub trail: browser_core::trail::Trail,
}

impl Place {
    /// Gives the site what it kept, before its own scripts run.
    pub fn script(&self) -> Option<String> {
        if self.kept.is_empty() { return None }
        let (origin, kept) = (serde_json::to_string(&self.origin).ok()?, serde_json::to_string(&self.kept).ok()?);
        Some(format!("try {{ if (self === top && location.origin === {origin} && !sessionStorage.length) for (const [k, v] of {kept}) sessionStorage.setItem(k, v); }} catch {{}}"))
    }
}

/// Bytes of memory.
#[derive(Debug, Default)]
pub struct Weights {
    pub all: u64,
    /// Of pages with an engine process of their own, by the number of the page's main frame.
    pub pages: std::collections::HashMap<u32, u64>,
    /// Every process, Dust's own first.
    pub parts: Vec<Part>,
}

/// One process of Dust.
#[derive(Debug)]
pub struct Part {
    pub process: u32,
    pub kind: PartKind,
    pub bytes: u64,
    /// The main frames of the pages in it.
    pub pages: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Dust,
    Engine,
    Page,
    Graphics,
    Helper,
}

impl PartKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dust => "dust",
            Self::Engine => "engine",
            Self::Page => "page",
            Self::Graphics => "graphics",
            Self::Helper => "helper",
        }
    }
}

/// Something that must not end up in a message about a mistake.
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

/// What work beside the program found out.
#[derive(Debug)]
pub enum Distant {
    /// The best pictures a site of the homepage offers, as data addresses.
    SharpIcons { host: String, pictures: Vec<String> },
    /// The profiles of the other browsers here.
    Browsers(Vec<crate::bring::Source>),
    /// What was read from those that were chosen, and whether each goes into a profile of its own.
    Loads { loads: Vec<(crate::bring::Source, crate::bring::Load)>, apart: bool },
    /// Part of an answer of the assistant, or how it ended.
    Assist { window: WindowId, number: u64, part: String, end: Option<browser_core::assistant::End> },
    /// The words of a PDF that a question is about.
    PdfRead { window: WindowId, number: u64, text: String, page: browser_core::assistant::Page },
    /// Something was done with a notification of Windows.
    Toast(usize, crate::toast::Done),
    /// The models that Ollama has on this computer. None if it doesn't run.
    Models { window: WindowId, found: Option<Vec<String>> },
    /// Windows says that little memory is left.
    MemoryLow,
    /// A file from Chrome's store was checked and unpacked, or not.
    Fetched(std::result::Result<Candidate, String>),
    /// What the search engine with this address thinks someone may be typing.
    Guessed { prefix: String, text: String, words: Vec<String> },
    /// The rules against advertisements, and when they were made. None if they could not be fetched.
    /// A page took too long to say which word is under the mouse, so its menu opens without.
    MenuLate(u64),
    Shield { shield: Option<std::sync::Arc<browser_core::shield::Shield>>, at: Option<u64> },
    /// A report about a problem in Dust reached its maker.
    ProblemSent,
    /// What the website answered about the account.
    Account(crate::app::AccountNews),
    /// What looking for a newer release led to.
    Update(crate::update::News),
    /// Whether Windows knows the person. None if it cannot tell.
    Owner(Option<bool>),
    /// The accounts whose passwords are on lists of known leaks. None if nobody could be asked.
    Leaked(Option<Vec<usize>>),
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
#[derive(Debug)]
pub struct SaveRequest {
    pub args: ICoreWebView2SaveAsUIShowingEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

/// Held while the person chooses where one file goes.
#[derive(Debug)]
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnderKind {
    Page,
    Picture,
    Sound,
    Video,
}

/// What is under the mouse where a menu opens.
#[derive(Debug)]
pub struct Under {
    pub kind: UnderKind,
    pub link: Option<String>,
    pub source: Option<String>,
    pub selection: Option<String>,
    pub editable: bool,
    /// The word at the cursor of a box, when the engine has nothing to say about its spelling.
    pub word: Option<String>,
}

/// Held while the menu is open. Dropping it without a choice does nothing to the page.
#[derive(Debug)]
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
    /// `late` when nobody closed it and its time was over.
    Close { id: usize, #[serde(default)] late: bool },
    CloseAll,
    /// Nothing more from the site this one came from.
    Off { id: usize },
    #[serde(skip)]
    Crashed,
}

/// Requests from the popup. `turn` says which content it was showing.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PopupCommand {
    /// What belongs to this turn is on its page now, so it can be shown.
    Drawn { turn: usize },
    /// A mistake or a long pause in the page of the popup itself.
    Problem { place: String, ms: Option<u32> },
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
    SavePassword { turn: usize, user: String, allow: bool, never: bool },
    FormRemove { turn: usize, id: usize },
    /// The name or colour in the popup changed.
    Edit { turn: usize, name: String, color: String },
    /// A focus session starts.
    Focus { turn: usize, goal: String, minutes: u32, stay: bool, hush: bool, plain: bool, rounds: u32 },
    /// A tab is closed from the list of tabs.
    CloseTab { turn: usize, id: TabId },
    /// Something is done with a download, or with all of them.
    File { turn: usize, id: usize, act: String },
    Close,
    /// The keyboard went to another window.
    #[serde(skip)]
    Left,
    #[serde(skip)]
    Crashed,
}

/// What another start of Dust asks the one that is running for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    Show,
    Private,
    Window,
    Tab,
}

impl Launch {
    pub fn numbered(number: usize) -> Self {
        [Self::Show, Self::Private, Self::Window, Self::Tab].get(number).copied().unwrap_or(Self::Show)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Say,
    Confirm,
    Ask,
    /// The page has something that would be lost by leaving it.
    Leave,
}

/// The page stands still until this is dropped. Without an answer it is told "no".
#[derive(Debug)]
pub struct DialogRequest {
    pub kind: DialogKind,
    pub text: String,
    pub value: String,
    pub from: String,
    pub args: ICoreWebView2ScriptDialogOpeningEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

impl DialogRequest {
    pub fn accept(self, words: &str) {
        unsafe {
            if self.kind == DialogKind::Ask {
                let _ = self.args.SetResultText(&windows::core::HSTRING::from(words));
            }
            let _ = self.args.Accept();
        }
    }
}

impl Drop for DialogRequest {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

/// A server asks who is there before it sends its page. Dropping it goes on without a name.
#[derive(Debug)]
pub struct SignInRequest {
    pub from: String,
    pub args: ICoreWebView2BasicAuthenticationRequestedEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

impl SignInRequest {
    pub fn answer(self, user: &str, secret: &str) {
        unsafe {
            if let Ok(answer) = self.args.Response() {
                let _ = answer.SetUserName(&windows::core::HSTRING::from(user));
                let _ = answer.SetPassword(&windows::core::HSTRING::from(secret));
            }
            let _ = self.args.SetCancel(false);
        }
    }
}

impl Drop for SignInRequest {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

/// Held until the person answers. Dropping it without an answer denies the request.
#[derive(Debug)]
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
#[derive(Debug)]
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
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// A mistake or a long pause in the page of the window itself.
    Problem { place: String, ms: Option<u32> },
    Ready,
    /// How tall the toolbar is, and how wide the side panel, in screen pixels.
    ChromeHeight {
        height: i32,
        #[serde(default)]
        panel: i32,
        /// How wide the tabs are when they stand at the side.
        #[serde(default)]
        side: i32,
        /// How wide they are at rest, when they only grow under the pointer.
        #[serde(default)]
        rest: Option<i32>,
    },
    SetLook { look: Box<Look> },
    SetBackground { picture: Option<String> },
    SaveTheme { name: String },
    WearTheme { name: String },
    /// A site's picture, drawn anew in the size of the homepage.
    SharpIcon { host: String, picture: String },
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
    PasswordReview,
    PasswordShow { id: usize },
    PasswordCopy { id: usize },
    PasswordRemove { id: usize },
    PasswordsImport,
    PasswordsChromePath,
    /// Looks which other browsers are here.
    BringLook,
    Bring(crate::app::Wanted),
    BringFile,
    /// Passwords exported by the source browser, routed to its chosen Dust profile.
    BringPasswords { source: usize, apart: bool, #[serde(default)] leave_out: String },
    BringUndo { at: u64, from: String },
    PasswordUser { id: usize },
    PasswordPut { id: Option<usize>, site: String, user: String, secret: Option<String> },
    PasswordMake { length: usize, digits: bool, signs: bool },
    PasswordsCheck,
    PasswordsLeaks,
    PasswordsExport { secret: String },
    /// The password of a file that was chosen before.
    PasswordsUnlock { secret: String },
    PasswordVisit { id: usize },
    SetFillAsks { on: bool },
    PasskeysOpen,
    /// Offers again to save passwords for this site.
    PasswordsAgain { site: String },
    /// Fetches the lists against advertisements now.
    ShieldUpdate,
    /// Blocks advertisements again on this site.
    AdsOff { host: String },
    AdsFree { site: String },
    Filters,
    SetFilters { text: String },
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
    PinButton { name: String, on: bool },
    /// The edge of the developer tools was moved, in screen pixels.
    ToolsSize { size: i32 },
    Parts(PartsCommand),
    ToolsSide { side: ToolsSide },
    ToolsClose,
    /// Shows the page as narrow as on a phone or a tablet while its developer tools are open, or as wide as there is room.
    PageWidth { width: Option<i32> },
    ExtensionOn { id: String, on: bool },
    ExtensionSites { id: String, sites: Vec<String> },
    ExtensionRemove { id: String },
    ExtensionOpen { id: String, page: ExtensionPage, x: Option<i32>, y: Option<i32> },
    ProfileMenu { x: i32, y: i32 },
    ProfileAdd { name: String, color: String, open: bool },
    ProfileEdit { id: String, name: String, color: String },
    /// In a window of its own.
    ProfileOpen { id: String },
    /// In the place of this window.
    ProfileSwitch { id: String },
    ProfileClose { id: String },
    ProfilePlace { id: String, to: usize },
    /// A profile was pulled out of the row and let go here, in pixels inside this window.
    ProfileTear { id: String, x: i32, y: i32 },
    /// The same while it is still carried, or nothing when it is back in the row.
    /// The only profile in this row is pulled, so the window comes along.
    ProfileCarry { x: i32, y: i32 },
    ProfileOver { id: String, at: Option<(i32, i32)> },
    /// Copies how things look and work from another profile. Never passwords, cookies, history or bookmarks.
    ProfileCopy { from: String, parts: Vec<ProfilePart> },
    /// The toolbar's buttons that there is no room for.
    /// Shows how notifications look.
    NoticeTry,
    /// Plays a sound to choose from.
    NoticeHear { tune: String },
    /// The list of downloads below its button. `asked` when the button was pressed, and not when a download began or ended.
    FilesMenu { x: i32, y: i32, asked: bool },
    MoreMenu { names: Vec<String>, labels: Vec<String>, x: i32, y: i32 },
    PersonMenu { id: String, x: i32, y: i32 },
    ProfileStart { id: String },
    ProfileDelete { id: String },
    ProfileShortcut {
        id: String,
        /// The profile's sign in several sizes, as the interface painted it.
        #[serde(default)]
        pictures: Vec<String>,
    },
    /// The mouse rests on this profile, so it may be wanted in a moment.
    ProfileWarm { id: String },
    WithWindows { on: bool },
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
    Source,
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
    SitePlace { url: String, to: usize },
    SitePicture { url: String, picture: Option<String> },
    TileMenu { url: String, x: i32, y: i32 },
    /// Opens what is behind the lock.
    SiteMenu { x: i32, y: i32 },
    /// Asks for the rules of all sites, or changes one.
    Rules { change: RuleChange },
    Choose { choice: Choice },
    /// The film formats that the graphics card cannot play by itself.
    HardFilms { hard: Vec<String> },
    /// How much memory Dust uses, for its settings.
    Memory,
    /// Closes the sleeping pages now that lose nothing by it.
    FreeMemory,
    /// The list of what each tab takes, and ending one of them.
    Tasks,
    EndTask { id: TabId },
    /// The names of the fonts on this computer.
    Fonts,
    Assist { ask: AssistCommand },
    Account { ask: AccountCommand },
    /// How one of the window's own short animations came out.
    Pace { smooth: bool },
    /// Another folder for downloads, or the usual one again.
    DownloadFolder { change: bool },
    ClearSome { what: Clearing },
    ResetSettings,
    /// What the running focus session is about.
    FocusMenu { x: i32, y: i32 },
    FocusPause,
    Time(TimeCommand),
    Update(UpdateCommand),
    FocusMore { minutes: u32 },
    FocusStray { answer: StrayAnswer },
    NewTab,
    CloseTab { id: TabId },
    SelectTab { id: TabId },
    /// Without a group its new neighbors decide. A negative one stands for none.
    MoveTab { id: TabId, to: usize, group: Option<i64> },
    /// A tab was pulled out of the row, held at this point inside the new window.
    TearTab { id: TabId, x: i32, y: i32 },
    /// A group is pulled out of the row by its name, with all of its tabs.
    TearGroup { group: usize, x: i32, y: i32 },
    MoveGroup { group: usize, to: usize },
    Menu { x: i32, y: i32 },
    TabList { x: i32, y: i32 },
    TabMenu { id: TabId, x: i32, y: i32 },
    TabAction { id: TabId, action: TabAction },
    CloseView,
    InsecureBack,
    /// Shows what the engine itself says about a page that didn't open.
    FailedDetails,
    FrameMenu { x: i32, y: i32 },
    InsecureContinue { url: String },
    Answer {
        id: usize,
        allow: bool,
        /// From now on, not only in this tab.
        #[serde(default)]
        always: bool,
        /// What was typed into the boxes of the question.
        #[serde(default)]
        text: String,
        #[serde(default)]
        secret: String,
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
    Tune { site: String, tune: String },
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

/// What the lines and gaps of tabs beside each other can do.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum PartsCommand {
    Open,
    Shares { shares: Vec<f64> },
    Swap { tab: TabId, to: usize },
    Turn,
    Leave { tab: TabId },
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfilePart {
    Background,
    Themes,
    Appearance,
    Sites,
    Shortcuts,
    Preferences,
    Settings,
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
    Assistant,
    Tasks,
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum AssistCommand {
    On { on: bool },
    Who { who: browser_core::assistant::Who },
    Site { site: browser_core::assistant::Site },
    /// The chosen site beside the page, or away again. With `stay` it is only opened.
    Beside { #[serde(default)] stay: bool },
    Model { model: String },
    Here { model: String },
    /// An empty one forgets the key.
    Key { key: String },
    /// Which models are on this computer.
    Look,
    Skill { old: Option<String>, name: String, text: String },
    DropSkill { name: String },
    Ask { text: String, page: bool },
    Stop,
    Forget,
    /// The conversations from before: which there are, one to go on with, and away with one or all.
    Talks,
    OpenTalk { talk: u64 },
    DropTalk { talk: u64 },
    DropTalks,
    Keep { on: bool },
    /// Answers in the panel again, in place of the one beside the page.
    Panel { who: browser_core::assistant::Who },
}

/// Neither the key nor a question may end up in a message about a mistake.
impl std::fmt::Debug for AssistCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AssistCommand")
    }
}

/// The account at Dust's website, and what Dust asks now and then.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum AccountCommand {
    Connect,
    /// A key that was made on the website and pasted here.
    Key { key: String },
    Disconnect,
    Keep { on: bool },
    Now,
    /// Whether the settings from before come here, or those of this computer take their place.
    Bring { yes: bool },
    Later,
    Never,
    Rate { stars: u8, text: String },
    /// The questions at the beginning are over.
    Welcomed,
}

impl std::fmt::Debug for AccountCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AccountCommand")
    }
}

/// What can be done about newer releases, and about being the usual browser.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum UpdateCommand {
    Check,
    /// The page of updates was opened.
    Visit,
    How { how: browser_core::update::How },
    Channel { channel: browser_core::update::Channel },
    Load,
    Install,
    Back,
    /// The page on the website that tells what is new.
    News,
    /// The website's help, and its page to report a problem.
    Help,
    Report,
    Count { on: bool },
    /// Whether problems in Dust itself are told to its maker.
    Problems { on: bool },
    /// The line at the top goes away until something else happens.
    Close,
    MakeDefault,
}

/// What can be done on the page of screen time.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum TimeCommand {
    Show,
    Limit { site: String, minutes: u32 },
    More { site: String, minutes: u32 },
    Fun { site: String, on: bool },
    InFocus { site: String, open: bool, on: bool },
    Forget,
}

/// Those of our own pages that have no shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnView {
    Time,
    Extensions,
    Profiles,
    Passwords,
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
    // A page can say this many times before anybody listens, and once is enough.
    if let Event::Changed(tab) = event && QUEUE.with_borrow(|q| q.iter().any(|e| matches!(e, Event::Changed(t) if *t == tab))) {
        return;
    }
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

pub const LOOK_TIMER: usize = usize::MAX - 3;

pub const STIR_TIMER: usize = usize::MAX - 5;

pub const CROWD_TIMER: usize = usize::MAX - 6;

/// Wakes us once after this many milliseconds. Asking again before that changes nothing about it.
pub fn wake_once(timer: usize, after: u32) {
    if WAKING.with_borrow(|w| !w.contains(&timer)) && unsafe { windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(dispatcher()), timer, after, None) } != 0 {
        WAKING.with_borrow_mut(|w| w.push(timer));
    }
}

/// The timer that rang.
pub fn woken(timer: usize) {
    WAKING.with_borrow_mut(|w| w.retain(|t| *t != timer));
    unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(dispatcher()), timer); }
    post(if timer == STIR_TIMER { Event::Stirred } else { Event::Crowded });
}

thread_local! { static WAKING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) }; }

/// Looks now and then while a page is in front, so that nothing runs otherwise.
pub fn look_timer(on: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
    unsafe {
        if on {
            SetTimer(Some(dispatcher()), LOOK_TIMER, if crate::window::test_setting("BROWSER_TEST_MINUTE_MS").is_some() { 200 } else { 10_000 }, None);
        } else {
            let _ = KillTimer(Some(dispatcher()), LOOK_TIMER);
        }
    }
}

/// Starts or stops looking after an open menu, so that nothing runs without one.
pub fn watch_menu(on: bool) {
    crate::window::hear_presses(dispatcher(), on);
    unsafe {
        if on {
            windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(dispatcher()), MENU_TIMER, 40, None);
        } else {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(dispatcher()), MENU_TIMER);
        }
    }
}
