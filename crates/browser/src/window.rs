//! The native window: a normal Windows frame without a title bar.

use crate::events::*;
use browser_core::words::{Language, tr};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::HashMap, ffi::c_void, path::{Path, PathBuf}};
use windows::Win32::{
    Foundation::{COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_NONE, DWMWCP_DONOTROUND, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmGetWindowAttribute, DwmSetWindowAttribute},
        Gdi::{
            ClientToScreen, CombineRgn, CreateRectRgn, CreateRoundRectRgn, CreateSolidBrush, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, SelectObject, RGN_OR, SetWindowRgn, DeleteObject, FillRect, GetMonitorInfoW, HDC, HMONITOR, InvalidateRect,
            MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect, MonitorFromWindow, ScreenToClient,
        },
    },
    System::{DataExchange::{CloseClipboard, RegisterClipboardFormatW, EmptyClipboard, GetClipboardData, GetClipboardOwner, OpenClipboard, SetClipboardData}, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock}, Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree}, LibraryLoader::GetModuleHandleW, Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW}},
    UI::{HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi}, Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON}, Shell::{AL_EFFECTIVE, AT_URLPROTOCOL, ApplicationAssociationRegistration, IApplicationAssociationRegistration, Common::COMDLG_FILTERSPEC, FOLDERID_Downloads, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SHCreateItemFromParsingName, IShellItem, SIGDN_FILESYSPATH, ShellExecuteW}, WindowsAndMessaging::*},
};
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

pub fn register_classes() -> Result<HINSTANCE> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(corner_proc), hInstance: instance, lpszClassName: w!("DustCorner"), ..Default::default() });
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(),
            lpszClassName: w!("BrowserWindow"),
            ..Default::default()
        };
        RegisterClassExW(&class);
        RegisterClassExW(&WNDCLASSEXW { lpfnWndProc: Some(notices_proc), lpszClassName: w!("DustNotices"), style: CS_DROPSHADOW, ..class });
        RegisterClassExW(&WNDCLASSEXW { lpfnWndProc: Some(popup_proc), lpszClassName: w!("BrowserPopup"), style: CS_DROPSHADOW, ..class });
        Ok(instance)
    }
}

/// Where a window was, in screen pixels.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Placement {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    pub maximized: bool,
}

pub fn placement(hwnd: HWND) -> Option<Placement> {
    let mut now = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd, &mut now).ok()? };
    let r = now.rcNormalPosition;
    Some(Placement { left: r.left, top: r.top, right: r.right, bottom: r.bottom, maximized: now.showCmd == SW_SHOWMAXIMIZED.0 as u32 })
}

fn monitor(handle: HMONITOR) -> MONITORINFO {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(handle, &mut info);
    }
    info
}

/// Fits a window into the part of a screen that the taskbar leaves free.
fn fit(wanted: RECT, area: RECT) -> RECT {
    let width = (wanted.right - wanted.left).min(area.right - area.left);
    let height = (wanted.bottom - wanted.top).min(area.bottom - area.top);
    let left = wanted.left.clamp(area.left, area.right - width);
    let top = wanted.top.clamp(area.top, area.bottom - height);
    RECT { left, top, right: left + width, bottom: top + height }
}

/// Created hidden; shown once its interface has loaded.
pub fn create(id: WindowId, dark: bool, bar: &str, before: Option<Placement>) -> Result<HWND> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let hwnd = CreateWindowExW(
            Default::default(), w!("BrowserWindow"), w!("Dust"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT, CW_USEDEFAULT, 1280, 860, None, None, Some(instance), None,
        )?;
        let dpi = GetDpiForWindow(hwnd) as i32;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, id as isize);
        let _ = SetPropW(hwnd, ROOT, Some(HANDLE(ROOT_NUMBER.get() as _)));
        let _ = SetPropW(hwnd, w!("DustStarting"), Some(HANDLE(1 as _)));
        set_look(hwnd, dark, bar);
        let mut now = RECT::default();
        GetWindowRect(hwnd, &mut now)?;
        let mut wanted = RECT { right: now.left + 1280 * dpi / 96, bottom: now.top + 860 * dpi / 96, ..now };
        let mut screen = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if let Some(p) = before {
            let saved = RECT { left: p.left, top: p.top, right: p.right, bottom: p.bottom };
            let found = MonitorFromRect(&saved, MONITOR_DEFAULTTONULL);
            if !found.is_invalid() && p.right - p.left >= 300 && p.bottom - p.top >= 200 {
                (wanted, screen) = (saved, found);
            }
        }
        let r = fit(wanted, monitor(screen).rcWork);
        SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)?;
        Ok(hwnd)
    }
}

/// Turns the window of a Dust that waits into an ordinary one, still unseen. The screens may have changed since it was made.
pub fn begin_use(hwnd: HWND, dark: bool, bar: &str) {
    unsafe {
        let _ = RemovePropW(hwnd, WAITING);
        set_look(hwnd, dark, bar);
        let mut now = RECT::default();
        if GetWindowRect(hwnd, &mut now).is_ok() {
            let r = fit(now, monitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)).rcWork);
            if r != now {
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }
}

thread_local! {
    /// The colour behind each window's interface, seen for a moment while it opens or grows.
    static BARS: RefCell<HashMap<isize, COLORREF>> = RefCell::new(HashMap::new());
}

pub fn set_look(hwnd: HWND, dark: bool, bar: &str) {
    let c = crate::engine::color(bar);
    BARS.with_borrow_mut(|b| b.insert(hwnd.0 as isize, COLORREF(u32::from_le_bytes([c.R, c.G, c.B, 0]))));
    unsafe {
        let value = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &raw const value as *const c_void, 4);
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

pub fn started(hwnd: HWND) {
    unsafe { let _ = RemovePropW(hwnd, w!("DustStarting")); let _ = InvalidateRect(Some(hwnd), None, true); }
}

pub fn paint_now(hwnd: HWND) {
    unsafe { let _=windows::Win32::Graphics::Gdi::UpdateWindow(hwnd); }
}

pub fn adopt(hwnd: HWND, id: WindowId) {
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, id as isize); }
}

pub fn is_maximized(hwnd: HWND) -> bool {
    unsafe { IsZoomed(hwnd).as_bool() }
}

pub fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    (rect.right, rect.bottom)
}

/// The strip above the interface that is left free, so the window can be resized from the top.
pub fn top_strip(hwnd: HWND) -> i32 {
    if is_maximized(hwnd) || !has_frame(hwnd) { 0 } else { unsafe { 4 * GetDpiForWindow(hwnd) as i32 / 96 } }
}

fn has_frame(hwnd: HWND) -> bool {
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 }
}

/// Covers the whole screen, and returns what is needed to undo it.
pub fn enter_fullscreen(hwnd: HWND) -> WINDOWPLACEMENT {
    let mut before = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe {
        let _ = GetWindowPlacement(hwnd, &mut before);
        let info = monitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
        let r = info.rcMonitor;
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOOWNERZORDER);
    }
    before
}

pub fn leave_fullscreen(hwnd: HWND, before: &WINDOWPLACEMENT) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        SetWindowLongPtrW(hwnd, GWL_STYLE, style | WS_OVERLAPPEDWINDOW.0 as isize);
        let _ = SetWindowPlacement(hwnd, before);
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    }
}

/// Automated tests of debug builds keep their windows off the screen and never take the keyboard.
pub fn in_background() -> bool {
    cfg!(debug_assertions) && std::env::var_os("BROWSER_TEST_BACKGROUND").is_some()
}

/// A number that only automated tests of debug builds can set.
/// Whether Windows itself says that little memory is left for all programs together.
pub fn memory_is_short() -> bool {
    memory_used().is_some_and(|used| used >= 85)
}

/// Whether so little is left that programs may soon fail: of the memory, or of what Windows can promise to programs.
pub fn memory_is_critical() -> bool {
    if let Some(used) = test_setting("BROWSER_TEST_MEMORY") { return used >= 93 }
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut now = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let known = unsafe { GlobalMemoryStatusEx(&mut now).is_ok() };
    known && (now.dwMemoryLoad >= 93 || now.ullAvailPageFile < now.ullTotalPageFile / 20)
}

/// How much memory this computer has, in gigabytes.
pub fn memory_built() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut now = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // Some of it is never seen by Windows, so it counts up.
    if unsafe { GlobalMemoryStatusEx(&mut now) }.is_ok() { now.ullTotalPhys.div_ceil(1 << 30) } else { 8 }
}

