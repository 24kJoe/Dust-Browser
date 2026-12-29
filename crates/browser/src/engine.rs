//! Everything that sets up WebView2. A view that cannot be locked down is not used.

use crate::{events::*, guard};
use crate::shortcuts::{Shortcut, shortcut};
use browser_core::{Url, media::Media, site_rules::{cookie_sites, is_part_of, site_of}, download_risk::is_risky, shield::Verdict, focus, https_policy::{HttpsAction, HttpsPolicy}, permission::{self, PermissionAction}, reader::Article, trail::{Step, Trail}, words};
use std::{cell::{Cell, RefCell}, collections::HashMap, path::Path, rc::Rc, sync::mpsc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::Win32::{
    Foundation::{E_POINTER, HWND},
    UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT}, Shell::SHCreateMemStream},
};
use windows::core::{BOOL, HSTRING, Interface, PWSTR, Result, w};

/// ".invalid" is reserved and never exists on the internet; we answer every request to it ourselves.
const UI_ORIGIN: &str = "https://browser-ui.invalid/";
const UI_HEADERS: &str = "Content-Security-Policy: default-src 'none'; img-src 'self' data:; style-src 'self'; script-src 'self'; font-src 'self'; \
    form-action 'none'; base-uri 'none'; frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store";

/// Which of our own pages a view shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OwnPage {
    Window(WindowId),
    Popup,
    Notices,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Interface,
    Normal,
    Private,
}

/// Reads one of the engine's text values.
pub fn text(read: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut value = PWSTR::null();
    if read(&mut value).is_ok() { take_pwstr(value) } else { String::new() }
}

/// Reads one of the engine's yes/no values.
pub fn flag(read: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut value = BOOL(0);
    read(&mut value).is_ok() && value.as_bool()
}

fn get<T: Default>(read: impl FnOnce(*mut T) -> Result<()>) -> T {
    let mut value = T::default();
    let _ = read(&mut value);
    value
}

/// The developer tools come without Copilot, a welcome page and themes of another editor.
/// The newer way of drawing builds every shape's program when it is first needed, which held the window up for half a second
/// when a panel opened. The one before it needs a tenth.
const PLAIN_TOOLS: &str = "--disable-features=SkiaGraphite,msEdgeCSSCopilot,msEdgeAIExplainConsoleError,msEdgeDynamicWelcome,msEdgeVSCodeThemes";

/// For the oldest computers: sites hear that little movement is wanted, and pages scroll in one step.
/// Fewer processes and the engine's own mode for small devices were measured too, and saved nothing.
const BARE_ENGINE: &str = " --force-prefers-reduced-motion --disable-smooth-scrolling";
/// Pages scroll in one step, because the person wants it so. The engine has no way to change this while it runs.
const ONE_STEP: &str = " --disable-smooth-scrolling";

/// Sites inside other sites neither get nor leave cookies.
const NO_FOREIGN_COOKIES: &str = " --test-third-party-cookie-phaseout";
/// The processor draws everything, for graphics cards whose drivers make mistakes.
const NO_GRAPHICS: &str = " --disable-gpu";

/// What the person's settings ask of the engine. It only takes them when it starts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Start {
    pub bare: bool,
    pub smooth: bool,
    pub foreign_cookies: bool,
    pub graphics: bool,
}

impl Start {
    fn options(self) -> String {
        let motion = match (self.bare, self.smooth) { (true, _) => BARE_ENGINE, (_, false) => ONE_STEP, _ => "" };
        [motion, if self.foreign_cookies { "" } else { NO_FOREIGN_COOKIES }, if self.graphics { "" } else { NO_GRAPHICS }].concat()
    }

    /// Reads a note back. Only what Dust itself could have written counts, so that nothing else ever reaches the engine.
    fn from_note(note: Option<&str>) -> Self {
        let usual = Self { bare: false, smooth: true, foreign_cookies: true, graphics: true };
        let Some(note) = note else { return usual };
        (0..16).map(|n| Self { bare: n & 1 != 0, smooth: n & 2 == 0, foreign_cookies: n & 4 == 0, graphics: n & 8 == 0 })
            .find(|s| !note.is_empty() && s.options() == note)
            // An empty note is from a version that only knew one kind.
            .unwrap_or(Self { bare: true, ..usual })
    }

    /// Whether the engine would be started in the same way.
    pub fn same(self, other: Self) -> bool {
        self.options() == other.options()
    }
}

/// With which options the engine may start. One that is still leaving can't be joined with others, so it is waited for, but not for long.
fn may_start_as(data_dir: &Path, wanted: Start) -> Start {
    let (note, lock) = (data_dir.join("bare-engine"), data_dir.join("Engine/EBWebView/lockfile"));
    let last = Start::from_note(std::fs::read_to_string(&note).ok().as_deref());
    if wanted.same(last) {
        return last;
    }
    let since = std::time::Instant::now();
    // While an engine runs, it holds this file for itself alone.
    while std::fs::File::open(&lock).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
        if since.elapsed().as_secs() >= 3 {
            return last;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let options = wanted.options();
    let noted = if options.is_empty() { std::fs::remove_file(&note) } else { std::fs::write(&note, options) };
    if noted.is_ok() { wanted } else { last }
}

/// Also tells which options it has in truth.
pub fn create_environment(data_dir: &Path, wanted: Start) -> webview2_com::Result<(ICoreWebView2Environment, Start)> {
    let start = may_start_as(data_dir, wanted);
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe {
        options.set_allow_single_sign_on_using_os_primary_account(false);
        // Dust holds trackers back itself. The engine's own layer locked up in one of eight starts and held the window up for five seconds.
        options.set_enable_tracking_prevention(false);
        options.set_are_browser_extensions_enabled(true);
        // Crash reports stay on this computer.
        options.set_is_custom_crash_reporting_enabled(true);
        // The tests need the debugging port. Newer engines no longer read their own variable for it, and a released Dust never opens one.
        #[cfg(debug_assertions)]
        let more = std::env::var("BROWSER_TEST_ARGUMENTS").unwrap_or_default();
        #[cfg(not(debug_assertions))]
        let more = "";
        options.set_additional_browser_arguments(format!("{PLAIN_TOOLS}{} {more}", start.options()).trim().to_owned());
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let (own, folder) = (data_dir.to_path_buf(), data_dir.join("Engine"));
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| loader::create(&own, &folder, &options, &handler).map_err(webview2_com::Error::WindowsError)),
        Box::new(move |error, environment| {
            error?;
            let _ = tx.send(environment.ok_or_else(|| windows::core::Error::from(E_POINTER)));
            Ok(())
        }),
    )?;
    Ok((rx.recv().map_err(|_| webview2_com::Error::SendError)??, start))
}

pub fn create_view(
    environment: &ICoreWebView2Environment, parent: HWND, profile: Profile,
    done: impl Fn(Result<ICoreWebView2Controller>) + 'static,
) -> Result<()> {
    unsafe {
        let environment: ICoreWebView2Environment10 = environment.cast()?;
        let options = environment.CreateCoreWebView2ControllerOptions()?;
        options.SetProfileName(match profile {
            Profile::Interface => w!("Interface"),
            Profile::Normal => w!("Browsing"),
            Profile::Private => w!("Private"),
        })?;
        options.SetIsInPrivateModeEnabled(profile != Profile::Normal)?;
        environment.CreateCoreWebView2ControllerWithOptions(
            parent,
            &options,
            &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |error, controller| {
                let made = error.and_then(|()| controller.ok_or_else(|| E_POINTER.into()));
                if let Ok(controller) = &made {
                    let _ = close_engine_downloads(controller);
                }
                done(made);
                Ok(())
            })),
        )
    }
}

thread_local! {
    /// The person is answering the engine's question about a program, so its list stays open.
    static ANSWERING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Shows the engine's own list over this page. Only there can a person keep a program that SmartScreen doesn't know, and nothing in Dust answers for them.
pub fn show_engine_downloads(core: &ICoreWebView2) -> Result<()> {
    ANSWERING.set(true);
    unsafe { core.cast::<ICoreWebView2_9>()?.OpenDefaultDownloadDialog() }.inspect_err(|_| ANSWERING.set(false))
}

/// Downloads are shown by Dust. Should the engine open its own list all the same, it goes at once, unless it was asked for.
fn close_engine_downloads(controller: &ICoreWebView2Controller) -> Result<()> {
    unsafe {
        controller.CoreWebView2()?.cast::<ICoreWebView2_9>()?.add_IsDefaultDownloadDialogOpenChanged(
            &IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(|core, _| {
                let Some(core) = core.and_then(|c| c.cast::<ICoreWebView2_9>().ok()) else { return Ok(()) };
                if !get(|v| core.IsDefaultDownloadDialogOpen(v)).as_bool() {
                    ANSWERING.set(false);
                } else if !ANSWERING.get() {
                    return core.CloseDefaultDownloadDialog();
                }
                Ok(())
            })),
            &mut 0,
        )
    }
}

fn add_shortcuts(controller: &ICoreWebView2Controller, is_page: bool, event: impl Fn(Shortcut) -> Event + 'static) -> Result<()> {
    unsafe {
        controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let kind = get(|v| args.KeyEventKind(v));
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    return Ok(());
                }
                let held = |key: u16| GetKeyState(key.into()) < 0;
                if let Some(found) = shortcut(get(|v| args.VirtualKey(v)), held(VK_CONTROL.0), held(VK_SHIFT.0), held(VK_MENU.0)) {
                    if is_page && found.belongs_to_page() {
                        return Ok(());
                    }
                    // Escape also means something to pages, so they get it as well.
                    args.SetHandled(found != Shortcut::Stop)?;
                    // Holding a key must not open or close things again and again.
                    let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    args.PhysicalKeyStatus(&mut status)?;
                    if !status.WasKeyDown.as_bool() || found.repeats() {
                        post(event(found));
                    }
                }
                Ok(())
            })),
            &mut 0,
        )
    }
}

