//! Keeps the engine's developer tools inside Dust's window. The engine only opens them as a window of their own, so that is moved in.

use crate::{events::*, window};
use browser_core::json_file;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{cell::RefCell, path::Path};
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Accessibility::{HWINEVENTHOOK, SetWinEventHook}, Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
};
use windows::core::{BOOL, Result, w};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolsSide {
    #[default]
    Right,
    Bottom,
    Window,
}

/// Where the person likes the tools, in units that do not depend on the screen.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub side: ToolsSide,
    pub width: i32,
    pub height: i32,
}

impl Default for Place {
    fn default() -> Self {
        Self { side: ToolsSide::Right, width: 560, height: 340 }
    }
}

impl Place {
    pub fn load(dir: &Path) -> Self {
        json_file::load(&dir.join("tools.json")).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        json_file::save(&dir.join("tools.json"), self)
    }
}

/// The height of our own line above the tools, and the width of the edge that changes their size.
pub const HEAD: i32 = 32;
pub const EDGE: i32 = 5;

pub struct Tools {
    /// The engine's window.
    pub inner: HWND,
    /// Ours around it, which cuts off its title bar. Without one the tools are a window of their own.
    host: Option<HWND>,
}

thread_local! {
    static KNOWN: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    static WATCHED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

pub fn register_class(instance: HINSTANCE) {
    unsafe {
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(host_proc), hInstance: instance, lpszClassName: w!("BrowserTools"), ..Default::default() });
    }
}

/// Reports the tools' windows of this engine as they open and close.
pub fn watch(process: u32) {
    if process == 0 || WATCHED.with_borrow(|w| w.contains(&process)) {
        return;
    }
    WATCHED.with_borrow_mut(|w| w.push(process));
    for (from, to) in [(EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW), (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE)] {
        unsafe { SetWinEventHook(from, to, None, Some(noticed), process, 0, WINEVENT_OUTOFCONTEXT) };
    }
}

unsafe extern "system" fn noticed(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let known = KNOWN.with_borrow(|k| k.contains(&(hwnd.0 as isize)));
    if event == EVENT_OBJECT_DESTROY {
        if known {
            KNOWN.with_borrow_mut(|k| k.retain(|h| *h != hwnd.0 as isize));
            post(Event::ToolsClosed(hwnd));
        }
    } else if !known && is_tools(hwnd) {
        KNOWN.with_borrow_mut(|k| k.push(hwnd.0 as isize));
        post(Event::ToolsOpened(hwnd));
    }
}