/// What a process has for itself, in bytes.
pub fn memory_of(process: u32) -> u64 {
    use windows::Win32::System::{ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX}, Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION}};
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else { return 0 };
        let mut now = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let known = GetProcessMemoryInfo(handle, (&raw mut now).cast::<PROCESS_MEMORY_COUNTERS>(), size).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if known { now.PrivateUsage as u64 } else { 0 }
    }
}

/// How long the processor worked for a process, in ten millionths of a second.
pub fn processor_time(process: u32) -> Option<u64> {
    use windows::Win32::{Foundation::{CloseHandle, FILETIME}, System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION}};
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let [mut began, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
        let known = GetProcessTimes(handle, &mut began, &mut ended, &mut kernel, &mut user);
        let _ = CloseHandle(handle);
        known.ok()?;
        Some([kernel, user].iter().map(|t| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)).sum())
    }
}

/// Ends a process of the engine at once. The number must have come from the engine right before.
pub fn end_process(process: u32) {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess}};
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, process) {
            let _ = TerminateProcess(handle, 1);
            let _ = CloseHandle(handle);
        }
    }
}

/// The names of the fonts on this computer, without those that stand on their side or are only signs.
pub fn fonts() -> Vec<String> {
    use windows::Win32::Graphics::Gdi::{DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, SYMBOL_CHARSET, TEXTMETRICW};
    unsafe extern "system" fn found(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, all: LPARAM) -> i32 {
        unsafe {
            let (font, all) = (&*font, &mut *(all.0 as *mut Vec<String>));
            let name = String::from_utf16_lossy(font.lfFaceName.split(|c| *c == 0).next().unwrap_or_default());
            if font.lfCharSet != SYMBOL_CHARSET && browser_core::look::is_font(&name) {
                all.push(name);
            }
        }
        1
    }
    let mut all: Vec<String> = Vec::new();
    unsafe {
        let screen = GetDC(None);
        let any = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
        EnumFontFamiliesExW(screen, &any, Some(found), LPARAM((&raw mut all) as isize), 0);
        ReleaseDC(None, screen);
    }
    all.sort_by_key(|n| n.to_lowercase());
    all.dedup();
    all
}

/// Hears from Windows itself when memory gets short, instead of only looking once a minute.
pub fn hear_of_low_memory() {
    use windows::Win32::System::{Memory::{CreateMemoryResourceNotification, LowMemoryResourceNotification}, Threading::{INFINITE, WaitForSingleObject}};
    let to = crate::events::dispatcher().0 as isize;
    std::thread::spawn(move || {
        let Ok(low) = (unsafe { CreateMemoryResourceNotification(LowMemoryResourceNotification) }) else { return };
        while unsafe { WaitForSingleObject(low, INFINITE) }.0 == 0 {
            crate::events::tell_from_afar(to, crate::events::Distant::MemoryLow);
            std::thread::sleep(std::time::Duration::from_secs(20));
        }
    });
}

/// How much of the memory is in use, in percent.
pub fn memory_used() -> Option<u32> {
    if let Some(used) = test_setting("BROWSER_TEST_MEMORY") { return Some(used as u32) }
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut now = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut now).ok().map(|()| now.dwMemoryLoad) }
}

pub fn test_setting(name: &str) -> Option<u64> {
    if in_background() { std::env::var(name).ok()?.parse().ok() } else { None }
}

pub fn show(hwnd: HWND, maximized: bool) {
    unsafe {
        if in_background() {
            // Tests that run at the same time each have their own place, so that their windows do not cover each other's.
            let left = -(test_setting("BROWSER_TEST_LEFT").unwrap_or(5000) as i32);
            let _ = SetWindowPos(hwnd, None, left, 100, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let _ = ShowWindow(hwnd, match maximized {
            _ if in_background() => SW_SHOWNOACTIVATE,
            true => SW_SHOWMAXIMIZED,
            false => SW_SHOW,
        });
    }
}

/// Asks a yes/no question; "No" is the default.
pub fn confirm(hwnd: HWND, question: &str) -> bool {
    unsafe {
        crate::problems::asked();
        MessageBoxW(Some(hwnd), &HSTRING::from(question), w!("Dust"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES
    }
}

/// Asks where to save a page. Returns the path and, for web pages, which of the three ways was chosen (from 1).
pub fn save_dialog(hwnd: HWND, suggested: &Path, html: bool) -> Option<(String, u32)> {
    if in_background() && !html {
        return std::env::var("BROWSER_TEST_SAVE").ok().map(|path| (path, 0));
    }
    let name = if html { suggested.file_stem() } else { suggested.file_name() };
    let names = ["Web page, one file", "Web page with a folder for its pictures", "Web page, text only", "All files"].map(|n| HSTRING::from(tr(n)));
    let ways = [
        COMDLG_FILTERSPEC { pszName: PCWSTR(names[0].as_ptr()), pszSpec: w!("*.mhtml") },
        COMDLG_FILTERSPEC { pszName: PCWSTR(names[1].as_ptr()), pszSpec: w!("*.html") },
        COMDLG_FILTERSPEC { pszName: PCWSTR(names[2].as_ptr()), pszSpec: w!("*.html") },
    ];
    let any = [COMDLG_FILTERSPEC { pszName: PCWSTR(names[3].as_ptr()), pszSpec: w!("*.*") }];
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetFileTypes(if html { &ways } else { &any }).ok()?;
        if html {
            dialog.SetDefaultExtension(w!("mhtml")).ok()?;
        }
        dialog.SetFileName(&HSTRING::from(name.unwrap_or_default())).ok()?;
        crate::problems::asked();
        dialog.Show(Some(hwnd)).ok()?; // an error also means Cancel
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let answer = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        Some((answer?, if html { dialog.GetFileTypeIndex().ok()? } else { 0 }))
    }
}

/// Lets the person choose a file of these kinds, or a folder.
pub fn choose(hwnd: HWND, title: &str, kinds: Option<(&str, &str)>) -> Option<PathBuf> {
    choose_in(hwnd, title, kinds, None)
}

/// Starts at an explicit folder without guessing its name or drive.
pub fn choose_in(hwnd: HWND, title: &str, kinds: Option<(&str, &str)>, folder: Option<&Path>) -> Option<PathBuf> {
    if in_background() {
        return std::env::var_os("BROWSER_TEST_PICK").map(PathBuf::from);
    }
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        if let Some(folder) = folder {
            let path = HSTRING::from(folder.as_os_str());
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&path, None) {
                let _ = dialog.SetFolder(&item);
            }
        }
        dialog.SetTitle(&HSTRING::from(tr(title))).ok()?;
        match kinds {
            Some((name, pattern)) => {
                let (name, pattern) = (HSTRING::from(tr(name)), HSTRING::from(pattern));
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }]).ok()?;
            }
            None => dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS).ok()?,
        }
        crate::problems::asked();
        dialog.Show(Some(hwnd)).ok()?; // an error also means Cancel
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let answer = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        answer.map(PathBuf::from)
    }
}

/// Asks where a new file goes.
pub fn choose_new(hwnd: HWND, title: &str, name: &str, (kind, ending): (&str, &str)) -> Option<PathBuf> {
    if in_background() {
        return std::env::var_os("BROWSER_TEST_PICK").map(PathBuf::from);
    }
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetTitle(&HSTRING::from(tr(title))).ok()?;
        let (kind, pattern) = (HSTRING::from(tr(kind)), HSTRING::from(format!("*.{ending}")));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }]).ok()?;
        dialog.SetDefaultExtension(&HSTRING::from(ending)).ok()?;
        dialog.SetFileName(&HSTRING::from(name)).ok()?;
        crate::problems::asked();
        dialog.Show(Some(hwnd)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let answer = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        answer.map(PathBuf::from)
    }
}

pub fn copy_text(hwnd: HWND, text: &str) -> bool {
    const UNICODE_TEXT: u32 = 13;
    copy(hwnd, UNICODE_TEXT, &text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>())
}