fn block_all_permissions(core: &ICoreWebView2) -> Result<()> {
    unsafe {
        core.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                args.map_or(Ok(()), |a| a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY))
            })),
            &mut 0,
        )
    }
}

/// The backgrounds that come with Dust, and a small picture of each.
fn scene(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "silk.webp" => include_bytes!("../ui/scenes/silk.webp"),
        "silk-small.webp" => include_bytes!("../ui/scenes/silk-small.webp"),
        "ember.webp" => include_bytes!("../ui/scenes/ember.webp"),
        "ember-small.webp" => include_bytes!("../ui/scenes/ember-small.webp"),
        "velvet.webp" => include_bytes!("../ui/scenes/velvet.webp"),
        "velvet-small.webp" => include_bytes!("../ui/scenes/velvet-small.webp"),
        "dunes.webp" => include_bytes!("../ui/scenes/dunes.webp"),
        "dunes-small.webp" => include_bytes!("../ui/scenes/dunes-small.webp"),
        "mist.webp" => include_bytes!("../ui/scenes/mist.webp"),
        "mist-small.webp" => include_bytes!("../ui/scenes/mist-small.webp"),
        "aurora.webp" => include_bytes!("../ui/scenes/aurora.webp"),
        "aurora-small.webp" => include_bytes!("../ui/scenes/aurora-small.webp"),
        "nebula.webp" => include_bytes!("../ui/scenes/nebula.webp"),
        "nebula-small.webp" => include_bytes!("../ui/scenes/nebula-small.webp"),
        "marble.webp" => include_bytes!("../ui/scenes/marble.webp"),
        "marble-small.webp" => include_bytes!("../ui/scenes/marble-small.webp"),
        _ => return None,
    })
}

/// Our own interface: built-in files only, and the only view allowed to talk to the program.
pub fn setup_interface(
    environment: &ICoreWebView2Environment, controller: &ICoreWebView2Controller, interface: OwnPage,
) -> Result<ICoreWebView2> {
    let address = match interface {
        OwnPage::Window(_) => UI_ORIGIN.to_owned(),
        OwnPage::Popup => format!("{UI_ORIGIN}menu"),
        OwnPage::Notices => format!("{UI_ORIGIN}notices"),
    };
    unsafe {
        let core = controller.CoreWebView2()?;
        let settings: ICoreWebView2Settings9 = core.Settings()?.cast()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetIsPinchZoomEnabled(false)?;
        settings.SetIsSwipeNavigationEnabled(false)?;
        settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
        settings.SetIsPasswordAutosaveEnabled(false)?;
        settings.SetIsGeneralAutofillEnabled(false)?;
        settings.SetIsNonClientRegionSupportEnabled(true)?;
        block_all_permissions(&core)?;

        core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        let environment = environment.clone();
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let request = args.Request()?;
                let uri = text(|v| request.Uri(v));
                let words;
                let file: Option<(&str, &str)> = match uri.strip_prefix(UI_ORIGIN) {
                    Some("") => Some((include_str!("../ui/index.html"), "text/html")),
                    Some("menu") => Some((include_str!("../ui/menu.html"), "text/html")),
                    Some("notices") => Some((include_str!("../ui/notices.html"), "text/html")),
                    Some("notices.css") => Some((include_str!("../ui/notices.css"), "text/css")),
                    Some("notices.js") => Some((include_str!("../ui/notices.js"), "text/javascript")),
                    Some("menu.css") => Some((include_str!("../ui/menu.css"), "text/css")),
                    Some("words.js") => {
                        words = format!("const LANG = \"{}\", WORDS = {};\n{}", words::now().code(), serde_json::json!(words::list()), include_str!("../ui/words.js"));
                        Some((words.as_str(), "text/javascript"))
                    }
                    Some("menu.js") => Some((include_str!("../ui/menu.js"), "text/javascript")),
                    Some("kit.css") => Some((include_str!("../ui/kit.css"), "text/css")),
                    Some("kit.js") => Some((include_str!("../ui/kit.js"), "text/javascript")),
                    Some("ui.css") => Some((include_str!("../ui/ui.css"), "text/css")),
                    Some("look.js") => Some((include_str!("../ui/look.js"), "text/javascript")),
                    Some("panels.js") => Some((include_str!("../ui/panels.js"), "text/javascript")),
                    Some("keys.js") => Some((include_str!("../ui/keys.js"), "text/javascript")),
                    Some("scenes.js") => Some((include_str!("../ui/scenes.js"), "text/javascript")),
                    Some("pages.js") => Some((include_str!("../ui/pages.js"), "text/javascript")),
                    Some("parts.js") => Some((include_str!("../ui/parts.js"), "text/javascript")),
                    Some("time.js") => Some((include_str!("../ui/time.js"), "text/javascript")),
                    Some("passwords.js") => Some((include_str!("../ui/passwords.js"), "text/javascript")),
                    Some("assist.js") => Some((include_str!("../ui/assist.js"), "text/javascript")),
                    Some("settings.js") => Some((include_str!("../ui/settings.js"), "text/javascript")),
                    Some("ui.js") => Some((include_str!("../ui/ui.js"), "text/javascript")),
                    _ => None,
                };
                let (body, kind) = file.map(|(text, kind)| (text.as_bytes(), kind)).or_else(|| match uri.rsplit('/').next() {
                    Some("icons.ttf") => Some((&include_bytes!("../ui/icons.ttf")[..], "font/ttf")),
                    Some("manrope-regular.ttf") => Some((&include_bytes!("../ui/manrope-regular.ttf")[..], "font/ttf")),
                    Some("manrope-bold.ttf") => Some((&include_bytes!("../ui/manrope-bold.ttf")[..], "font/ttf")),
                    Some(name) => scene(name).map(|picture| (picture, "image/webp")),
                    None => None,
                }).unwrap_or_default();
                let (status, reason) = if !body.is_empty() { (200, w!("OK")) } else { (404, w!("Not Found")) };
                let headers = HSTRING::from(format!("Content-Type: {kind}; charset=utf-8\r\n{UI_HEADERS}"));
                let stream = SHCreateMemStream(Some(body));
                args.SetResponse(&environment.CreateWebResourceResponse(stream.as_ref(), status, reason, &headers)?)
            })),
            &mut 0,
        )?;
        let own = address.clone();
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if text(|v| args.Uri(v)) == own { Ok(()) } else { args.SetCancel(true) }
            })),
            &mut 0,
        )?;
        core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| args.map_or(Ok(()), |a| a.SetHandled(true)))),
            &mut 0,
        )?;
        let own = address.clone();
        core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if text(|v| args.Source(v)) != own {
                    return Ok(());
                }
                let message = text(|v| args.WebMessageAsJson(v));
                match interface {
                    OwnPage::Window(window) => if let Ok(command) = serde_json::from_str(&message) {
                        post(Event::Ui(window, command));
                    },
                    OwnPage::Popup => if let Ok(command) = serde_json::from_str(&message) {
                        crate::popup::deliver(command);
                    },
                    OwnPage::Notices => if let Ok(command) = serde_json::from_str(&message) {
                        post(Event::Notice(command));
                    },
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let kind = get(|v| args.ProcessFailedKind(v));
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    post(Event::EngineExited);
                } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    match interface {
                        OwnPage::Window(window) => post(Event::UiCrashed(window)),
                        OwnPage::Popup => crate::popup::deliver(PopupCommand::Crashed),
                        OwnPage::Notices => post(Event::Notice(NoticeCommand::Crashed)),
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
        match interface {
            OwnPage::Window(window) => add_shortcuts(controller, false, move |found| Event::Shortcut(window, found))?,
            OwnPage::Popup | OwnPage::Notices => settings.SetAreDefaultContextMenusEnabled(false)?,
        }
        core.Navigate(&HSTRING::from(address))?;
        Ok(core)
    }
}

/// What a site wants to tell, and the way to tell the site what became of it.
#[derive(Debug, Clone, Default)]
pub struct NoticeText {
    pub origin: String,
    pub title: String,
    pub body: String,
    pub tag: String,
    /// It stays until the person has done something with it.
    pub stay: bool,
    pub silent: bool,
    pub engine: Option<ICoreWebView2Notification>,
}

impl NoticeText {
    pub fn shown(&self) {
        self.engine.iter().for_each(|e| unsafe { let _ = e.ReportShown(); });
    }

    pub fn clicked(&self) {
        self.engine.iter().for_each(|e| unsafe { let _ = e.ReportClicked(); });
    }

    pub fn closed(&self) {
        self.engine.iter().for_each(|e| unsafe { let _ = e.ReportClosed(); });
    }
}

/// Notifications are shown by Dust. An engine that is too old to hand them over shows them itself.
fn watch_notices(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    thread_local!(static COUNT: Cell<usize> = const { Cell::new(1 << 40) });
    let Ok(core) = core.cast::<ICoreWebView2_24>() else { return Ok(()) };
    unsafe {
        core.add_NotificationReceived(
            &NotificationReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let engine = args.Notification()?;
                args.SetHandled(true)?;
                let id = COUNT.replace(COUNT.get() + 1);
                engine.add_CloseRequested(&NotificationCloseRequestedEventHandler::create(Box::new(move |_, _| { post(Event::NoticeGone(id)); Ok(()) })), &mut 0)?;
                let short = |t: String, most: usize| t.chars().take(most).collect::<String>();
                let text = NoticeText {
                    origin: text(|v| args.SenderOrigin(v)), title: short(text(|v| engine.Title(v)), 200), body: short(text(|v| engine.Body(v)), 600), tag: text(|v| engine.Tag(v)),
                    stay: flag(|v| engine.RequiresInteraction(v)), silent: flag(|v| engine.IsSilent(v)), engine: Some(engine),
                };
                post(Event::Notified { tab, id, text });
                Ok(())
            })),
            &mut 0,
        )
    }
}

