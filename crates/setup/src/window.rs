//! The one window. What it shows is in `ui/setup.html`.

use crate::{Wish, newest::Asked, work::{self, Place}};
use browser_core::{bring, words::{self, tr}};
use serde::Deserialize;
use serde_json::json;
use std::{cell::RefCell, ffi::c_void, path::{Path, PathBuf}, sync::{Arc, mpsc}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{E_POINTER, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
            Gdi::{CreateSolidBrush, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext},
            Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result, w},
};

const SIZE: (i32, i32) = (820, 520);
const WM_NEWS: u32 = WM_APP + 1;
const WM_NEWEST: u32 = WM_APP + 2;
const PAGE: &str = include_str!("../ui/setup.html");
const LOGO: &str = include_str!("../../../design/logo/dust.svg");

/// What the page says.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Said {
    Ready,
    Start { desktop: bool, data: bool, close: bool },
    /// Another folder is looked into, or without one the folder in which Dust is or would be.
    Look { folder: Option<String> },
    /// Dust goes into this folder.
    Place { folder: String },
    /// The browsers whose things Dust should bring in when it opens.
    Open { #[serde(default)] bring: Vec<String> },
    /// The newer version comes too slowly, so the one in here will do.
    Skip,
    Minimize,
    Close,
}

/// What the work says, from its own thread.
enum News {
    Far(f64),
    /// What is done now, and with which version.
    Doing(&'static str, String),
    Done(std::result::Result<(), String>),
}

struct Setup {
    wish: Wish,
    place: Arc<Place>,
    asked: Arc<Asked>,
    core: Option<ICoreWebView2>,
    controller: Option<ICoreWebView2Controller>,
    news: Option<mpsc::Receiver<News>>,
}

thread_local! {
    static SETUP: RefCell<Option<Setup>> = const { RefCell::new(None) };
}

pub fn in_background() -> bool {
    cfg!(debug_assertions) && std::env::var_os("BROWSER_TEST_BACKGROUND").is_some()
}

pub fn language() -> String {
    if in_background() {
        return std::env::var("BROWSER_TEST_LANGUAGE").unwrap_or_default();
    }
    match unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF {
        0x01 => "ar",
        0x0A => "es",
        _ => "en",
    }.into()
}

pub fn tell(message: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("Dust"), MB_OK | MB_ICONWARNING);
    }
}

fn text(read: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut found = PWSTR::null();
    if read(&mut found).is_ok() { take_pwstr(found) } else { String::new() }
}

/// Without it there is nothing to draw this window with, and Dust could not run either. Says whether it is there now.
fn get_runtime(folder: &std::path::Path) -> bool {
    let ask = |text: &str| unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Dust"), MB_YESNO | MB_ICONINFORMATION) == IDYES };
    if !ask(&tr("Dust needs WebView2, a free part of Windows that this computer does not have. Get it from Microsoft now? It shows its own window and takes a few minutes.")) {
        return false;
    }
    let got = crate::runtime::get(folder);
    if loader::version(folder).is_some() {
        return true;
    }
    let why = got.err().unwrap_or_default();
    if ask(&format!("{}\n\n{}", tr("WebView2 couldn't be installed. Open its page to get it by hand?"), browser_core::say!("Details: {0}", why))) {
        unsafe {
            ShellExecuteW(None, w!("open"), w!("https://developer.microsoft.com/microsoft-edge/webview2/"), None, None, SW_SHOWNORMAL);
        }
    }
    false
}

pub fn open(wish: Wish, place: Place) -> std::result::Result<(), String> {
    // The engine wants a folder of its own, which goes again afterwards.
    let folder = std::env::temp_dir().join(format!("dust-setup-{}", std::process::id()));
    if loader::version(&folder).is_none() && !get_runtime(&folder) {
        tidy(&folder);
        return Ok(());
    }
    let shown = show(wish, place, &folder).map_err(|e| e.to_string());
    SETUP.set(None);
    tidy(&folder);
    shown
}