/// The text that was just copied, and the number of the program that did it.
pub fn copied_text() -> Option<(u32, String)> {
    unsafe {
        let mut owner = 0;
        GetWindowThreadProcessId(GetClipboardOwner().ok()?, Some(&mut owner));
        // Somebody else may be looking at it at the same moment.
        (0..10).find(|n| OpenClipboard(None).is_ok() || { std::thread::sleep(std::time::Duration::from_millis(n * 2)); false })?;
        let text = GetClipboardData(13).ok().and_then(|data| {
            let memory = windows::Win32::Foundation::HGLOBAL(data.0);
            let (start, size) = (GlobalLock(memory).cast::<u16>(), GlobalSize(memory) / 2);
            if start.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(start, size.min(20_000));
            let text = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        Some((owner, text?))
    }
}

/// Takes this text out of the clipboard, if it is still there.
pub fn empty_clipboard(text: &str) {
    if copied_text().is_some_and(|(_, now)| now == text) {
        unsafe {
            if OpenClipboard(None).is_ok() {
                let _ = EmptyClipboard();
                let _ = CloseClipboard();
            }
        }
    }
}

pub fn is_in_front(hwnd: HWND) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}

/// Copies a password. Programs that keep a history of what was copied, such as Windows itself, are told to leave it out.
pub fn copy_secret(hwnd: HWND, text: &str) -> bool {
    copy_text(hwnd, text) && (in_background() || unsafe {
        let mark = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        OpenClipboard(Some(hwnd)).is_ok() && {
            let marked = GlobalAlloc(GMEM_MOVEABLE, 1).and_then(|memory| SetClipboardData(mark, Some(HANDLE(memory.0))));
            let _ = CloseClipboard();
            marked.is_ok()
        }
    })
}

/// Copies a picture as PNG, which browsers look for, and as the plain picture that most other programs of Windows expect.
pub fn copy_picture(hwnd: HWND, png: &[u8]) -> bool {
    const PLAIN: u32 = 8; // CF_DIB
    let Some(plain) = plain_picture(png) else { return false };
    copy_all(hwnd, &[(unsafe { RegisterClipboardFormatW(w!("PNG")) }, png), (PLAIN, &plain)])
}

/// The picture the way Windows keeps one: a header, and then the lines from the bottom up.
fn plain_picture(png: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::{Gdi::{BI_RGB, BITMAPINFOHEADER}, Imaging::*};
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(png).ok()?;
        let frame = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        let picture = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGR, &frame).ok()?;
        let (mut width, mut height) = (0, 0);
        picture.GetSize(&mut width, &mut height).ok()?;
        let line = width as usize * 4;
        let mut lines = vec![0; line * height as usize];
        picture.CopyPixels(std::ptr::null(), line as u32, &mut lines).ok()?;
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width as i32, biHeight: height as i32, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, biSizeImage: lines.len() as u32, ..Default::default() };
        let mut all = std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<BITMAPINFOHEADER>()).to_vec();
        all.reserve(lines.len());
        lines.chunks_exact(line).rev().for_each(|l| all.extend_from_slice(l));
        Some(all)
    }
}

fn copy(hwnd: HWND, format: u32, bytes: &[u8]) -> bool {
    copy_all(hwnd, &[(format, bytes)])
}

/// The same thing in several ways. The first is the one that has to work.
fn copy_all(hwnd: HWND, ways: &[(u32, &[u8])]) -> bool {
    if in_background() {
        return true; // tests must not replace what the person has copied
    }
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let put = |format: u32, bytes: &[u8]| {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let place = GlobalLock(memory).cast::<u8>();
            if place.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), place, bytes.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(format, Some(HANDLE(memory.0))) // from here on Windows owns the memory
        };
        let copied = EmptyClipboard().is_ok() && ways.iter().enumerate().fold(true, |fine, (i, (format, bytes))| {
            let done = put(*format, bytes).is_ok();
            fine && (done || i > 0)
        });
        let _ = CloseClipboard();
        copied
    }
}

/// The interface's view among the window's children: the only one with this unusual size.
pub fn child_of_size(hwnd: HWND, size: (i32, i32)) -> Option<HWND> {
    unsafe {
        let mut child = GetWindow(hwnd, GW_CHILD).ok();
        while let Some(found) = child {
            let mut r = RECT::default();
            if GetWindowRect(found, &mut r).is_ok() && (r.right - r.left, r.bottom - r.top) == size {
                return Some(found);
            }
            child = GetWindow(found, GW_HWNDNEXT).ok();
        }
        None
    }
}

/// Lights up the window's button in the taskbar until somebody looks.
pub fn flash(hwnd: HWND) {
    if in_background() {
        return;
    }
    let info = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 };
    unsafe {
        let _ = FlashWindowEx(&info);
    }
}

/// Rounds the corners of the pages in a window. The engine only draws rectangles, so four small pieces of the frame lie on top of each page.
/// `color` gives the frame's colour at a distance from the left.
pub fn round_pages(hwnd: HWND, pages: &[(RECT, bool)], radius: i32, color: impl Fn(i32) -> [u8; 3]) {
    thread_local! { static PIECES: RefCell<HashMap<isize, Vec<HWND>>> = RefCell::new(HashMap::new()); }
    let wanted: Vec<_> = pages.iter().filter(|(p, _)| radius > 1 && p.right - p.left > 2 * radius && p.bottom - p.top > 2 * radius).flat_map(|&(p, above)| {
        [(true, true), (false, true), (true, false), (false, false)].into_iter().filter(move |(_, top)| above || !top)
            .map(move |(left, top)| (if left { p.left } else { p.right - radius }, if top { p.top } else { p.bottom - radius }, left, top))
    }).collect();
    PIECES.with_borrow_mut(|all| unsafe {
        all.retain(|h, _| IsWindow(Some(HWND(*h as _))).as_bool());
        let own = all.entry(hwnd.0 as isize).or_default();
        while own.len() < wanted.len() {
            let instance = GetModuleHandleW(None).map(HINSTANCE::from).ok();
            let Ok(piece) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, w!("DustCorner"), None, WS_CHILD, 0, 0, 1, 1, Some(hwnd), None, instance, None) else { return };
            own.push(piece);
        }
        for (i, piece) in own.iter().enumerate() {
            let Some(&(x, y, left, top)) = wanted.get(i) else { let _ = ShowWindow(*piece, SW_HIDE); continue };
            let screen = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: radius, biHeight: -radius, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            if let Ok(picture) = CreateDIBSection(Some(screen), &about, DIB_RGB_COLORS, &mut bits, None, 0) {
                let dots = std::slice::from_raw_parts_mut(bits as *mut [u8; 4], (radius * radius) as usize);
                for (n, dot) in dots.iter_mut().enumerate() {
                    let (px, py, r) = (n as i32 % radius, n as i32 / radius, f64::from(radius));
                    let (dx, dy) = (if left { r - f64::from(px) - 0.5 } else { f64::from(px) + 0.5 }, if top { r - f64::from(py) - 0.5 } else { f64::from(py) + 0.5 });
                    // How much of this dot lies outside of the round corner.
                    let share = (dx.hypot(dy) - r + 0.5).clamp(0.0, 1.0);
                    let [red, green, blue] = color(x + px).map(|c| (f64::from(c) * share).round() as u8);
                    *dot = [blue, green, red, (share * 255.0).round() as u8];
                }
                let before = SelectObject(screen, picture.into());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                let _ = SetWindowPos(*piece, Some(HWND_TOP), x, y, radius, radius, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let _ = UpdateLayeredWindow(*piece, None, None, Some(&windows::Win32::Foundation::SIZE { cx: radius, cy: radius }), Some(screen), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(screen, before);
                let _ = DeleteObject(picture.into());
            }
            let _ = DeleteDC(screen);
        }
    });
}

extern "system" fn corner_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The mouse goes on to the page below.
    if message == WM_NCHITTEST { LRESULT(HTTRANSPARENT as isize) } else { unsafe { DefWindowProcW(hwnd, message, w, l) } }
}

/// Puts one view behind the others in the same window.
pub fn send_behind(child: HWND) {
    unsafe {
        let _ = SetWindowPos(child, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub fn tell(hwnd: Option<HWND>, message: &str) {
    unsafe {
        crate::problems::asked();
        MessageBoxW(hwnd, &HSTRING::from(tr(message)), w!("Dust"), MB_OK | MB_ICONERROR);
    }
}

/// What the taskbar sends for a right click with Shift held down. Windows has no name for it.
const WM_POPUPSYSTEMMENU: u32 = 0x0313;

pub fn from_screen(hwnd: HWND, mut at: POINT) -> (i32, i32) {
    unsafe {
        let _ = ScreenToClient(hwnd, &mut at);
    }
    (at.x, at.y)
}

pub fn to_screen(hwnd: HWND, (x, y): (i32, i32)) -> (i32, i32) {
    let mut at = POINT { x, y };
    unsafe {
        let _ = ClientToScreen(hwnd, &mut at);
    }
    (at.x, at.y)
}

/// Moves or sizes the window with the arrow keys or the mouse, as Windows' own menu does.
pub fn begin(hwnd: HWND, what: u32) {
    if !in_background() {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
            let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0));
        }
    }
}