/// Keeps in the browsing profile whether a site may show notifications, or that nothing was decided.
pub fn tell_notices(core: &ICoreWebView2, site: &str, allow: Option<bool>) -> Result<()> {
    let state = match allow {
        Some(true) => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        Some(false) => COREWEBVIEW2_PERMISSION_STATE_DENY,
        None => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
    };
    unsafe {
        core.cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile4>()?
            .SetPermissionState(COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, &HSTRING::from(site), state, &SetPermissionStateCompletedHandler::create(Box::new(|_| Ok(()))))
    }
}

fn permission_name(kind: COREWEBVIEW2_PERMISSION_KIND) -> &'static str {
    match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "Camera",
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "Microphone",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "Geolocation",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "Notifications",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "ClipboardRead",
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "MultipleDownloads",
        _ => "Other",
    }
}

thread_local! {
    /// The tabs in which an extension's own pages may show, each with the extension's number.
    static EXTENSION_TABS: RefCell<HashMap<TabId, String>> = RefCell::new(HashMap::new());
    /// The sites a tab in focus mode stays on.
    static STAYING: RefCell<HashMap<TabId, (Vec<String>, Vec<String>)>> = RefCell::new(HashMap::new());
    /// The parts of each tab's page that have a document of their own.
    static FRAMES: RefCell<HashMap<TabId, Vec<ICoreWebView2Frame2>>> = RefCell::new(HashMap::new());
    static ASK_WHERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn allow_extension(tab: TabId, extension: String) {
    EXTENSION_TABS.with_borrow_mut(|t| t.insert(tab, extension));
}

/// Keeps a tab on the first sites, if there are any, and away from the others.
pub fn stay_on(tab: TabId, only: Vec<String>, never: Vec<String>) {
    STAYING.with_borrow_mut(|s| if only.is_empty() && never.is_empty() { s.remove(&tab) } else { s.insert(tab, (only, never)) });
}

/// Whether the person is asked for every download where it goes.
pub fn ask_where(on: bool) {
    ASK_WHERE.set(on);
}

/// What holds for a whole profile, and so for every page that is open in it.
pub fn set_profile(core: &ICoreWebView2, downloads: Option<&Path>) -> Result<()> {
    unsafe {
        let profile: ICoreWebView2Profile6 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        // A folder that has gone, such as one on a drive that was taken out, must not stop the page.
        if let Some(folder) = downloads.filter(|f| f.is_dir()) {
            let _ = profile.SetDefaultDownloadFolderPath(&HSTRING::from(folder.as_os_str()));
        }
        Ok(())
    }
}

/// Whether the engine offers again what was typed into forms. Passwords are Dust's own matter, so the engine never asks about them.
#[derive(Clone, Copy)]
pub struct Keeps;

pub fn set_keeps(core: &ICoreWebView2, _keeps: Keeps) -> Result<()> {
    unsafe {
        let settings: ICoreWebView2Settings4 = core.Settings()?.cast()?;
        settings.SetIsPasswordAutosaveEnabled(false)?;
        settings.SetIsGeneralAutofillEnabled(false)?;
        let profile: ICoreWebView2Profile6 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        profile.SetIsPasswordAutosaveEnabled(false)?;
        profile.SetIsGeneralAutofillEnabled(false)
    }
}

/// A view for websites: every protection on, and no way to reach the program.
pub fn setup_site(
    environment: &ICoreWebView2Environment, controller: &ICoreWebView2Controller, tab: TabId, policy: Rc<RefCell<HttpsPolicy>>, keeps: Keeps, watches: bool, opened: bool,
) -> Result<ICoreWebView2> {
    unsafe {
        let core = controller.CoreWebView2()?;
        let settings: ICoreWebView2Settings9 = core.Settings()?.cast()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetIsReputationCheckingRequired(true)?;
        settings.SetIsNonClientRegionSupportEnabled(false)?;
        set_keeps(&core, keeps)?;

        // Canceling a navigation is too late to stop its first request, so that is refused here.
        let environment = environment.clone();
        let requests = policy.clone();
        core.AddWebResourceRequestedFilter(w!("http://*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?;
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |core, args| {
                let Some(args) = args else { return Ok(()) };
                let request = args.Request()?;
                let (uri, kind) = (text(|v| request.Uri(v)), get(|v| args.ResourceContext(v)));
                let page = core.as_ref().map(|core| text(|v| core.Source(v)));
                let stopped = core.and_then(|core| guard::stops(tab, &core, &uri, kind));
                if stopped.is_none() && guard::asks_privacy() {
                    let _ = request.Headers()?.SetHeader(w!("Sec-GPC"), w!("1"));
                }
                let open = kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && uri.starts_with("http:");
                if stopped.is_none() && (!open || Url::parse(&uri).is_ok_and(|url| requests.borrow().may_send(&url))) {
                    return Ok(());
                }
                if let Some(Some(instead)) = stopped {
                    let origin = Some(text(|v| request.Headers()?.GetHeader(w!("Origin"), v))).filter(|o| !o.is_empty() && o != "null").or_else(|| guard::origin(&page.unwrap_or_default()));
                    let headers: String = guard::answer_headers(&instead, origin.as_deref()).into_iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
                    let stream = SHCreateMemStream(Some(&instead.bytes));
                    return args.SetResponse(&environment.CreateWebResourceResponse(stream.as_ref(), 200, w!("OK"), &HSTRING::from(headers.trim_end()))?);
                }
                args.SetResponse(&environment.CreateWebResourceResponse(None, 403, w!("Blocked"), w!("Cache-Control: no-store"))?)
            })),
            &mut 0,
        )?;
        // In a window that a page opens, asking for more than this before the first visit makes the engine forget to ask at all.
        let watching = Rc::new(Cell::new(!opened));
        if !opened {
            guard::watch_requests(&core, watches);
        }
        let strayed = Rc::new(RefCell::new(None));
        let gone = strayed.clone();
        guard::listen(&core, tab)?;
        let _ = guard::introduce(&core, "");
        guard::watch_films(&core, tab);
        if opened {
            guard::dress_early(&core, tab);
        }
        watch_notices(&core, tab)?;
        follow_frames(&core, tab)?;
        core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(include_str!("../ui/notice.js")), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |core, args| {
                let Some(args) = args else { return Ok(()) };
                let id = get(|v| args.NavigationId(v));
                let url = Url::parse(&text(|v| args.Uri(v))).ok();
                // What the button in Chrome's store leads to. Any page could say this, so it is only a hint.
                if url.as_ref().is_some_and(|u| u.scheme() == "dust-add") {
                    if flag(|v| args.IsUserInitiated(v)) {
                        post(Event::StorePressed(tab));
                    }
                    return args.SetCancel(true);
                }
                // The page of Dust's website that connects an account hands its key over this way. No other page is heard.
                if let Some(given) = url.as_ref().filter(|u| u.scheme() == "dust-key") {
                    if core.as_ref().and_then(|core| Url::parse(&text(|v| core.Source(v))).ok()).is_some_and(|page| crate::update::is_the_site(&page)) {
                        post(Event::KeyGiven(tab, Secret(given.path().to_owned())));
                    }
                    return args.SetCancel(true);
                }
                let Some(url) = url else {
                    post(Event::Started { tab, id, url: None });
                    return Ok(());
                };
                let allowed = url.scheme() == "chrome-extension" && EXTENSION_TABS.with_borrow(|t| t.get(&tab).is_some_and(|id| url.host_str() == Some(id)));
                let allowed = allowed || url.scheme() == "view-source" && guard::was_asked(tab, &url);
                if !allowed && matches!(url.scheme(), "file" | "edge" | "chrome" | "chrome-extension" | "devtools" | "view-source") {
                    return args.SetCancel(true);
                }
                if allowed {
                    post(Event::Started { tab, id, url: Some(url) });
                    return Ok(());
                }
                if STAYING.with_borrow(|s| s.get(&tab).is_some_and(|(only, never)| !focus::may_open(only, never, &url))) {
                    args.SetCancel(true)?;
                    post(Event::Strayed { tab, url });
                    return Ok(());
                }
                let page = core.as_ref().and_then(|core| Url::parse(&text(|v| core.Source(v))).ok()).filter(|u| u.scheme() != "about");
                let verdict = guard::visit(tab, id, &url, page.as_ref(), guard::is_again(&args), flag(|v| args.IsRedirected(v)));
                if verdict != Verdict::Open {
                    args.SetCancel(true)?;
                    *strayed.borrow_mut() = Some((id, url, verdict == Verdict::Ask));
                    return Ok(());
                }
                if let Some(to) = guard::past(&url, page.as_ref()) && let Some(core) = &core {
                    args.SetCancel(true)?;
                    // Not by Dust's own hand: the guard looks at that visit like at any other.
                    return core.Navigate(&HSTRING::from(to.as_str()));
                }
                let fresh = flag(|v| args.IsUserInitiated(v)) && !flag(|v| args.IsRedirected(v));
                match policy.borrow_mut().decide(&url, fresh) {
                    HttpsAction::Allow => {
                        if let Some(core) = &core {
                            guard::dress(core, tab, &url, false);
                        }
                        if let Some(core) = core.filter(|_| url.scheme() != "about" && !watching.replace(true)) {
                            guard::watch_requests(&core, watches);
                        }
                        post(Event::Started { tab, id, url: Some(url) });
                    }
                    HttpsAction::Upgrade => {
                        args.SetCancel(true)?;
                        post(Event::Upgrade { tab, url });
                    }
                    HttpsAction::Warn => {
                        args.SetCancel(true)?;
                        post(Event::Insecure { tab, url });
                    }
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |core, args| {
                if let (Some(core), Some(args)) = (core, args) && let Ok(url) = Url::parse(&text(|v| args.Uri(v))) {
                    guard::dress(&core, tab, &url, true);
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |core, args| {
                let Some(args) = args else { return Ok(()) };
                // Parts of the page that came later have the script too.
                if let Some(core) = core {
                    guard::give_voice(&core)?;
                }
                // Only now: if the tab closed while the engine still asks about the visit, the request would leave after all.
                if let Some((_, url, ask)) = gone.borrow_mut().take_if(|(id, ..)| *id == get(|v| args.NavigationId(v))) {
                    post(Event::Astray { tab, url, ask });
                }
                post(Event::Finished { tab, id: get(|v| args.NavigationId(v)), ok: flag(|v| args.IsSuccess(v)), status: get(|v| args.WebErrorStatus(v)),
                    http: args.cast::<ICoreWebView2NavigationCompletedEventArgs2>().map_or(0, |a| get(|v| a.HttpStatusCode(v))) });
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |core, args| {
                let Some(args) = args else { return Ok(()) };
                if let Some(core) = core {
                    guard::arrived(tab, &text(|v| core.Source(v)));
                    guard::give_voice(&core)?;
                }
                post(Event::Loaded { tab, id: get(|v| args.NavigationId(v)), error_page: flag(|v| args.IsErrorPage(v)) });
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |_, _| { post(Event::Changed(tab)); Ok(()) })), &mut 0)?;
        core.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |_, _| { post(Event::Changed(tab)); Ok(()) })), &mut 0)?;
        core.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |_, _| { post(Event::Changed(tab)); Ok(()) })), &mut 0)?;
        core.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |_, _| { post(Event::Changed(tab)); Ok(()) })),
            &mut 0,
        )?;
        core.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(
            &ContextMenuRequestedEventHandler::create(Box::new(move |core, args| {
                let Some(args) = args else { return Ok(()) };
                let (items, under) = (menu_items(&args.MenuItems()?)?, under(&args.ContextMenuTarget()?));
                let at = get(|v| args.Location(v));
                args.SetHandled(true)?;
                let request = MenuRequest { deferral: args.GetDeferral()?, args };
                let unsure = under.editable && under.selection.is_none();
                let menu = Event::PageMenu { tab, request, items, under, x: at.x, y: at.y };
                match core.filter(|_| unsure) {
                    Some(core) => ask_word(&core, menu),
                    None => post(menu),
                }
                Ok(())
            })),
            &mut 0,
        )?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        core.add_ScriptDialogOpening(
            &ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let kind = match get(|v| args.Kind(v)) {
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => DialogKind::Confirm,
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => DialogKind::Ask,
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD => DialogKind::Leave,
                    _ => DialogKind::Say,
                };
                let short = |t: String, most: usize| t.chars().take(most).collect::<String>();
                let from = Url::parse(&text(|v| args.Uri(v))).map(|u| browser_core::address::display_host(&u)).unwrap_or_default();
                let request = DialogRequest { kind, text: short(text(|v| args.Message(v)), 2000), value: short(text(|v| args.DefaultText(v)), 2000), from, deferral: args.GetDeferral()?, args };
                post(Event::Dialog { tab, request });
                Ok(())
            })),
            &mut 0,
        )?;
        if let Ok(asks) = core.cast::<ICoreWebView2_10>() {
            asks.add_BasicAuthenticationRequested(
                &BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let from = Url::parse(&text(|v| args.Uri(v))).map(|u| browser_core::address::display_host(&u)).unwrap_or_default();
                    args.SetCancel(true)?;
                    let request = SignInRequest { from, deferral: args.GetDeferral()?, args };
                    post(Event::SignIn { tab, request });
                    Ok(())
                })),
                &mut 0,
            )?;
        }
        core.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| { post(Event::PageClosedItself(tab)); Ok(()) })),
            &mut 0,
        )?;
        core.cast::<ICoreWebView2_14>()?.add_ServerCertificateErrorDetected(
            &ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
                // Only noted, so the address bar never shows a lock. The engine's own warning stays in charge.
                if let Some(args) = args
                    && let Ok(url) = Url::parse(&text(|v| args.RequestUri(v)))
                    && let Some(host) = url.host_str()
                {
                    post(Event::BadCertificate { tab, host: host.to_owned() });
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let kind = get(|v| args.PermissionKind(v));
                if kind == COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY {
                    return Ok(());
                }
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?.SetSavesInProfile(false)?;
                let kind = permission_name(kind);
                if let Ok(origin) = Url::parse(&text(|v| args.Uri(v)))
                    && permission::decide(kind, &origin) == PermissionAction::Ask
                {
                    let deferral = args.GetDeferral()?;
                    post(Event::Permission { tab, request: PermissionRequest { kind, origin, args, deferral } });
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if flag(|v| args.IsUserInitiated(v)) {
                    let deferral = args.GetDeferral()?;
                    let held = |key: u16| GetAsyncKeyState(key.into()) < 0;
                    let behind = held(VK_CONTROL.0) && !held(VK_SHIFT.0);
                    post(Event::NewWindow { tab, opener: Opener { args, deferral }, behind });
                } else {
                    args.SetHandled(true)?;
                    post(Event::PopupBlocked { tab, url: text(|v| args.Uri(v)) });
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let operation = args.DownloadOperation()?;
                operation.add_BytesReceivedChanged(
                    &BytesReceivedChangedEventHandler::create(Box::new(|_, _| { post(Event::DownloadChanged); Ok(()) })), &mut 0)?;
                operation.add_StateChanged(
                    &StateChangedEventHandler::create(Box::new(|_, _| { post(Event::DownloadChanged); Ok(()) })), &mut 0)?;
                let path = text(|v| args.ResultFilePath(v));
                // Dust shows downloads itself. Programs stay in the engine's list too: SmartScreen may ask about them, and it only asks there.
                args.SetHandled(!is_risky(&path))?;
                if ASK_WHERE.get() || is_risky(&path) {
                    let deferral = args.GetDeferral()?;
                    post(Event::DownloadPlace { tab, request: PlaceRequest { args, operation, path, deferral } });
                    return Ok(());
                }
                post(Event::Download { tab, operation, path });
                Ok(())
            })),
            &mut 0,
        )?;
        core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let kind = get(|v| args.ProcessFailedKind(v));
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    post(Event::EngineExited);
                } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    post(Event::PageCrashed(tab));
                }
                Ok(())
            })),
            &mut 0,
        )?;
        // Older engines can't save pages this way; there, saving says that it failed.
        if let Ok(saver) = core.cast::<ICoreWebView2_25>() {
            saver.add_SaveAsUIShowing(
                &SaveAsUIShowingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    args.SetSuppressDefaultDialog(true)?;
                    let deferral = args.GetDeferral()?;
                    post(Event::SavePage { tab, request: SaveRequest { args, deferral } });
                    Ok(())
                })),
                &mut 0,
            )?;
        }
        core.GetDevToolsProtocolEventReceiver(w!("Security.visibleSecurityStateChanged"))?.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    post(Event::Connection { tab, message: text(|v| args.ParameterObjectAsJson(v)) });
                }
                Ok(())
            })),
            &mut 0,
        )?;
        core.cast::<ICoreWebView2_15>()?.add_FaviconChanged(
            &FaviconChangedEventHandler::create(Box::new(move |core, _| {
                if let Some(core) = core {
                    read_icon(&core, tab)?;
                }
                Ok(())
            })),
            &mut 0,
        )?;
        let sound: ICoreWebView2_8 = core.cast()?;
        sound.add_IsDocumentPlayingAudioChanged(
            &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| { post(Event::Changed(tab)); Ok(()) })), &mut 0)?;
        sound.add_IsMutedChanged(
            &IsMutedChangedEventHandler::create(Box::new(move |_, _| { post(Event::Changed(tab)); Ok(()) })), &mut 0)?;
        add_shortcuts(controller, true, move |found| Event::TabShortcut(tab, found))?;
        controller.add_GotFocus(&FocusChangedEventHandler::create(Box::new(move |_, _| {
            post(Event::PageEntered(tab));
            Ok(())
        })), &mut 0)?;
        Ok(core)
    }
}