/// The engine holds its files for a few seconds after its last window.
fn tidy(folder: &std::path::Path) {
    loader::let_go();
    for _ in 0..100 {
        if std::fs::remove_dir_all(folder).is_ok() || !folder.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn show(wish: Wish, place: Place, folder: &std::path::Path) -> webview2_com::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(window_proc), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(), hbrBackground: CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x0D0C0C)), lpszClassName: w!("DustSetup"), ..Default::default()
        });
        let title = tr(if wish.remove { "Remove Dust" } else { "Install Dust" });
        let hwnd = CreateWindowExW(Default::default(), w!("DustSetup"), &HSTRING::from(title), WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN, 0, 0, SIZE.0, SIZE.1, None, None, Some(instance), None)?;
        let dpi = GetDpiForWindow(hwnd) as i32;
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut screen);
        let (r, width, height) = (screen.rcWork, SIZE.0 * dpi / 96, SIZE.1 * dpi / 96);
        let left = if in_background() { -4000 } else { (r.left + r.right - width) / 2 };
        SetWindowPos(hwnd, None, left, (r.top + r.bottom - height) / 2, width, height, SWP_NOZORDER | SWP_NOACTIVATE)?;
        let (round, dark) = (DWMWCP_ROUND, BOOL::from(true));
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &raw const round as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &raw const dark as *const c_void, 4);
        SETUP.set(Some(Setup { wish, place: Arc::new(place), asked: Arc::default(), core: None, controller: None, news: None }));

        let controller = make_view(hwnd, folder)?;
        let core = controller.CoreWebView2()?;
        let settings: ICoreWebView2Settings9 = core.Settings()?.cast()?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsNonClientRegionSupportEnabled(true)?;
        controller.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 0x0C, G: 0x0C, B: 0x0D })?;
        controller.SetBounds(RECT { left: 0, top: 0, right: width, bottom: height })?;
        core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if let Ok(said) = serde_json::from_str(&text(|v| args.WebMessageAsJson(v))) {
                    hear(hwnd, said);
                }
                Ok(())
            })),
            &mut 0,
        )?;
        let page = PAGE.replace("/*WORDS*/{}", &serde_json::to_string(&words::list()).unwrap_or("{}".into())).replace("LANGUAGE", words::now().code()).replace("<!--LOGO-->", LOGO);
        core.NavigateToString(&HSTRING::from(page))?;
        SETUP.with_borrow_mut(|s| if let Some(s) = s { (s.core, s.controller) = (Some(core), Some(controller)) });

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

fn make_view(hwnd: HWND, folder: &std::path::Path) -> webview2_com::Result<ICoreWebView2Controller> {
    let options = CoreWebView2EnvironmentOptions::default();
    #[cfg(debug_assertions)]
    unsafe {
        options.set_additional_browser_arguments(std::env::var("BROWSER_TEST_ARGUMENTS").unwrap_or_default());
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let folder = folder.to_path_buf();
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| loader::create(&folder, &folder, &options, &handler).map_err(webview2_com::Error::WindowsError)),
        Box::new(move |error, made| { error?; let _ = tx.send(made.ok_or_else(|| windows::core::Error::from(E_POINTER))); Ok(()) }),
    )?;
    let environment = rx.recv().map_err(|_| webview2_com::Error::SendError)??;
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe { environment.CreateCoreWebView2Controller(hwnd, &handler).map_err(webview2_com::Error::WindowsError) }),
        Box::new(move |error, made| { error?; let _ = tx.send(made.ok_or_else(|| windows::core::Error::from(E_POINTER))); Ok(()) }),
    )?;
    Ok(rx.recv().map_err(|_| webview2_com::Error::SendError)??)
}

fn say(message: serde_json::Value) {
    SETUP.with_borrow(|s| if let Some(core) = s.as_ref().and_then(|s| s.core.as_ref()) {
        unsafe {
            let _ = core.PostWebMessageAsJson(&HSTRING::from(message.to_string()));
        }
    });
}