pub fn scaled(hwnd: HWND, length: i32) -> i32 {
    unsafe { length * GetDpiForWindow(hwnd) as i32 / 96 }
}

pub fn create_popup() -> Result<HWND> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW, w!("BrowserPopup"), w!("Dust menu"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 10, 10, None, None, Some(instance), None,
        )?;
        let corners = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &raw const corners as *const c_void, 4);
        Ok(hwnd)
    }
}

/// The window for notifications: above everything, and never with the keyboard.
pub fn create_notices() -> Result<HWND> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("DustNotices"), w!("Dust notifications"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 10, 10, None, None, Some(instance), None,
        )?;
        let corners = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &raw const corners as *const c_void, 4);
        Ok(hwnd)
    }
}

/// In the corner of the screen on which this window is.
pub fn place_notices(hwnd: HWND, beside: HWND, (width, height): (i32, i32), top: bool) {
    let area = monitor(unsafe { MonitorFromWindow(beside, MONITOR_DEFAULTTONEAREST) }).rcWork;
    let gap = scaled(hwnd, 14);
    let height = height.min(area.bottom - area.top - 2 * gap);
    let (left, up) = (area.right - gap - width, if top { area.top + gap } else { area.bottom - gap - height });
    // Tests look at the page itself, and nobody at this screen is shown anything.
    let (left, up) = if in_background() { (-32000, 0) } else { (left, up) };
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), left, up, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

pub fn destroy(hwnd: HWND) {
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

/// Whether something fills the screen that must not be disturbed: a film, a game or a talk.
pub fn is_occupied() -> bool {
    use windows::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    !in_background() && unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| [QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN].contains(&s))
}

/// Plays the sound of a notification: one of Dust's own, or the one that the person chose in Windows.
pub fn chime(tune: &'static str) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_SYSTEM};
    // Windows goes on reading while it plays, so a sound that was made once stays. There are few, and all are small.
    static MADE: std::sync::Mutex<Vec<(&str, &[u8])>> = std::sync::Mutex::new(Vec::new());
    if in_background() {
        return;
    }
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let file = made.iter().find(|(name, _)| *name == tune).map(|(_, file)| *file).or_else(|| {
        let file: &'static [u8] = browser_core::tunes::wave(tune)?.leak();
        made.push((tune, file));
        Some(file)
    });
    unsafe {
        let _ = match file {
            Some(file) => PlaySoundW(PCWSTR(file.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM),
            None => PlaySoundW(w!("Notification.Default"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM),
        };
    }
}

/// A popup stays above its owner, and moves to its screen now so that it is drawn at the right scale.
pub fn own_popup(popup: HWND, owner: Option<HWND>) {
    unsafe {
        SetWindowLongPtrW(popup, GWLP_HWNDPARENT, owner.unwrap_or_default().0 as isize);
        if let Some(owner) = owner {
            let mut at = POINT::default();
            let _ = ClientToScreen(owner, &mut at);
            let _ = SetWindowPos(popup, None, at.x, at.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// The largest a popup of this window can be.
pub fn popup_space(owner: HWND) -> (i32, i32) {
    let area = monitor(unsafe { MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST) }).rcWork;
    let margin = scaled(owner, 16);
    (area.right - area.left - margin, area.bottom - area.top - margin)
}

/// Keeps a window from being seen while it stands in its place and its page goes on drawing.
pub fn cloak(hwnd: HWND, on: bool) {
    let on = BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(hwnd, windows::Win32::Graphics::Dwm::DWMWA_CLOAK, (&raw const on).cast(), size_of::<BOOL>() as u32) };
}

/// Shows the popup at a point inside its owner, moved as far as needed to be completely on the screen.
pub fn place_popup(popup: HWND, owner: HWND, (x, y): (i32, i32), (width, height): (i32, i32)) {
    unsafe {
        let mut at = POINT { x, y };
        let _ = ClientToScreen(owner, &mut at);
        let wanted = RECT { left: at.x, top: at.y, right: at.x + width, bottom: at.y + height };
        let r = if in_background() { wanted } else { fit(wanted, monitor(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST)).rcWork) };
        let _ = SetWindowPos(popup, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

/// Whether no dictionary of Windows for these letters knows the word. The word stays on this computer.
pub fn looks_wrong(word: &str) -> bool {
    use windows::Win32::{Globalization::{ISpellCheckerFactory, SpellCheckerFactory}, System::Com::*};
    let arabic = word.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c));
    if !arabic && !word.chars().all(|c| c < '\u{250}' || c == '\u{2019}') {
        return false;
    }
    const LATIN: [&str; 14] = ["en", "es", "fr", "de", "it", "pt", "nl", "pl", "tr", "sv", "da", "nb", "fi", "cs"];
    let look = || -> Result<bool> {
        unsafe {
            let factory: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)?;
            let (all, mut next, mut asked) = (factory.SupportedLanguages()?, [windows::core::PWSTR::null()], false);
            let mut seen: Vec<String> = Vec::new();
            while all.Next(&mut next, None).is_ok() && !next[0].is_null() {
                let name = next[0].to_string().unwrap_or_default();
                CoTaskMemFree(Some(next[0].0.cast()));
                next[0] = windows::core::PWSTR::null();
                let short = name.split('-').next().unwrap_or_default().to_owned();
                // One for each language is enough.
                if seen.contains(&short) || if arabic { short != "ar" } else { !LATIN.contains(&short.as_str()) } {
                    continue;
                }
                seen.push(short);
                let mut found = None;
                if factory.CreateSpellChecker(&HSTRING::from(name))?.Check(&HSTRING::from(word))?.Next(&mut found).is_err() || found.is_none() {
                    return Ok(false);
                }
                asked = true;
            }
            Ok(asked)
        }
    };
    look().unwrap_or(false)
}

/// What Windows would write instead of this word. The engine only says that there is something, not what.
pub fn spelling(word: &str) -> Vec<String> {
    use windows::Win32::{Globalization::{ISpellCheckerFactory, SpellCheckerFactory}, System::Com::*};
    let word = HSTRING::from(word);
    let ask = |language: &str| -> Result<Vec<String>> {
        unsafe {
            let factory: ISpellCheckerFactory = CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)?;
            let found = factory.CreateSpellChecker(&HSTRING::from(language))?.Suggest(&word)?;
            let mut words = Vec::new();
            let mut next = [windows::core::PWSTR::null()];
            while words.len() < 4 && found.Next(&mut next, None).is_ok() && !next[0].is_null() {
                words.push(next[0].to_string().unwrap_or_default());
                CoTaskMemFree(Some(next[0].0.cast()));
                next[0] = windows::core::PWSTR::null();
            }
            Ok(words)
        }
    };
    let own = language();
    [own.as_str(), "en-US"].iter().find_map(|l| ask(l).ok().filter(|w| !w.is_empty())).unwrap_or_default().into_iter().filter(|w| word != w.as_str()).collect()
}

/// Makes a file on the desktop that starts this program. Tests put it in a folder of their own.
pub fn desktop_link(name: &str, with: &str, picture: Option<&std::path::Path>, folder: Option<&std::path::Path>) -> bool {
    use windows::{core::Interface, Win32::{System::Com::*, UI::Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink}}};
    let name: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
    let make = || -> Result<()> {
        unsafe {
            let folder = match folder {
                Some(folder) => folder.to_owned(),
                None => {
                    let found = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
                    let path = found.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(found.0.cast()));
                    path.into()
                }
            };
            let program = HSTRING::from(std::env::current_exe().unwrap_or_default().as_os_str());
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&program)?;
            link.SetArguments(&HSTRING::from(with))?;
            link.SetIconLocation(&picture.map_or(program, |p| HSTRING::from(p.as_os_str())), 0)?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(folder.join(format!("{}.lnk", name.trim())).as_os_str()), true)
        }
    };
    make().is_ok()
}