fn under(target: &ICoreWebView2ContextMenuTarget) -> Under {
    unsafe {
        // Whether there is a picture's address is said wrong now and then, so only the texts count.
        let some = |text: String| Some(text).filter(|t| !t.is_empty());
        Under {
            kind: match get(|v| target.Kind(v)) {
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => UnderKind::Picture,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => UnderKind::Sound,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => UnderKind::Video,
                _ => UnderKind::Page,
            },
            link: some(text(|v| target.LinkUri(v))),
            source: some(text(|v| target.SourceUri(v))),
            selection: some(text(|v| target.SelectionText(v))),
            editable: flag(|v| target.IsEditable(v)),
            word: None,
        }
    }
}

/// What the engine can do with what was right-clicked. Dust makes its own menu, and only borrows single lines from here.
fn menu_items(found: &ICoreWebView2ContextMenuItemCollection) -> Result<Vec<MenuItem>> {
    let mut items = Vec::new();
    unsafe {
        for i in 0..get(|v| found.Count(v)) {
            let item = found.GetValueAtIndex(i)?;
            let kind = get(|v| item.Kind(v));
            let name = text(|v| item.Name(v));
            if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
                continue;
            }
            let line = kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR;
            // "&" marks the letter that chooses the line; "&&" is a real one.
            let label = text(|v| item.Label(v)).replace("&&", "\u{1}").replace('&', "").replace('\u{1}', "&");
            items.push(MenuItem {
                id: if line { 0 } else { get(|v| item.CommandId(v)) },
                label,
                name,
                enabled: flag(|v| item.IsEnabled(v)),
                checked: flag(|v| item.IsChecked(v)),
            });
        }
    }
    Ok(items)
}