fn is_tools(hwnd: HWND) -> bool {
    unsafe {
        let (mut class, mut title) = ([0; 32], [0; 16]);
        let (c, t) = (GetClassNameW(hwnd, &mut class) as usize, GetWindowTextW(hwnd, &mut title) as usize);
        let (class, title) = (String::from_utf16_lossy(&class[..c]), String::from_utf16_lossy(&title[..t]));
        class == "Chrome_WidgetWin_1" && title.starts_with("DevTools") && IsWindowVisible(hwnd).as_bool() && GetAncestor(hwnd, GA_ROOT) == hwnd
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        // The tools do not expect to be inside another window, so a click must be told to give them the keyboard.
        if message == WM_PARENTNOTIFY && matches!(wparam.0 as u32 & 0xffff, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
            && let Ok(inner) = GetWindow(hwnd, GW_CHILD)
        {
            take_keyboard(inner);
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

fn take_keyboard(inner: HWND) {
    unsafe {
        let _ = PostMessageW(Some(inner), WM_ACTIVATE, WPARAM(WA_ACTIVE as usize), LPARAM(0));
        let _ = SetFocus(Some(inner));
    }
}

impl Tools {
    pub fn new(inner: HWND) -> Self {
        Self { inner, host: None }
    }

    pub fn is_docked(&self) -> bool {
        self.host.is_some()
    }

    pub fn dock(&mut self, parent: HWND) -> Result<()> {
        if self.host.is_some() {
            return Ok(());
        }
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            // Visible from the start: the engine stops drawing for good in a window that is moved into a hidden one.
            let host = CreateWindowExW(Default::default(), w!("BrowserTools"), None, WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, -2000, 0, 600, 600, Some(parent), None, Some(instance), None)?;
            SetWindowLongPtrW(self.inner, GWL_STYLE, (WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS).0 as isize);
            if let Err(e) = SetParent(self.inner, Some(host)) {
                let _ = DestroyWindow(host);
                SetWindowLongPtrW(self.inner, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0 as isize);
                return Err(e);
            }
            self.host = Some(host);
            Ok(())
        }
    }

    /// Makes them a window of their own again.
    pub fn release(&mut self, show: bool) {
        let Some(host) = self.host.take() else { return };
        unsafe {
            let mut at = RECT::default();
            let _ = GetWindowRect(host, &mut at);
            let _ = ShowWindow(host, SW_HIDE);
            let _ = SetParent(self.inner, None);
            if show {
                SetWindowLongPtrW(self.inner, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0 as isize);
                let _ = SetWindowPos(self.inner, Some(HWND_TOP), at.left, at.top, (at.right - at.left).max(500), (at.bottom - at.top).max(400), SWP_FRAMECHANGED | SWP_SHOWWINDOW);
            } else {
                let _ = ShowWindow(self.inner, SW_HIDE);
            }
            let _ = DestroyWindow(host);
        }
    }

    pub fn move_to(&self, parent: HWND) {
        if let Some(host) = self.host {
            unsafe {
                let _ = SetParent(host, Some(parent));
            }
        }
    }

    pub fn close(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.inner), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// Puts them in this part of the window, or hides them.
    pub fn show(&self, area: Option<RECT>) {
        let Some(host) = self.host else { return };
        unsafe {
            let Some(r) = area else {
                let _ = ShowWindow(host, SW_HIDE);
                return;
            };
            let (width, height) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
            let _ = SetWindowPos(host, Some(HWND_TOP), r.left, r.top, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let edge = self.frame();
            let _ = SetWindowPos(self.inner, None, -edge.left, -edge.top, width + edge.left + edge.right, height + edge.top + edge.bottom, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_ASYNCWINDOWPOS);
        }
    }

    /// How much of its window the engine uses for a frame and a title bar, which it draws itself.
    fn frame(&self) -> RECT {
        unsafe extern "system" fn page(hwnd: HWND, found: LPARAM) -> BOOL {
            unsafe {
                let mut class = [0; 40];
                let length = GetClassNameW(hwnd, &mut class) as usize;
                if String::from_utf16_lossy(&class[..length]) != "Chrome_RenderWidgetHostHWND" {
                    return true.into();
                }
                let _ = GetWindowRect(hwnd, &mut *(found.0 as *mut RECT));
                false.into()
            }
        }
        let (mut inside, mut all) = (RECT::default(), RECT::default());
        unsafe {
            let _ = EnumChildWindows(Some(self.inner), Some(page), LPARAM(&raw mut inside as isize));
            let _ = GetWindowRect(self.inner, &mut all);
        }
        let usual = RECT { left: window::scaled(self.inner, 7), top: window::scaled(self.inner, 30), right: window::scaled(self.inner, 7), bottom: window::scaled(self.inner, 7) };
        let found = RECT { left: inside.left - all.left, top: inside.top - all.top, right: all.right - inside.right, bottom: all.bottom - inside.bottom };
        let likely = |found: i32, usual: i32| (0..=usual * 2).contains(&found);
        if inside.right > inside.left && likely(found.left, usual.left) && likely(found.top, usual.top) && likely(found.right, usual.right) && likely(found.bottom, usual.bottom) { found } else { usual }
    }

    /// Whether a click that is just happening is meant for them.
    pub fn under_mouse(&self) -> bool {
        let Some(host) = self.host else { return false };
        unsafe {
            let mut at = POINT::default();
            GetCursorPos(&mut at).is_ok() && IsChild(host, WindowFromPoint(at)).as_bool()
        }
    }
}

/// Few enough for their names to fit. The others are behind the tools' own plus sign.
const TABS: &str = r#"{"network":true,"welcome":false,"security":false,"heap-profiler":false,"resources":false,"lighthouse":false,"timeline":false,"cssoverview":false,"issues-pane":false}"#;

/// Lets the tools begin with the page's elements and with their names in words, as in other browsers.
/// Only once, and only what the person has not chosen yet. The engine must not be running.
pub fn prepare(data_dir: &Path) {
    let done = data_dir.join("tools-prepared");
    let folder = data_dir.join("Engine").join("EBWebView").join("WV2Profile_browsing");
    let file = folder.join("Preferences");
    if done.exists() {
        return;
    }
    let mut all: Value = match std::fs::read_to_string(&file) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(all) => all,
            Err(_) => return,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::fs::create_dir_all(&folder).is_ok() => json!({}),
        Err(_) => return,
    };
    if !all.is_object() || !all["devtools"].is_object() && !all["devtools"].is_null() || !all["devtools"]["preferences"].is_object() && !all["devtools"]["preferences"].is_null() {
        return;
    }
    for (name, value) in [("closeable-tabs", TABS), ("panel-selected-tab", "\"elements\""), ("help.show-release-note", "false")] {
        let place = &mut all["devtools"]["preferences"][name];
        if place.is_null() || name == "closeable-tabs" && place.as_str().is_some_and(|t| t.contains("\"welcome\":true")) {
            *place = value.into();
        }
    }
    let new = folder.join("Preferences.dust");
    if std::fs::write(&new, all.to_string()).and_then(|()| std::fs::rename(&new, &file)).is_ok() {
        let _ = std::fs::write(done, "");
    }
}