/// Where Windows keeps what it starts when someone signs in. The tests have a place of their own.
fn sign_in_key() -> Option<HSTRING> {
    if in_background() {
        return std::env::var("BROWSER_TEST_SIGN_IN").ok().filter(|k| k.starts_with(r"Software\DustTest")).map(HSTRING::from);
    }
    Some(HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Run"))
}

/// What Windows starts Dust with when someone signs in, if it does.
pub fn sign_in_command() -> Option<String> {
    let (mut text, mut size) = ([0u16; 2048], 4096);
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &sign_in_key()?, w!("Dust"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)).ok().ok()?;
    }
    Some(String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
}

pub fn set_sign_in_command(command: Option<&str>) -> bool {
    let Some(key) = sign_in_key() else { return false };
    unsafe {
        match command {
            Some(command) => {
                let text = HSTRING::from(command);
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, w!("Dust"), REG_SZ.0, Some(text.as_ptr().cast()), (text.len() as u32 + 1) * 2).is_ok()
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, w!("Dust")).is_ok(),
        }
    }
}

pub fn take_keyboard(hwnd: HWND) {
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

/// How far the mouse is outside a menu, whether a button is held, and whether a window of ours is in front.
pub fn mouse_around(popup: HWND, shape: &[[i32; 4]]) -> Option<(i32, bool, bool)> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
    unsafe {
        let (mut r, mut at) = (RECT::default(), POINT::default());
        GetWindowRect(popup, &mut r).ok()?;
        let (pressed, ours) = if in_background() {
            // Tests have a mouse of their own, so that the real one never decides.
            let told = std::fs::read_to_string(std::env::var_os("BROWSER_TEST_MOUSE")?).ok()?;
            let mut numbers = told.split_whitespace().filter_map(|n| n.parse::<i32>().ok());
            at = POINT { x: r.left + numbers.next()?, y: r.top + numbers.next()? };
            (numbers.next()? != 0, true)
        } else {
            GetCursorPos(&mut at).ok()?;
            let mut process = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process));
            // Also a press that came and went since the last look.
            ([VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().filter(|key| GetAsyncKeyState(key.0.into()) != 0).count() > 0, process == 0 || process == std::process::id())
        };
        let outside = |at: i32, from: i32, to: i32| (from - at).max(at - to + 1).max(0);
        let from = |r: RECT| outside(at.x, r.left, r.right).max(outside(at.y, r.top, r.bottom));
        let parts = shape.iter().map(|[left, top, right, bottom]| from(RECT { left: r.left + left, top: r.top + top, right: r.left + right, bottom: r.top + bottom }));
        Some((parts.min().unwrap_or_else(|| from(r)), pressed, ours))
    }
}

/// While a menu is open, Windows tells about every press of the mouse, wherever it is and however short.
/// Looking at the buttons now and then misses a quick tap on a touchpad, and a press that takes the keyboard from nobody says nothing at all.
pub fn hear_presses(listener: HWND, on: bool) {
    use windows::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE, RegisterRawInputDevices};
    if in_background() {
        return;
    }
    let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { listener } else { HWND::default() } };
    unsafe {
        let _ = RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32);
    }
}

/// Whether this message of the mouse is a button going down.
pub fn is_press(message: LPARAM) -> bool {
    use windows::Win32::UI::Input::{GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEMOUSE};
    const DOWN: u16 = 0x0001 | 0x0004 | 0x0010; // left, right and middle
    let mut input = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    unsafe {
        let read = GetRawInputData(HRAWINPUT(message.0 as *mut c_void), RID_INPUT, Some((&raw mut input).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        read != u32::MAX && read > 0 && input.header.dwType == RIM_TYPEMOUSE.0 && input.data.mouse.Anonymous.Anonymous.usButtonFlags & DOWN != 0
    }
}

/// Lets only these parts of a popup be seen and clicked. Without any, the whole window is.
pub fn shape(popup: HWND, parts: &[[i32; 4]]) {
    unsafe {
        // Windows' own frame goes around the whole window, also where nothing of it can be seen.
        let (corners, border) = if parts.is_empty() { (DWMWCP_ROUND, DWMWA_COLOR_DEFAULT) } else { (DWMWCP_DONOTROUND, DWMWA_COLOR_NONE) };
        let _ = DwmSetWindowAttribute(popup, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corners).cast(), 4);
        let _ = DwmSetWindowAttribute(popup, DWMWA_BORDER_COLOR, (&raw const border).cast(), 4);
        if parts.is_empty() {
            SetWindowRgn(popup, None, true);
            return;
        }
        let round = scaled(popup, 24);
        let whole = CreateRectRgn(0, 0, 0, 0);
        for [left, top, right, bottom] in parts {
            let part = CreateRoundRectRgn(*left, *top, right + 1, bottom + 1, round, round);
            CombineRgn(Some(whole), Some(whole), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        SetWindowRgn(popup, Some(whole), true); // from here on Windows owns it
    }
}

/// Whether the person is with this window, or with a menu that belongs to it.
pub fn has_attention(hwnd: HWND) -> bool {
    if in_background() {
        return test_setting("BROWSER_TEST_LOOKED").is_some();
    }
    unsafe {
        let front = GetForegroundWindow();
        front == hwnd || !front.is_invalid() && GetAncestor(front, GA_ROOTOWNER) == hwnd
    }
}

/// Milliseconds since the keyboard or the mouse was last used.
pub fn idle_for() -> u64 {
    use windows::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}};
    if in_background() {
        return 0;
    }
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { if GetLastInputInfo(&mut last).as_bool() { u64::from(GetTickCount().wrapping_sub(last.dwTime)) } else { 0 } }
}

/// The number of today since 1970, and the hour, by the clock on the wall.
pub fn local_day() -> (u32, u32) {
    use windows::Win32::{Foundation::FILETIME, System::{SystemInformation::GetLocalTime, Time::SystemTimeToFileTime}};
    unsafe {
        let now = GetLocalTime();
        let mut file = FILETIME::default();
        let _ = SystemTimeToFileTime(&now, &mut file);
        let days = (u64::from(file.dwHighDateTime) << 32 | u64::from(file.dwLowDateTime)) / 864_000_000_000;
        (days.saturating_sub(134_774) as u32, u32::from(now.wHour))
    }
}

pub fn in_front(hwnd: HWND) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}

// Several profiles, one window: each profile is a Dust of its own, and their windows take each other's place.

/// Every window of Dust says with this which folder of profiles it belongs to, and whether it only waits.
const ROOT: PCWSTR = w!("DustRoot");
const ASIDE: PCWSTR = w!("DustAside");
const WAITING: PCWSTR = w!("DustWaiting");
thread_local! {
    static ROOT_NUMBER: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn set_root(number: u64) {
    ROOT_NUMBER.set(number | 1); // never nothing
}

fn is_of_dust(hwnd: HWND) -> bool {
    unsafe { GetPropW(hwnd, ROOT).0 as u64 == ROOT_NUMBER.get() }
}

/// The windows of all profiles.
fn family() -> Vec<HWND> {
    let (mut found, mut last) = (Vec::new(), None);
    while let Ok(next) = unsafe { FindWindowExW(None, last, w!("BrowserWindow"), None) } {
        if is_of_dust(next) {
            found.push(next);
        }
        last = Some(next);
    }
    found
}

const APART: PCWSTR = w!("DustApart");

/// A window that was pulled away from the others only stands for its own profile.
pub fn set_apart(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            let _ = SetPropW(hwnd, APART, Some(HANDLE(1 as _)));
        } else {
            let _ = RemovePropW(hwnd, APART);
        }
    }
    tell_family();
}

pub fn is_apart(hwnd: HWND) -> bool {
    unsafe { !GetPropW(hwnd, APART).is_invalid() }
}

/// Whether another window can be seen that still has all profiles in its row.
pub fn others_together(hwnd: HWND) -> bool {
    family().into_iter().any(|w| w != hwnd && !waits(w) && !is_apart(w) && unsafe { IsWindowVisible(w).as_bool() })
}