/// Looks for the part of a page that is there to be read. The page could give any answer, so it is checked as plain text.
pub fn read_article(core: &ICoreWebView2, tab: TabId, show: bool) -> Result<()> {
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
        post(Event::Article { tab, article: Article::parse(&answer), show });
        Ok(())
    }));
    unsafe { core.ExecuteScript(&HSTRING::from(include_str!("../ui/reader.js")), &done) }
}

/// What a page has to be read, or shown.
#[derive(Default)]
pub struct PageWords {
    pub text: String,
    pub pdf: Option<Vec<u8>>,
    /// How it looks, as a JPEG in base64. Only taken when it has hardly any words.
    pub picture: Option<String>,
}

/// With fewer letters than this, a page is likely to be something to look at.
const HARDLY_ANY: usize = 300;
/// How long the parts of a page that come from other sites have to answer, in milliseconds.
const PARTS_MS: &str = "350";

/// The parts of its pages that come from elsewhere are only reachable one by one.
fn follow_frames(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    fn keep(tab: TabId, frame: ICoreWebView2Frame) {
        let Ok(frame) = frame.cast::<ICoreWebView2Frame2>() else { return };
        if let Ok(deeper) = frame.cast::<ICoreWebView2Frame7>() {
            unsafe {
                let _ = deeper.add_FrameCreated(&FrameChildFrameCreatedEventHandler::create(Box::new(move |_, args| {
                    if let Some(frame) = args.and_then(|a| a.Frame().ok()) {
                        keep(tab, frame);
                    }
                    Ok(())
                })), &mut 0);
            }
        }
        FRAMES.with_borrow_mut(|f| {
            let list = f.entry(tab).or_default();
            list.retain(is_there);
            list.push(frame);
        });
    }
    let core = core.cast::<ICoreWebView2_4>()?;
    unsafe {
        core.add_FrameCreated(&FrameCreatedEventHandler::create(Box::new(move |_, args| {
            if let Some(frame) = args.and_then(|a| a.Frame().ok()) {
                keep(tab, frame);
            }
            Ok(())
        })), &mut 0)
    }
}

fn is_there(frame: &ICoreWebView2Frame2) -> bool {
    !flag(|v| unsafe { frame.IsDestroyed(v) })
}

pub fn forget_frames(tab: TabId) {
    FRAMES.with_borrow_mut(|f| f.remove(&tab));
}

/// The words of a page and of the parts in it. What is typed into its boxes is not among them, nor what it hides.
pub fn read_page(core: &ICoreWebView2, tab: TabId, look: bool, then: impl Fn(PageWords) + 'static) -> Result<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let frames: Vec<_> = FRAMES.with_borrow(|f| f.get(&tab).map(|l| l.iter().filter(|f| is_there(f)).take(40).cloned().collect()).unwrap_or_default());
    let parts: Rc<RefCell<Vec<String>>> = Rc::default();
    for frame in &frames {
        let parts = parts.clone();
        let heard = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
            parts.borrow_mut().extend(serde_json::from_str::<String>(&answer).ok().filter(|t| t.chars().count() > 40));
            Ok(())
        }));
        // Those too small to read anything in are there for something else.
        unsafe {
            let _ = frame.ExecuteScript(w!("innerWidth > 200 && innerHeight > 100 ? (document.body?.innerText ?? '').replace(/[ \\t\\u00a0]+/g, ' ').replace(/\\n\\s*\\n\\s*/g, '\\n\\n').trim().slice(0, 200000) : ''"), &heard);
        }
    }
    let then = Rc::new(then);
    let page = core.clone();
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, answer| {
        let mut answer: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
        let value = &mut answer["result"]["value"];
        if let Some(pdf) = value["pdf"].as_str().and_then(|p| STANDARD.decode(p).ok()).filter(|p| !p.is_empty()) {
            then(PageWords { pdf: Some(pdf), ..Default::default() });
            return Ok(());
        }
        let mut text = value["text"].as_str().unwrap_or_default().to_owned();
        for part in parts.borrow().iter() {
            text.push_str("\n\n");
            text.push_str(part);
        }
        if !look || text.chars().count() >= HARDLY_ANY {
            then(PageWords { text, ..Default::default() });
            return Ok(());
        }
        let (next, words) = (then.clone(), text.clone());
        let seen = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, answer| {
            let answer: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
            next(PageWords { text: words.clone(), pdf: None, picture: answer["data"].as_str().filter(|d| !d.is_empty() && d.len() < 5_000_000).map(str::to_owned) });
            Ok(())
        }));
        if unsafe { page.CallDevToolsProtocolMethod(w!("Page.captureScreenshot"), w!("{\"format\":\"jpeg\",\"quality\":70}"), &seen) }.is_err() {
            then(PageWords { text, ..Default::default() });
        }
        Ok(())
    }));
    let script = include_str!("../ui/read.js").replace("WAIT", if frames.is_empty() { "0" } else { PARTS_MS });
    let question = serde_json::json!({ "expression": script, "awaitPromise": true, "returnByValue": true });
    unsafe { core.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &HSTRING::from(question.to_string()), &done) }
}

/// The original document from the engine's resource cache. Never refetch it:
/// doing so could change the page or repeat a form submission.
pub fn read_source(core: &ICoreWebView2, window: WindowId, url: String) -> Result<()> {
    let page=core.clone();let requested=url.clone();
    let done=CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |error,answer| {
        let tree:serde_json::Value=serde_json::from_str(&answer).unwrap_or_default();
        let Some(frame)=tree["frameTree"]["frame"]["id"].as_str().filter(|_|error.is_ok()) else {
            post(Event::SourceReady{window,url:requested.clone(),text:None});return Ok(())
        };
        let url=requested.clone();
        let content=CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |error,answer| {
            use base64::{Engine,engine::general_purpose::STANDARD};
            let value:serde_json::Value=serde_json::from_str(&answer).unwrap_or_default();
            let text=value["content"].as_str().filter(|s|error.is_ok()&&s.len()<=8*1024*1024).and_then(|s| {
                if value["base64Encoded"]==true {String::from_utf8(STANDARD.decode(s).ok()?).ok()} else {Some(s.to_owned())}
            });
            post(Event::SourceReady{window,url:url.clone(),text});Ok(())
        }));
        let params=serde_json::json!({"frameId":frame,"url":requested});
        if unsafe {page.CallDevToolsProtocolMethod(w!("Page.getResourceContent"),&HSTRING::from(params.to_string()),&content)}.is_err() {
            post(Event::SourceReady{window,url:requested.clone(),text:None});
        }
        Ok(())
    }));
    unsafe {core.CallDevToolsProtocolMethod(w!("Page.getFrameTree"),w!("{}"),&done)}
}

/// Reads the name of the error on the engine's own page about it. Its events tell many of them only as "unknown".
pub fn error_name(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
        let name: Option<String> = serde_json::from_str(&answer).unwrap_or_default();
        if let Some(name) = name.filter(|n| n.len() < 80) {
            post(Event::ErrorName { tab, name });
        }
        Ok(())
    }));
    let script = "location.protocol === 'chrome-error:' || document.querySelector('#main-frame-error, .neterror') ? (/(ERR|DNS)_[A-Z0-9_]+/.exec(document.documentElement.textContent) || [null])[0] : null";
    unsafe { core.ExecuteScript(&HSTRING::from(script), &done) }
}

/// Lets the button of a page in Chrome's store work.
pub fn help_store(core: &ICoreWebView2) -> Result<()> {
    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.ExecuteScript(&HSTRING::from(include_str!("../ui/store.js")), &done) }
}

/// Lets a hidden page rest. The engine wakes it when it is shown, and refuses when the page is still busy.
/// Before that the page is asked whether it could be loaded again without losing anything, as a sleeping one cannot answer.
pub fn sleep(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    let page = core.clone();
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
        let page = page.clone();
        // A call goes on while nobody speaks. The engine itself would cut it off.
        in_call(&page.clone(), move |calls| if !calls {
            let (next, place) = (page.clone(), serde_json::from_str::<Option<Place>>(&answer).unwrap_or_default());
            let told = move |list: serde_json::Value| {
                let steps: Vec<_> = list["entries"].as_array().into_iter().flatten()
                    .map(|e| Step { url: e["url"].as_str().unwrap_or_default().to_owned(), form: e["transitionType"] == "form_submit" }).collect();
                let trail = Trail::read(&steps, list["currentIndex"].as_u64().unwrap_or(u64::MAX) as usize);
                let place = place.clone().zip(trail).map(|(place, trail)| Place { trail, ..place });
                post(Event::CanGo { tab, place });
                let _ = suspend(&next, tab);
            };
            if ask(&page, "Page.getNavigationHistory", serde_json::json!({}), told).is_err() {
                let _ = suspend(&page, tab);
            }
        })
    }));
    unsafe { core.ExecuteScript(&HSTRING::from(include_str!("../ui/rest.js")), &done) }
}