fn hear(hwnd: HWND, said: Said) {
    let Some((wish, place, busy)) = SETUP.with_borrow(|s| s.as_ref().map(|s| (s.wish.clone(), s.place.clone(), s.news.is_some()))) else { return };
    match said {
        Said::Ready => {
            say(json!({ "remove": wish.remove, "version": env!("CARGO_PKG_VERSION"), "had": place.version(), "ahead": place.is_ahead(env!("CARGO_PKG_VERSION")), "desktop": place.on_desktop() || place.version().is_none(), "place": place.app, "others": place.others() }));
            if !wish.remove && let Some(asked) = SETUP.with_borrow(|s| s.as_ref().map(|s| s.asked.clone())) {
                let target = hwnd.0 as isize;
                std::thread::spawn(move || {
                    asked.ask();
                    unsafe {
                        let _ = PostMessageW(Some(HWND(target as _)), WM_NEWEST, WPARAM(0), LPARAM(0));
                    }
                });
            }
            unsafe {
                let _ = ShowWindow(hwnd, if in_background() { SW_SHOWNOACTIVATE } else { SW_SHOW });
                if !in_background() {
                    let _ = SetForegroundWindow(hwnd);
                }
                // The view was made while its window was hidden, and believes that it still is.
                if let Some(controller) = SETUP.with_borrow(|s| s.as_ref().and_then(|s| s.controller.clone())) {
                    let _ = controller.SetIsVisible(false);
                    let _ = controller.SetIsVisible(true);
                    let _ = controller.NotifyParentWindowPositionChanged();
                    let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
        }
        Said::Look { .. } | Said::Place { .. } if busy || wish.remove => {}
        Said::Look { folder } => look(&place, folder.map(PathBuf::from)),
        Said::Place { folder } => match place.moved(Path::new(&folder)) {
            Ok(moved) => {
                say(json!({ "place": moved.app, "others": moved.others() }));
                SETUP.with_borrow_mut(|s| if let Some(s) = s { s.place = Arc::new(moved) });
            }
            Err(why) => say(json!({ "refused": why })),
        },
        Said::Start { .. } if busy => {}
        Said::Start { close: false, .. } if place.is_running() => say(json!({ "running": true })),
        Said::Start { desktop, data, .. } => {
            let (tx, rx) = mpsc::channel();
            SETUP.with_borrow_mut(|s| if let Some(s) = s { s.news = Some(rx) });
            let Some(asked) = SETUP.with_borrow(|s| s.as_ref().map(|s| s.asked.clone())) else { return };
            let target = hwnd.0 as isize;
            std::thread::spawn(move || {
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
                }
                let tell = |news| {
                    let _ = tx.send(news);
                    unsafe {
                        let _ = PostMessageW(Some(HWND(target as _)), WM_NEWS, WPARAM(0), LPARAM(0));
                    }
                };
                let far = |far| tell(News::Far(far));
                // First the newest one, while a Dust that is open can stay open. Without it, the one in here is as good as before.
                let newer = if wish.remove { None } else {
                    far(0.01);
                    tell(News::Doing("look", String::new()));
                    asked.load(|version, part| {
                        if part == 0.0 {
                            tell(News::Doing("load", version.to_owned()));
                        }
                        far(0.01 + part * 0.6);
                    })
                };
                tell(News::Doing("install", String::new()));
                let done = if !place.close_running() {
                    Err(tr("A part of Dust is still in use. Close all of its windows, then try again."))
                } else if wish.remove {
                    work::remove(&place, data, far)
                } else if newer.is_some_and(|n| n.install(&place, desktop, wish.trial.as_deref())) {
                    Ok(())
                } else if place.is_ahead(env!("CARGO_PKG_VERSION")) {
                    // Never an older Dust over a newer one: it could not read what the newer one has written.
                    Err(tr("The newest Dust couldn't be fetched, and the one on this computer is newer than this installer. It stays as it is."))
                } else {
                    work::install(&place, desktop, far)
                };
                tell(News::Done(done));
            });
        }
        Said::Open { bring } => {
            let mut dust = std::process::Command::new(place.exe());
            if wish.trial.is_some() {
                dust.arg("--data-dir").arg(place.data());
            }
            let known = browsers();
            let chosen: Vec<_> = known.into_iter().filter(|n| bring.iter().any(|b| b == n)).collect();
            if !chosen.is_empty() {
                dust.arg("--bring").arg(chosen.join("|"));
            }
            let _ = dust.spawn();
            close(hwnd);
        }
        Said::Skip => SETUP.with_borrow(|s| if let Some(s) = s { s.asked.skip() }),
        Said::Minimize => unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        },
        Said::Close => close(hwnd),
    }
}