/// Lets every window look again at which profiles have a window of their own.
pub fn tell_family() {
    for w in family() {
        unsafe {
            let _ = PostMessageW(Some(w), WM_FAMILY, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn same_process(one: HWND, other: HWND) -> bool {
    process_of(one) == process_of(other)
}

/// Whether Windows saves the battery at the moment.
pub fn saves_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut power = SYSTEM_POWER_STATUS::default();
    let known = unsafe { GetSystemPowerStatus(&mut power).is_ok() };
    known && power.SystemStatusFlag == 1
}

/// How much this computer can move, by its parts alone.
pub fn motion_guess() -> browser_core::pace::Motion {
    use browser_core::pace::Motion;
    if in_background() { Motion::Full } else if built().1 { Motion::Bare } else if built().0 || draws_slowly() { Motion::Less } else { Motion::Full }
}

/// Whether Dust should ask little of this computer: it has little memory or few processors, or it saves its battery.
pub fn is_weak() -> bool {
    built().0 || saves_battery()
}

/// Whether this computer was built weak, and whether it is one of the weakest: two threads, as before 2009, or hardly the memory for Windows.
fn built() -> (bool, bool) {
    static BUILT: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    *BUILT.get_or_init(|| {
        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let known = unsafe { GlobalMemoryStatusEx(&mut memory).is_ok() };
        let threads = std::thread::available_parallelism().map_or(8, |n| n.get());
        (known && memory.ullTotalPhys < 9 << 30 || threads <= 4, known && memory.ullTotalPhys < 3 << 30 || threads <= 2)
    })
}

static SMALL_GRAPHICS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Looks once, beside everything else, whether this computer has a graphics card with memory of its own.
pub fn look_at_graphics() {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
    std::thread::spawn(|| {
        let largest = unsafe {
            let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return };
            (0..).map_while(|i| factory.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok()).filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).map(|d| d.DedicatedVideoMemory).max()
        };
        let _ = SMALL_GRAPHICS.set(largest.unwrap_or(0) < 1 << 30);
    });
}

/// Whether movement costs this computer much: a laptop, where the engine draws with the small chip even beside a large one, or no card at all.
pub fn draws_slowly() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut power = SYSTEM_POWER_STATUS::default();
    // 128 says that there is no battery, and 255 that Windows doesn't know.
    let laptop = unsafe { GetSystemPowerStatus(&mut power).is_ok() } && power.BatteryFlag & 128 == 0;
    // Over the network every movement is sent as pictures.
    let far = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
    laptop || far || SMALL_GRAPHICS.get().copied().unwrap_or(false)
}

fn waits(hwnd: HWND) -> bool {
    unsafe { !GetPropW(hwnd, ASIDE).is_invalid() }
}

/// Whether the person sees any window of any profile. A minimized one counts, as it is in the taskbar.
pub fn any_seen() -> bool {
    family().into_iter().any(|w| unsafe { IsWindowVisible(w).as_bool() })
}

fn without_fading(hwnd: HWND, act: impl FnOnce()) {
    let set = |off: bool| unsafe {
        let value = BOOL::from(off);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &raw const value as *const c_void, 4);
    };
    set(true);
    act();
    set(false);
}

/// Gives a window that is not showing the place of another profile's. Says whether that one fills its screen.
pub fn copy_place(hwnd: HWND, from: isize) -> Option<bool> {
    let from = HWND(from as _);
    if !is_of_dust(from) {
        return None;
    }
    let before = placement(from)?;
    let mut now = RECT::default();
    unsafe {
        GetWindowRect(from, &mut now).ok()?;
        // Snapped to a side, a window is elsewhere than where it would go back to.
        let r = if before.maximized || IsIconic(from).as_bool() { RECT { left: before.left, top: before.top, right: before.right, bottom: before.bottom } } else { now };
        SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE).ok()?;
    }
    Some(before.maximized)
}

/// Shows a window where another profile's is, right on top of it.
pub fn show_instead(hwnd: HWND, maximized: bool, from: isize) {
    without_fading(hwnd, || {
        let maximized = copy_place(hwnd, from).unwrap_or(maximized);
        unsafe {
            let _ = RemovePropW(hwnd, ASIDE);
            if in_background() {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                return;
            }
            let _ = ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
            let _ = SetForegroundWindow(hwnd);
        }
    });
    let from = HWND(from as _);
    set_apart(hwnd, is_of_dust(from) && is_apart(from));
}

/// Tells a window of another profile that what it wanted is showing.
pub fn say_taken(from: isize, stays: bool) {
    let from = HWND(from as _);
    if is_of_dust(from) {
        unsafe {
            let _ = PostMessageW(Some(from), WM_TAKEN, WPARAM(stays.into()), LPARAM(0));
        }
    }
}

/// Shows a window of the same size as another profile's, held below this point of the screen.
pub fn show_beside(hwnd: HWND, from: isize, (x, y): (i32, i32)) {
    let _ = copy_place(hwnd, from);
    unsafe {
        let _ = RemovePropW(hwnd, ASIDE);
        let mut now = RECT::default();
        let _ = GetWindowRect(hwnd, &mut now);
        let (left, top) = (x - scaled(hwnd, 60), y - scaled(hwnd, 20));
        let wanted = RECT { left, top, right: left + now.right - now.left, bottom: top + now.bottom - now.top };
        let r = if in_background() { wanted } else { fit(wanted, monitor(MonitorFromRect(&raw const wanted, MONITOR_DEFAULTTONEAREST)).rcWork) };
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, if in_background() { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL });
        if !in_background() {
            let _ = SetForegroundWindow(hwnd);
        }
    }
    set_apart(hwnd, true);
}

/// Moves a window to where it was let go.
pub fn put_at(hwnd: HWND, at: (i32, i32)) {
    let apart = is_apart(hwnd);
    show_beside(hwnd, hwnd.0 as isize, at);
    set_apart(hwnd, apart);
}

/// The window of another profile whose row of tabs is right behind this one.
pub fn relative_behind(hwnd: HWND, mouse: POINT) -> Option<HWND> {
    tabs_behind(hwnd, mouse).map(|(behind, _)| behind).filter(|w| is_of_dust(*w) && !is_ours(*w) && !waits(*w))
}

/// The window of another profile that shows at a point on the screen, anywhere in it.
pub fn relative_at(hwnd: HWND, mouse: POINT) -> Option<HWND> {
    let fits = |w: &HWND| is_of_dust(*w) && !is_ours(*w) && !waits(*w);
    behind(hwnd, mouse).map(|(behind, _)| behind).filter(fits).or_else(|| {
        // It may as well lie above this one.
        let mut next = hwnd;
        while let Ok(above) = unsafe { GetWindow(next, GW_HWNDPREV) } {
            if fits(&above) && covers(above, mouse) && unsafe { IsWindowVisible(above).as_bool() && !IsIconic(above).as_bool() } {
                return Some(above);
            }
            next = above;
        }
        None
    })
}

pub fn covers(hwnd: HWND, mouse: POINT) -> bool {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).is_ok() && (rect.left..rect.right).contains(&mouse.x) && (rect.top..rect.bottom).contains(&mouse.y) }
}

fn process_of(hwnd: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    process
}

/// The window that the Dust with this dispatcher shows, if there is one.
pub fn seen_of(dispatcher: HWND) -> Option<HWND> {
    let process = process_of(dispatcher);
    family().into_iter().find(|w| process_of(*w) == process && !waits(*w) && unsafe { IsWindowVisible(*w).as_bool() })
}

/// Asks the window of another profile to go behind this one.
pub fn call_behind(relative: HWND, hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(relative), WM_GO_BEHIND, WPARAM(0), LPARAM(hwnd.0 as isize));
    }
}

/// A window of another profile that can be seen, the nearest to the front first.
pub fn relative_seen() -> Option<HWND> {
    family().into_iter().find(|w| !is_ours(*w) && !waits(*w) && unsafe { IsWindowVisible(*w).as_bool() })
}

pub fn others_wait() -> bool {
    family().into_iter().any(|w| waits(w) && !is_ours(w))
}

pub fn say_near(relative: HWND, hwnd: HWND, near: bool) {
    unsafe {
        let _ = PostMessageW(Some(relative), WM_GUEST_NEAR, WPARAM(near.into()), LPARAM(hwnd.0 as isize));
    }
}

pub fn step_aside(hwnd: HWND) {
    without_fading(hwnd, || unsafe {
        let _ = SetPropW(hwnd, ASIDE, Some(HANDLE(1 as _)));
        let _ = ShowWindow(hwnd, SW_HIDE);
    });
    set_apart(hwnd, false);
}

pub fn step_forward(hwnd: HWND) {
    unsafe {
        let _ = RemovePropW(hwnd, ASIDE);
        let _ = ShowWindow(hwnd, if in_background() { SW_SHOWNOACTIVATE } else { SW_SHOW });
    }
    tell_family();
}