/// Asks whether a website has a session here, or was left on purpose a moment ago.
pub fn has_session(core: &ICoreWebView2, url: &Url, then: impl Fn(bool) + 'static) -> Result<()> {
    ask(core, "Network.getCookies", serde_json::json!({ "urls": [url.as_str()] }), move |found| {
        // Without an answer nothing is changed.
        let Some(all) = found["cookies"].as_array() else { return then(true) };
        then(all.iter().filter_map(|c| c["name"].as_str()).any(|n| n.ends_with("better-auth.session_token") || n == "dust_out"));
    })
}

/// Keeps a session for one website, where no page can read it.
pub fn keep_session(core: &ICoreWebView2, url: &Url, name: &str, value: &str, expires: u64, then: impl Fn(bool) + 'static) -> Result<()> {
    let with = serde_json::json!({ "url": url.origin().ascii_serialization(), "name": name, "value": value, "path": "/", "httpOnly": true, "secure": url.scheme() == "https", "sameSite": "Lax", "expires": expires });
    ask(core, "Network.setCookie", with, move |done| then(done["success"] == true))
}

/// One question to the engine about a page, and its answer.
fn ask(core: &ICoreWebView2, method: &str, with: serde_json::Value, then: impl Fn(serde_json::Value) + 'static) -> Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, answer| {
        then(serde_json::from_str(&answer).unwrap_or_default());
        Ok(())
    }));
    unsafe { core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(with.to_string()), &done) }
}

/// Whether the page is connected to someone directly, as in a call. It is asked from outside, so that the page notices nothing.
fn in_call(core: &ICoreWebView2, then: impl Fn(bool) + 'static) -> Result<()> {
    use serde_json::json;
    thread_local!(static COUNT: Cell<u32> = const { Cell::new(0) });
    COUNT.set(COUNT.get().wrapping_add(1));
    // Two questions at once must not throw away what the other one holds.
    let (page, then, group) = (core.clone(), Rc::new(then), format!("dust-call-{}", COUNT.get()));
    // A call in a frame of another site cannot be seen from here, only that the frame may use the microphone or the camera.
    let first = "document.querySelector('iframe[allow*=microphone], iframe[allow*=camera], iframe[allow*=display-capture]') ? true : self.RTCPeerConnection?.prototype";
    ask(core, "Runtime.evaluate", json!({ "expression": first, "objectGroup": group, "silent": true }), move |found| {
        if found["result"]["value"] == true {
            return then(true);
        }
        let Some(kind) = found["result"]["objectId"].as_str() else { return then(false) };
        let (next, answer, otherwise, held) = (page.clone(), then.clone(), then.clone(), group.clone());
        let asked = ask(&page, "Runtime.queryObjects", json!({ "prototypeObjectId": kind, "objectGroup": group }), move |all| {
            let Some(all) = all["objects"]["objectId"].as_str() else { return answer(false) };
            let (page, last, otherwise, held) = (next.clone(), answer.clone(), answer.clone(), held.clone());
            let asked = ask(&next, "Runtime.callFunctionOn", json!({ "objectId": all, "returnByValue": true, "silent": true,
                "functionDeclaration": "function () { for (const c of this) if (c.connectionState === 'connected') return true; return false; }" }), move |calls| {
                let _ = ask(&page, "Runtime.releaseObjectGroup", json!({ "objectGroup": held }), |_| {});
                last(calls["result"]["value"] == true);
            });
            if asked.is_err() { otherwise(false) }
        });
        if asked.is_err() { otherwise(false) }
    })
}

/// Goes to where the page was before it was put away.
pub fn scroll_to(core: &ICoreWebView2, (x, y): (i32, i32)) -> Result<()> {
    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.ExecuteScript(&HSTRING::from(format!("scrollTo({{ left: {x}, top: {y}, behavior: 'instant' }})")), &done) }
}

/// Opens an address in the place of the one that shows, so that the engine's own list gets no step of its own.
pub fn open_instead(core: &ICoreWebView2, url: &Url) {
    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    let _ = unsafe { core.ExecuteScript(&HSTRING::from(format!("location.replace({})", serde_json::json!(url.as_str()))), &done) };
}

/// Runs this before the scripts of the next page, and only of that one.
pub fn before_next(core: &ICoreWebView2, script: &str) -> Result<()> {
    let number = Rc::new(RefCell::new(HSTRING::new()));
    let kept = number.clone();
    let added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
        *kept.borrow_mut() = HSTRING::from(id);
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &added)?;
        core.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(move |core, _| {
            let id = number.take();
            if let Some(core) = core.filter(|_| !id.is_empty()) {
                let _ = core.RemoveScriptToExecuteOnDocumentCreated(&id);
            }
            Ok(())
        })), &mut token)
    }
}

/// The number of the page's main frame, by which the engine tells which process it is in.
pub fn frame_of(core: &ICoreWebView2) -> Option<u32> {
    let mut frame = 0;
    unsafe { core.cast::<ICoreWebView2_20>().ok()?.FrameId(&mut frame).ok()? };
    Some(frame)
}

/// Asks how much memory everything takes. Fails with engines that can't tell.
pub fn weigh(environment: &ICoreWebView2Environment, then: impl Fn(Weights) + 'static) -> Result<()> {
    let done = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |_, list| {
        let own = crate::window::memory_of(std::process::id());
        let mut weights = Weights { all: own, parts: vec![Part { process: std::process::id(), kind: PartKind::Dust, bytes: own, pages: Vec::new() }], ..Default::default() };
        let Some(list) = list else { then(weights); return Ok(()) };
        for i in 0..get(|v| unsafe { list.Count(v) }) {
            let Ok(process) = (unsafe { list.GetValueAtIndex(i) }) else { continue };
            let Ok(info) = (unsafe { process.ProcessInfo() }) else { continue };
            let number = get(|v| unsafe { info.ProcessId(v) }) as u32;
            let bytes = crate::window::memory_of(number);
            let mut kind = COREWEBVIEW2_PROCESS_KIND::default();
            let _ = unsafe { info.Kind(&mut kind) };
            let kind = match kind {
                COREWEBVIEW2_PROCESS_KIND_BROWSER => PartKind::Engine,
                COREWEBVIEW2_PROCESS_KIND_RENDERER => PartKind::Page,
                COREWEBVIEW2_PROCESS_KIND_GPU => PartKind::Graphics,
                _ => PartKind::Helper,
            };
            weights.all += bytes;
            let mut pages = std::collections::HashSet::new();
            // The engine's iterator doesn't keep its list alive, and reading on without it ends the program.
            let all = unsafe { process.AssociatedFrameInfos() };
            if let Some(frames) = all.as_ref().ok().and_then(|f| unsafe { f.GetIterator().ok() }) {
                while flag(|v| unsafe { frames.HasCurrent(v) }) {
                    let Ok(mut frame) = (unsafe { frames.GetCurrent() }) else { break };
                    while let Some(above) = frame.cast::<ICoreWebView2FrameInfo2>().ok().and_then(|f| unsafe { f.ParentFrameInfo().ok() }) {
                        frame = above;
                    }
                    if let Ok(frame) = frame.cast::<ICoreWebView2FrameInfo2>() {
                        pages.insert(get(|v| unsafe { frame.FrameId(v) }));
                    }
                    if !flag(|v| unsafe { frames.MoveNext(v) }) { break }
                }
            }
            weights.parts.push(Part { process: number, kind, bytes, pages: pages.iter().copied().collect() });
            // A process with two pages stays when one of them is closed.
            if pages.len() == 1 {
                for page in pages { *weights.pages.entry(page).or_default() += bytes; }
            }
        }
        then(weights);
        Ok(())
    }));
    unsafe { environment.cast::<ICoreWebView2Environment13>()?.GetProcessExtendedInfos(&done) }
}

/// Lets one of Dust's own pages sleep until it is shown again.
/// Asks the engine to keep less of a page in memory while nobody looks at it.
pub fn keep_less(core: &ICoreWebView2, less: bool) {
    unsafe {
        if let Ok(core) = core.cast::<ICoreWebView2_19>() {
            let _ = core.SetMemoryUsageTargetLevel(if less { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL });
        }
    }
}

pub fn rest(core: &ICoreWebView2) -> Result<()> {
    unsafe { core.cast::<ICoreWebView2_3>()?.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())))) }
}

fn suspend(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    let done = TrySuspendCompletedHandler::create(Box::new(move |result, slept| {
        if result.is_ok() && slept {
            post(Event::Slept(tab));
        }
        Ok(())
    }));
    unsafe { core.cast::<ICoreWebView2_3>()?.TrySuspend(&done) }
}

const ICON_LIMIT: usize = 64 * 1024;

fn read_icon(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    let page = text(|v| unsafe { core.Source(v) });
    let core: ICoreWebView2_15 = core.cast()?;
    // Without one of its own, the engine would give a plain globe.
    if text(|v| unsafe { core.FaviconUri(v) }).is_empty() {
        post(Event::Icon { tab, page, png: Vec::new() });
        return Ok(());
    }
    let done = GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
        let mut png = Vec::new();
        if let (Ok(()), Some(stream)) = (result, stream) {
            let mut part = [0u8; 4096];
            loop {
                let mut read = 0;
                let ok = unsafe { stream.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut read)) };
                if ok.is_err() || read == 0 {
                    break;
                }
                png.extend_from_slice(&part[..read as usize]);
                if png.len() > ICON_LIMIT {
                    png.clear();
                    break;
                }
            }
        }
        post(Event::Icon { tab, page: page.clone(), png });
        Ok(())
    }));
    unsafe { core.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done) }
}

pub fn print(core: &ICoreWebView2) -> Result<()> {
    unsafe { core.cast::<ICoreWebView2_16>()?.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) }
}