/// What is in a folder, and all drives, for the page on which the place is chosen.
fn look(place: &Place, folder: Option<PathBuf>) {
    // Of the place it is in now, the folder around it, or what there is of that.
    let folder = folder.unwrap_or_else(|| place.app.ancestors().skip(1).find(|a| a.is_dir()).unwrap_or(&place.app).to_path_buf());
    let Some(folders) = work::folders(&folder) else { return say(json!({ "refused": tr("This folder can't be opened.") })) };
    let drives: Vec<_> = work::drives().into_iter().filter_map(|d| work::room(&d).map(|(free, all)| json!({ "root": d, "free": free, "all": all }))).collect();
    say(json!({ "folder": folder, "parent": folder.parent(), "folders": folders, "drives": drives }));
}

/// The other browsers here. Only their folders are looked at; Dust itself reads what is in them, if it is asked to.
fn browsers() -> Vec<&'static str> {
    bring::browsers_here(|roaming| if in_background() { std::env::var_os("BROWSER_TEST_BROWSERS") } else { std::env::var_os(if roaming { "APPDATA" } else { "LOCALAPPDATA" }) }.map(PathBuf::from))
}

fn close(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

fn hear_news() {
    let news: Vec<News> = SETUP.with_borrow(|s| s.as_ref().and_then(|s| s.news.as_ref()).map(|n| n.try_iter().collect()).unwrap_or_default());
    for one in news {
        match one {
            News::Far(far) => say(json!({ "far": far })),
            News::Doing(what, version) => say(json!({ "doing": what, "newer": version })),
            News::Done(done) => {
                SETUP.with_borrow_mut(|s| if let Some(s) = s { s.news = None });
                let here = SETUP.with_borrow(|s| s.as_ref().and_then(|s| s.place.version()));
                let found: Vec<_> = if done.is_ok() { browsers().into_iter().map(|n| json!([n, tr(n)])).collect() } else { Vec::new() };
                say(json!({ "done": done.is_ok(), "trouble": done.err(), "browsers": found, "now": here }));
            }
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_NEWS => hear_news(),
            WM_NEWEST => {
                if let Some((asked, place)) = SETUP.with_borrow(|s| s.as_ref().map(|s| (s.asked.clone(), s.place.clone()))) && let Some(version) = asked.version() {
                    say(json!({ "newest": version, "ahead": place.is_ahead(&version) }));
                }
            }
            // Half an installation is worse than a moment of waiting.
            WM_CLOSE if SETUP.with_borrow(|s| s.as_ref().is_some_and(|s| s.news.is_some())) => {}
            WM_CLOSE => {
                let controller = SETUP.with_borrow_mut(|s| s.as_mut().and_then(|s| { s.core = None; s.controller.take() }));
                if let Some(controller) = controller {
                    let _ = controller.Close();
                }
                let _ = DestroyWindow(hwnd);
            }
            WM_MOVE => {
                if let Some(controller) = SETUP.with_borrow(|s| s.as_ref().and_then(|s| s.controller.clone())) {
                    let _ = controller.NotifyParentWindowPositionChanged();
                }
            }
            WM_SETFOCUS => {
                if let Some(controller) = SETUP.with_borrow(|s| s.as_ref().and_then(|s| s.controller.clone())) {
                    let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            }
            WM_DPICHANGED => {
                if let Some(r) = (lparam.0 as *const RECT).as_ref() {
                    let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    if let Some(controller) = SETUP.with_borrow(|s| s.as_ref().and_then(|s| s.controller.clone())) {
                        let _ = controller.SetBounds(RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top });
                    }
                }
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
    LRESULT(0)
}