/// The next window that comes to the front may be another program's, as the person asked for it here.
pub fn let_others_forward() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Asks one window that waits to show itself again.
pub fn call_back() {
    if let Some(next) = family().into_iter().find(|w| waits(*w) && !is_ours(*w)) {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(next), WM_COME_BACK, WPARAM(0), LPARAM(0));
        }
    }
}

/// Closes the Dust that this dispatcher belongs to, if nobody sees it.
/// Marks a window that only stands for a Dust without windows.
pub fn mark_waiting(hwnd: HWND) {
    unsafe {
        let _ = SetPropW(hwnd, WAITING, Some(HANDLE(1 as _)));
    }
}

pub fn quit() {
    crate::toast::end();
    unsafe { PostQuitMessage(0) };
}

pub fn is_minimized(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd).as_bool() }
}

pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn is_bare_alt(wparam: WPARAM, lparam: LPARAM) -> bool {
    wparam.0 & 0xfff0 == SC_KEYMENU as usize && lparam.0 != ' ' as isize
}

unsafe extern "system" fn notices_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_CLOSE => LRESULT(0),
        // The person goes on typing where they are.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        // Whatever Windows shows of it before its page does has the colour of the menu.
        WM_ERASEBKGND if BARS.with_borrow(|b| b.contains_key(&(hwnd.0 as isize))) => unsafe {
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let brush = CreateSolidBrush(BARS.with_borrow(|b| b[&(hwnd.0 as isize)]));
            FillRect(HDC(wparam.0 as _), &rect, brush);
            let _ = DeleteObject(brush.into());
            return LRESULT(1);
        },
        WM_ACTIVATE if wparam.0 & 0xffff == WA_INACTIVE as usize => crate::popup::deliver(PopupCommand::Left),
        WM_CLOSE => {
            crate::popup::deliver(PopupCommand::Close);
            return LRESULT(0);
        }
        WM_SYSCOMMAND if is_bare_alt(wparam, lparam) => return LRESULT(0),
        // A click on a suggestion must not take the keyboard from the address bar.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Puts the window under the mouse, held at this point inside it, and lets Windows move it from there, so snapping works.
pub fn drag(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        if in_background() {
            return show(hwnd, false);
        }
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        if !is_maximized(hwnd) {
            let (mut frame, mut inside) = (RECT::default(), POINT { x, y: y + top_strip(hwnd) });
            let _ = GetWindowRect(hwnd, &mut frame);
            let _ = ClientToScreen(hwnd, &mut inside);
            let (left, top) = (mouse.x - (inside.x - frame.left), mouse.y - (inside.y - frame.top));
            let _ = SetWindowPos(hwnd, Some(HWND_TOP), left, top, 0, 0, SWP_NOSIZE);
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        if GetAsyncKeyState(button.0.into()) < 0 {
            let _ = ReleaseCapture();
            let at = (mouse.x as u16 as isize) | ((mouse.y as u16 as isize) << 16);
            let _ = PostMessageW(Some(hwnd), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(at));
        }
    }
}

/// Where the mouse was at the message being handled, which may be a while ago. Test windows are held by their tab.
fn carrying_mouse(hwnd: HWND) -> POINT {
    let mut at = POINT { x: 60, y: 20 };
    unsafe {
        if in_background() {
            let _ = ClientToScreen(hwnd, &mut at);
        } else {
            let packed = GetMessagePos();
            at = POINT { x: packed as i16 as i32, y: (packed >> 16) as i16 as i32 };
        }
    }
    at
}

fn is_ours(hwnd: HWND) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    process == std::process::id()
}

thread_local! {
    /// Whether a window is being moved by its bar right now, and not made larger.
    static CARRIED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn is_carried() -> bool {
    CARRIED.get() || in_background()
}

/// Lets what is behind a carried window show through it.
pub fn see_through(hwnd: HWND, on: bool) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, if on { style | layered } else { style & !layered });
        if on {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 130, LWA_ALPHA);
        }
    }
}

/// The window right behind this one at a point on the screen, if its row of tabs is there, and how far along the row.
pub fn tabs_behind(hwnd: HWND, mouse: POINT) -> Option<(HWND, i32)> {
    let (next, at) = behind(hwnd, mouse)?;
    // Close to the row is close enough.
    let (row, near) = (top_strip(next) + scaled(next, 44), scaled(next, 20));
    (-near..row + near).contains(&at.y).then_some((next, at.x))
}

/// The window that shows right behind this one at a point on the screen, and where in it that is.
pub fn behind(hwnd: HWND, mouse: POINT) -> Option<(HWND, POINT)> {
    unsafe {
        let mut next = hwnd;
        loop {
            next = GetWindow(next, GW_HWNDNEXT).ok()?;
            let mut rect = RECT::default();
            let _ = GetWindowRect(next, &mut rect);
            let above = if is_ours(next) { scaled(next, 20) } else { 0 };
            let covers = (rect.left..rect.right).contains(&mouse.x) && (rect.top - above..rect.bottom).contains(&mouse.y);
            let see_through = GetWindowLongPtrW(next, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            // Tests run below everything else on the screen, and must not find the windows that the person has open.
            if in_background() && !is_of_dust(next) {
                continue;
            }
            if covers && !see_through && IsWindowVisible(next).as_bool() && !IsIconic(next).as_bool() && !is_cloaked(next) {
                break;
            }
        }
        let mut at = mouse;
        let _ = ScreenToClient(next, &mut at);
        Some((next, at))
    }
}

/// Windows keeps some windows, such as those of suspended apps, "visible" while showing nothing.
fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
    }
    cloaked != 0
}

pub fn open_file(hwnd: HWND, path: &Path) -> bool {
    unsafe { ShellExecuteW(Some(hwnd), w!("open"), &HSTRING::from(path.as_os_str()), None, None, SW_SHOWNORMAL).0 as usize > 32 }
}

/// Opens the page of Windows with the passkeys it keeps.
pub fn passkeys(hwnd: HWND) {
    if !in_background() {
        unsafe { ShellExecuteW(Some(hwnd), w!("open"), w!("ms-settings:savedpasskeys"), None, None, SW_SHOWNORMAL) };
    }
}

/// Whether Windows opens links with this copy. None if no installer told Windows about it.
pub fn is_default_browser() -> Option<bool> {
    if in_background() {
        return std::env::var("BROWSER_TEST_DEFAULT").ok().map(|v| v == "ours");
    }
    let exe = std::env::current_exe().ok()?.to_string_lossy().to_lowercase();
    let mut text = [0u16; 1024];
    let mut size = 2048;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Classes\DustURL\shell\open\command"), None, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)).ok().ok()?;
        let command = String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]).to_lowercase();
        if !command.contains(&exe) {
            return None;
        }
        let asks: IApplicationAssociationRegistration = CoCreateInstance(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER).ok()?;
        let Ok(name) = asks.QueryCurrentDefault(w!("https"), AT_URLPROTOCOL, AL_EFFECTIVE) else { return Some(false) };
        let ours = name.to_string().is_ok_and(|n| n == "DustURL");
        CoTaskMemFree(Some(name.0.cast()));
        Some(ours)
    }
}

/// Windows lets nobody but the person choose the usual browser. This opens its page about Dust.
pub fn open_default_apps(hwnd: HWND) {
    if !in_background() {
        unsafe { ShellExecuteW(Some(hwnd), w!("open"), w!("ms-settings:defaultapps?registeredAppUser=Dust"), None, None, SW_SHOWNORMAL) };
    }
}

/// Opens Windows' own list of screens to send the picture to.
pub fn cast(hwnd: HWND) -> bool {
    in_background() || unsafe { ShellExecuteW(Some(hwnd), w!("open"), w!("ms-settings-connectabledevices:devicediscovery"), None, None, SW_SHOWNORMAL).0 as usize > 32 }
}

/// The language in which Windows itself speaks, if Dust speaks it too. Tests ask for one by name.
pub fn ui_language() -> Language {
    known_language().unwrap_or_default()
}

/// The same, or nothing when Windows speaks one that Dust doesn't.
pub fn known_language() -> Option<Language> {
    if in_background() {
        return std::env::var("BROWSER_TEST_LANGUAGE").ok().and_then(|l| Language::named(&l));
    }
    // The low ten bits are the language, the others the country.
    match unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF {
        0x01 => Some(Language::Ar),
        0x0A => Some(Language::Es),
        0x09 => Some(Language::En),
        _ => None,
    }
}