pub fn save_page(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    let done = ShowSaveAsUICompletedHandler::create(Box::new(move |error, result| {
        if error.is_err() || !matches!(result, COREWEBVIEW2_SAVE_AS_UI_RESULT_SUCCESS | COREWEBVIEW2_SAVE_AS_UI_RESULT_CANCELLED) {
            post(Event::SaveFailed(tab));
        }
        Ok(())
    }));
    unsafe { core.cast::<ICoreWebView2_25>()?.ShowSaveAsUI(&done) }
}

/// Shows Windows' save dialog, since the engine's own never appears, and passes the answer on.
pub fn choose_where_to_save(hwnd: HWND, request: SaveRequest) {
    let SaveRequest { args, deferral } = request;
    unsafe {
        let html = matches!(text(|v| args.ContentMimeType(v)).as_str(), "text/html" | "application/xhtml+xml");
        let suggested = text(|v| args.SaveAsFilePath(v));
        let saved = match crate::window::save_dialog(hwnd, Path::new(&suggested), html) {
            Some((path, kind)) => args.SetSaveAsFilePath(&HSTRING::from(path.as_str()))
                .and_then(|()| args.SetAllowReplace(true)) // the dialog has already asked
                .and_then(|()| args.SetKind(match kind {
                    1 => COREWEBVIEW2_SAVE_AS_KIND_SINGLE_FILE,
                    2 => COREWEBVIEW2_SAVE_AS_KIND_COMPLETE,
                    3 => COREWEBVIEW2_SAVE_AS_KIND_HTML_ONLY,
                    _ => COREWEBVIEW2_SAVE_AS_KIND_DEFAULT,
                }))
                .is_ok(),
            None => false,
        };
        if !saved {
            let _ = args.SetCancel(true);
        }
        let _ = deferral.Complete();
    }
}

/// Asks the engine to report on the connection of the page that is showing now.
pub fn check_connection(core: &ICoreWebView2) -> Result<()> {
    // Turning these reports on always sends the current one.
    for method in [w!("Security.disable"), w!("Security.enable")] {
        unsafe {
            core.CallDevToolsProtocolMethod(method, w!("{}"), &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        }
    }
    Ok(())
}

/// Reloads without using saved copies of files.
pub fn hard_reload(core: &ICoreWebView2) -> Result<()> {
    unsafe {
        core.CallDevToolsProtocolMethod(w!("Page.reload"), w!("{\"ignoreCache\":true}"),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))))
    }
}

#[derive(Clone, Copy)]
pub enum Edit {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Does in the page what the keys for it would do.
pub fn edit(core: &ICoreWebView2, what: Edit) -> Result<()> {
    let name = match what { Edit::Cut => "cut", Edit::Copy => "copy", Edit::Paste => "paste", Edit::SelectAll => "selectAll" };
    let key = serde_json::json!({ "type": "rawKeyDown", "commands": [name] });
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.CallDevToolsProtocolMethod(w!("Input.dispatchKeyEvent"), &HSTRING::from(key.to_string()), &done) }
}

/// Says so when there is nothing to cut or copy, or no box to paste into. A menu line that does nothing looks broken.
/// What is inside another site's frame can't be seen from here, so there it stays quiet.
pub fn check_edit(core: &ICoreWebView2, tab: TabId, what: Edit) {
    let (part, advice) = match what {
        Edit::Cut => ("cut", "There is nothing to cut. Select something you typed first."),
        Edit::Copy => ("copy", "There is nothing to copy. Select some text on the page first."),
        Edit::Paste => ("paste", "Click in the box you want to paste into first."),
        Edit::SelectAll => return,
    };
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
        if answer == "false" {
            post(Event::NothingToEdit { tab, advice });
        }
        Ok(())
    }));
    let _ = unsafe { core.ExecuteScript(&HSTRING::from(format!("{}(\"{part}\")", include_str!("../ui/edit.js").trim_end())), &done) };
}

/// Types over what is selected in a box, as if the person did, so that it can be undone.
pub fn type_over(core: &ICoreWebView2, text: &str) -> Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.CallDevToolsProtocolMethod(w!("Input.insertText"), &HSTRING::from(serde_json::json!({ "text": text }).to_string()), &done) }
}

thread_local! {
    /// Menus that wait to hear which word is under the mouse.
    static WAITING: RefCell<(u64, HashMap<u64, Event>)> = RefCell::default();
}

fn word_script(pick: bool) -> HSTRING {
    HSTRING::from(format!("{}({pick})", include_str!("../ui/word.js").trim_end()))
}

/// The engine's own dictionary does not start at all in some runs, so Dust looks at the word itself.
fn ask_word(core: &ICoreWebView2, menu: Event) {
    let number = WAITING.with_borrow_mut(|(last, all)| { *last += 1; all.insert(*last, menu); *last });
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
        menu_ready(number, serde_json::from_str(&answer).unwrap_or_default());
        Ok(())
    }));
    if unsafe { core.ExecuteScript(&word_script(false), &done) }.is_err() {
        return menu_ready(number, None);
    }
    let window = dispatcher().0 as isize;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        crate::events::tell_from_afar(window, crate::events::Distant::MenuLate(number));
    });
}

/// Opens a menu that waited, once.
pub fn menu_ready(number: u64, found: Option<String>) {
    if let Some(mut menu) = WAITING.with_borrow_mut(|(_, all)| all.remove(&number)) {
        if let Event::PageMenu { under, .. } = &mut menu {
            under.word = found.filter(|w| w.chars().count() <= 80);
        }
        post(menu);
    }
}

/// Writes something else in place of the word at the cursor.
pub fn replace_word(core: &ICoreWebView2, text: &str) -> Result<()> {
    let (own, text) = (core.clone(), text.to_owned());
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| if answer == "null" { Ok(()) } else { type_over(&own, &text) }));
    unsafe { core.ExecuteScript(&word_script(true), &done) }
}

/// Takes a picture of what the page shows.
pub fn picture(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, answer| {
        use base64::Engine;
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
        let png = base64::engine::general_purpose::STANDARD.decode(answer["data"].as_str().unwrap_or_default()).unwrap_or_default();
        post(Event::Picture { tab, png });
        Ok(())
    }));
    unsafe { core.CallDevToolsProtocolMethod(w!("Page.captureScreenshot"), w!("{\"format\":\"png\"}"), &done) }
}

/// What our own views show before their page is drawn.
pub fn set_background(controller: &ICoreWebView2Controller, core: &ICoreWebView2, dark: bool, color: &str) {
    set_dark(core, dark);
    unsafe {
        let _ = controller.cast::<ICoreWebView2Controller2>().and_then(|c| c.SetDefaultBackgroundColor(self::color(color)));
    }
}

/// "#rrggbb" as the engine wants it.
pub fn color(text: &str) -> COREWEBVIEW2_COLOR {
    let n = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    COREWEBVIEW2_COLOR { A: 255, R: (n >> 16) as u8, G: (n >> 8) as u8, B: n as u8 }
}

pub fn set_dark(core: &ICoreWebView2, dark: bool) {
    let scheme = if dark { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT };
    unsafe {
        let _ = core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile()?.SetPreferredColorScheme(scheme));
    }
}

/// Darkens pages that have no dark look of their own. What a page is told stays the same.
pub fn darken(core: &ICoreWebView2, on: bool) {
    let with = if on { serde_json::json!({ "enabled": true }) } else { serde_json::json!({}) };
    let _ = ask(core, "Emulation.setAutoDarkModeOverride", with, |_| {});
}

pub fn pause_media(core: &ICoreWebView2) {
    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = core.ExecuteScript(&HSTRING::from("document.querySelectorAll('video, audio').forEach(m => m.pause())"), &done);
    }
}

/// Forgets one kind of thing in the whole profile. Clearing browsing data leaves saved passwords and extensions alone.
pub fn clear(core: &ICoreWebView2, what: Cleared) -> Result<()> {
    let kinds = match what {
        Cleared::Browsing => COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
            | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY | COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
        Cleared::Passwords => COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
        Cleared::Autofill => COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
    };
    unsafe {
        let profile: ICoreWebView2Profile2 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        profile.ClearBrowsingData(kinds, &ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
            post(Event::Cleared { ok: result.is_ok(), what });
            Ok(())
        })))
    }
}

/// Forgets what came into the profile since then, in seconds since 1970.
pub fn clear_since(core: &ICoreWebView2, history: bool, cookies: bool, cache: bool, downloads: bool, since: u64) -> Result<()> {
    let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
    for (on, kind) in [(history, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY), (cookies, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE),
        (cache, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE), (downloads, COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY)] {
        if on {
            kinds |= kind;
        }
    }
    let done = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
        post(Event::Cleared { ok: result.is_ok(), what: Cleared::Browsing });
        Ok(())
    }));
    unsafe {
        let profile: ICoreWebView2Profile2 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        if since == 0 { profile.ClearBrowsingData(kinds, &done) } else { profile.ClearBrowsingDataInTimeRange(kinds, since as f64, f64::MAX, &done) }
    }
}

/// Forgets what is chosen for the end, and tells when it is gone.
pub fn sweep(core: &ICoreWebView2, what: browser_core::stores::Sweep) -> Result<()> {
    let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
    for (on, kind) in [(what.history, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY),
        (what.cookies, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE), (what.cache, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE)] {
        if on {
            kinds |= kind;
        }
    }
    unsafe {
        let profile: ICoreWebView2Profile2 = core.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        profile.ClearBrowsingData(kinds, &ClearBrowsingDataCompletedHandler::create(Box::new(|_| {
            post(Event::Swept);
            Ok(())
        })))
    }
}