/// The language of Windows' dates and numbers, such as "ar" or "en".
pub fn language() -> String {
    let mut name = [0; 85];
    let length = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut name) }.max(1) as usize;
    let name = String::from_utf16_lossy(&name[..length - 1]);
    match name.split('-').next().unwrap_or_default() {
        "" => "en".into(),
        "zh" => name, // written in two ways
        language => language.into(),
    }
}

/// The Downloads folder of Windows, wherever the person has put it.
pub fn downloads_folder() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast()));
        folder
    }
}

pub fn open_folder(hwnd: HWND, folder: &Path) {
    unsafe {
        ShellExecuteW(Some(hwnd), w!("explore"), &HSTRING::from(folder.as_os_str()), None, None, SW_SHOWNORMAL);
    }
}

pub fn show_in_folder(hwnd: HWND, path: &Path) {
    let argument = HSTRING::from(format!("/select,\"{}\"", path.display()));
    unsafe {
        ShellExecuteW(Some(hwnd), None, w!("explorer.exe"), &argument, None, SW_SHOWNORMAL);
    }
}

pub fn windows_is_dark() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&raw mut light as *mut c_void), Some(&mut size),
        );
    }
    light == 0
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let id = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as usize;
        match message {
            WM_NCCALCSIZE if wparam.0 != 0 && has_frame(hwnd) => {
                // Keep the normal side and bottom borders, and give the title bar's space to us.
                let rect = &mut (*(lparam.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = rect.top;
                let result = DefWindowProcW(hwnd, message, wparam, lparam);
                let dpi = GetDpiForWindow(hwnd);
                let frame = GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                rect.top = if is_maximized(hwnd) { top + frame } else { top };
                return result;
            }
            WM_NCHITTEST => {
                let hit = DefWindowProcW(hwnd, message, wparam, lparam);
                let mut at = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut at);
                if hit.0 == HTCLIENT as isize && at.y < top_strip(hwnd) {
                    return LRESULT(HTTOP as isize);
                }
                return hit;
            }
            WM_ERASEBKGND => {
                let mut rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut rect);
                let brush = CreateSolidBrush(BARS.with_borrow(|b| b.get(&(hwnd.0 as isize)).copied().unwrap_or(COLORREF(0xe0e4e7))));
                FillRect(HDC(wparam.0 as _), &rect, brush);
                let _ = DeleteObject(brush.into());
                if !GetPropW(hwnd, w!("DustStarting")).is_invalid() {
                    let base = BARS.with_borrow(|b| b.get(&(hwnd.0 as isize)).copied().unwrap_or(COLORREF(0xe0e4e7))).0;
                    let channels = base.to_le_bytes();
                    let light = u16::from(channels[0]) + u16::from(channels[1]) + u16::from(channels[2]) > 384;
                    let tint = |c: u8| if light { c.saturating_sub(18) } else { c.saturating_add(22) };
                    let brush = CreateSolidBrush(COLORREF(u32::from_le_bytes([tint(channels[0]),tint(channels[1]),tint(channels[2]),0])));
                    let (w,h) = (rect.right,rect.bottom);
                    for r in [RECT{left:scaled(hwnd,18),top:scaled(hwnd,12),right:w/3,bottom:scaled(hwnd,38)},RECT{left:w/5,top:scaled(hwnd,53),right:w*4/5,bottom:scaled(hwnd,85)},RECT{left:w/3,top:h/3,right:w*2/3,bottom:h/3+scaled(hwnd,36)},RECT{left:w/4,top:h/3+scaled(hwnd,64),right:w*3/4,bottom:h/3+scaled(hwnd,124)}] {
                        FillRect(HDC(wparam.0 as _), &r, brush);
                    }
                    let _ = DeleteObject(brush.into());
                }
                return LRESULT(1);
            }
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(hwnd) as i32;
                (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 520 * dpi / 96, y: 360 * dpi / 96 };
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let r = *(lparam.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                return LRESULT(0);
            }
            WM_SIZE | WM_MOVE if id != 0 => {
                post(Event::Resized(id));
                if message == WM_MOVE {
                    post(Event::WindowMoved { window: id, mouse: carrying_mouse(hwnd) });
                }
            }
            WM_EXITSIZEMOVE if id != 0 => {
                // Esc puts the window back, and then it was not dropped anywhere.
                let canceled = GetAsyncKeyState(VK_ESCAPE.0.into()) < 0 && !in_background();
                CARRIED.set(false);
                post(Event::WindowDropped { window: id, canceled });
            }
            WM_TAKEN if id != 0 => {
                post(Event::Taken { window: id, stays: wparam.0 == 1 });
                return LRESULT(0);
            }
            WM_GUEST_NEAR if id != 0 => {
                post(Event::GuestNear(id, wparam.0 == 1, lparam.0));
                return LRESULT(0);
            }
            WM_FAMILY => {
                post(Event::Family);
                return LRESULT(0);
            }
            WM_DESTROY => tell_family(),
            WM_MOVING if id != 0 => CARRIED.set(true),
            WM_ENTERSIZEMOVE if id != 0 => CARRIED.set(false),
            WM_GO_BEHIND if id != 0 => {
                let front = HWND(lparam.0 as *mut _);
                // Other programs can send this too, and nothing may hide for them.
                if is_of_dust(front) && !is_ours(front) && !waits(front) {
                    post(Event::GoBehind(id, front));
                }
                return LRESULT(0);
            }
            WM_COME_BACK if id != 0 => {
                post(Event::ComeBack(id));
                return LRESULT(0);
            }
            // The bar at the top is ours, and so is its menu. A minimized window has nowhere to show it.
            WM_NCRBUTTONDOWN if id != 0 && matches!(wparam.0 as u32, HTCAPTION | HTTOP | HTSYSMENU) => return LRESULT(0),
            WM_NCRBUTTONUP if id != 0 && matches!(wparam.0 as u32, HTCAPTION | HTTOP | HTSYSMENU) => {
                post(Event::FrameMenu(id, POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 }));
                return LRESULT(0);
            }
            WM_POPUPSYSTEMMENU if id != 0 && !IsIconic(hwnd).as_bool() => {
                post(Event::FrameMenu(id, POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 }));
                return LRESULT(0);
            }
            WM_SYSCOMMAND if id != 0 && wparam.0 & 0xfff0 == SC_KEYMENU as usize && lparam.0 == ' ' as isize && !IsIconic(hwnd).as_bool() => {
                let mut at = POINT { x: scaled(hwnd, 8), y: scaled(hwnd, 40) };
                let _ = ClientToScreen(hwnd, &mut at);
                post(Event::FrameMenu(id, at));
                return LRESULT(0);
            }
            WM_ACTIVATE if id != 0 => post(Event::Look),
            WM_SETFOCUS if id != 0 => post(Event::Focused(id)),
            // Alt alone would open an invisible menu here, and every page would wait for it. Alt+Space still works.
            WM_SYSCOMMAND if is_bare_alt(wparam, lparam) => return LRESULT(0),
            WM_SETTINGCHANGE if id != 0 => post(Event::ThemeChanged),
            // The battery is being saved now, or no longer.
            WM_POWERBROADCAST if id != 0 && wparam.0 == PBT_APMPOWERSTATUSCHANGE as usize => post(Event::ThemeChanged),
            WM_CLOSE => {
                post(Event::CloseWindow(id));
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, message, wparam, lparam)
    }
}

pub fn bring_forward(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_a_page_is_copied_for_every_program() {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
        let plain = plain_picture(include_bytes!("../../../dust-browser-web/public/icon-192.png")).expect("a picture");
        let number = |at: usize| i32::from_le_bytes(plain[at..at + 4].try_into().expect("four bytes"));
        assert_eq!((number(0), number(4), number(8), plain.len()), (40, 192, 192, 40 + 192 * 192 * 4));
        assert!(plain[40..].iter().any(|b| *b > 40));
        assert!(plain_picture(b"no picture").is_none());
    }

    #[test]
    fn a_window_never_reaches_behind_the_taskbar_or_off_the_screen() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        let tall = RECT { left: 100, top: 50, right: 2020, bottom: 1340 };
        assert_eq!(fit(tall, area), RECT { left: 0, top: 0, right: 1920, bottom: 1032 });
        let fine = RECT { left: 10, top: 20, right: 900, bottom: 700 };
        assert_eq!(fit(fine, area), fine);
    }
}