/// The cookies of a page and of every site it loaded something from, with the addresses of those sites.
fn page_cookies(core: &ICoreWebView2, url: &str, then: impl Fn(Vec<serde_json::Value>, Vec<String>) + 'static) -> Result<()> {
    use serde_json::json;
    // Asked in a world of its own, where the page can't have changed what the answer is made with.
    const LOADED: &str = "[...new Set([...performance.getEntriesByType('resource').map(e => e.name), ...[...document.querySelectorAll('[src]')].map(n => n.src)]
        .map(a => { try { const u = new URL(a, location.href); return /^https?:$/.test(u.protocol) ? u.origin + '/' : ''; } catch { return ''; } }).filter(Boolean))].slice(0, 300)";
    let (page, url, then) = (core.clone(), url.to_owned(), Rc::new(then));
    ask(core, "Page.getFrameTree", json!({}), move |tree| {
        let (next, url, then) = (page.clone(), url.clone(), then.clone());
        let world = json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": "dust" });
        let _ = ask(&page, "Page.createIsolatedWorld", world, move |world| {
            let (last, url, then) = (next.clone(), url.clone(), then.clone());
            let question = json!({ "expression": LOADED, "contextId": world["executionContextId"], "returnByValue": true, "silent": true });
            let _ = ask(&next, "Runtime.evaluate", question, move |found| {
                let mut urls = vec![url.clone()];
                urls.extend(found["result"]["value"].as_array().into_iter().flatten().filter_map(|u| u.as_str().map(str::to_owned)));
                let (then, asked) = (then.clone(), urls.clone());
                let _ = ask(&last, "Network.getCookies", json!({ "urls": urls }), move |answer| {
                    then(answer["cookies"].as_array().cloned().unwrap_or_default(), asked.clone());
                });
            });
        });
    })
}

fn host_of(url: &str) -> String {
    Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

/// Counts the cookies of a page, by the site they belong to.
pub fn count_cookies(core: &ICoreWebView2, tab: TabId, url: &str) -> Result<()> {
    let host = host_of(url);
    page_cookies(core, url, move |cookies, _| {
        post(Event::Cookies { tab, sites: cookie_sites(&host, cookies.iter().filter_map(|c| c["domain"].as_str())) });
    })
}

/// Deletes the cookies of a site on this page, and everything else it has stored. Without a name it is the page's own site.
pub fn clear_site(core: &ICoreWebView2, tab: TabId, url: &str, name: Option<String>) -> Result<()> {
    use serde_json::json;
    let (page, host, whole) = (core.clone(), host_of(url), name.is_none());
    page_cookies(core, url, move |cookies, urls| {
        let own = cookie_sites(&host, cookies.iter().filter_map(|c| c["domain"].as_str())).into_iter().filter(|s| s.own).map(|s| s.name);
        let names: Vec<String> = name.clone().map_or_else(|| own.chain([host.clone()]).collect(), |n| vec![n]);
        let goes = |domain: &str| names.iter().any(|n| is_part_of(domain, n));
        let mut steps: Vec<(&str, serde_json::Value)> = Vec::new();
        for c in cookies.iter().filter(|c| c["domain"].as_str().is_some_and(goes)) {
            let mut which = json!({ "name": c["name"], "domain": c["domain"], "path": c["path"] });
            if !c["partitionKey"].is_null() {
                which["partitionKey"] = c["partitionKey"].clone();
            }
            steps.push(("Network.deleteCookies", which));
        }
        let origins: std::collections::BTreeSet<String> = urls.iter().filter(|u| goes(&host_of(u))).filter_map(|u| site_of(&Url::parse(u).ok()?)).collect();
        steps.extend(origins.into_iter().map(|o| ("Storage.clearDataForOrigin", json!({ "origin": o, "storageTypes": "all" }))));
        let (left, well) = (Rc::new(Cell::new(steps.len())), Rc::new(Cell::new(true)));
        for (method, with) in steps {
            let (left, well, whole) = (left.clone(), well.clone(), whole);
            let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _| {
                well.set(well.get() && result.is_ok());
                left.set(left.get() - 1);
                if left.get() == 0 {
                    post(Event::SiteCleared { tab, ok: well.get(), whole });
                }
                Ok(())
            }));
            if unsafe { page.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(with.to_string()), &done) }.is_err() {
                return post(Event::SiteCleared { tab, ok: false, whole });
            }
        }
    })
}

/// Asks a page what it plays, after doing something with it. As if the person had clicked in it, which some of this needs.
pub fn media(core: &ICoreWebView2, tab: TabId, action: MediaAction, value: f64) -> Result<()> {
    let script = format!("{}({}, {})", include_str!("../ui/media.js").trim_end(), serde_json::json!(action), serde_json::json!(value));
    let question = serde_json::json!({ "expression": script, "awaitPromise": true, "returnByValue": true, "userGesture": true });
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, answer| {
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
        post(Event::Media { tab, media: Media::parse(&answer["result"]["value"].to_string()) });
        Ok(())
    }));
    unsafe { core.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &HSTRING::from(question.to_string()), &done) }
}

/// Lets the video that is watched fill the screen, or ends that. As if the person had clicked in the page, which this needs.
pub fn film_screen(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    let question = serde_json::json!({ "expression": include_str!("../ui/fullfilm.js"), "awaitPromise": true, "returnByValue": true, "userGesture": true });
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, answer| {
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
        post(Event::FilmScreen { tab, done: answer["result"]["value"] == true });
        Ok(())
    }));
    unsafe { core.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &HSTRING::from(question.to_string()), &done) }
}

fn extensions_of(core: &ICoreWebView2) -> Result<ICoreWebView2Profile7> {
    unsafe { core.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

pub fn add_extension(core: &ICoreWebView2, folder: &Path) -> Result<()> {
    let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(|result, added| {
        post(Event::ExtensionAdded(match (result, added) {
            (Ok(()), Some(added)) => Ok(text(|v| unsafe { added.Id(v) })),
            (Err(e), _) => Err(e.message()),
            _ => Err(String::new()),
        }));
        Ok(())
    }));
    unsafe { extensions_of(core)?.AddBrowserExtension(&HSTRING::from(folder.as_os_str()), &done) }
}

/// Makes the engine's extensions match Dust's own list: number, folder, and whether it is on.
/// The engine writes its list down late, so what was added just before a crash would be gone.
pub fn restore_extensions(core: &ICoreWebView2, ours: Vec<(String, std::path::PathBuf, bool)>) -> Result<()> {
    let enable = |found: &ICoreWebView2BrowserExtension, on| unsafe { found.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())))) };
    let profile = extensions_of(core)?;
    let again = profile.clone();
    let done = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| unsafe {
        result?;
        let Some(list) = list else { return Ok(()) };
        let mut there = HashMap::new();
        for i in 0..get(|v| list.Count(v)) {
            let found = list.GetValueAtIndex(i)?;
            there.insert(text(|v| found.Id(v)), found);
        }
        for (id, folder, on) in &ours {
            match there.get(id) {
                Some(found) if flag(|v| found.IsEnabled(v)) != *on => enable(found, *on)?,
                Some(_) => {}
                None => {
                    let on = *on;
                    let added = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |_, added| {
                        added.filter(|_| !on).map_or(Ok(()), |added| enable(&added, false))
                    }));
                    again.AddBrowserExtension(&HSTRING::from(folder.as_os_str()), &added)?;
                }
            }
        }
        Ok(())
    }));
    unsafe { profile.GetBrowserExtensions(&done) }
}

/// Finds an extension by its number, then switches it on or off, or removes it.
pub fn change_extension(core: &ICoreWebView2, id: String, on: Option<bool>) -> Result<()> {
    let done = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| unsafe {
        result?;
        let Some(list) = list else { return Ok(()) };
        for i in 0..get(|v| list.Count(v)) {
            let found = list.GetValueAtIndex(i)?;
            if text(|v| found.Id(v)) != id {
                continue;
            }
            return match on {
                Some(on) => found.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())))),
                None => {
                    let id = id.clone();
                    found.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(move |result| {
                        post(Event::ExtensionRemoved { id: id.clone(), ok: result.is_ok() });
                        Ok(())
                    })))
                }
            };
        }
        if on.is_none() {
            // Already gone from the engine, so only our own list still has it.
            post(Event::ExtensionRemoved { id: id.clone(), ok: true });
        }
        Ok(())
    }));
    unsafe { extensions_of(core)?.GetBrowserExtensions(&done) }
}

/// The page's search tool, reporting match counts as they change. Call once per view.
pub fn finder(core: &ICoreWebView2) -> Result<ICoreWebView2Find> {
    unsafe {
        let find = core.cast::<ICoreWebView2_28>()?.Find()?;
        find.add_MatchCountChanged(
            &FindMatchCountChangedEventHandler::create(Box::new(move |_, _| { post(Event::FindChanged); Ok(()) })), &mut 0)?;
        find.add_ActiveMatchIndexChanged(
            &FindActiveMatchIndexChangedEventHandler::create(Box::new(move |_, _| { post(Event::FindChanged); Ok(()) })),
            &mut 0,
        )?;
        Ok(find)
    }
}

pub fn start_find(environment: &ICoreWebView2Environment, find: &ICoreWebView2Find, term: &str) -> Result<()> {
    unsafe {
        let options = environment.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
        options.SetFindTerm(&HSTRING::from(term))?;
        options.SetShouldHighlightAllMatches(true)?;
        options.SetSuppressDefaultFindDialog(true)?;
        find.Start(&options, &FindStartCompletedHandler::create(Box::new(move |_| { post(Event::FindChanged); Ok(()) })))
    }
}

/// The number of the engine's own process.
pub fn process(core: &ICoreWebView2) -> u32 {
    get(|v| unsafe { core.BrowserProcessId(v) })
}
