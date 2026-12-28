//! A small browser around Dust View, in one window made with nothing but Windows itself:
//!
//! `cargo run --example browser -- [--split] [--downloads=folder] [address or file]`
//!
//! `--split` shows two views side by side. The toolbar belongs to the one used last. Files go to
//! the usual folder for downloads unless another is given.

#![windows_subsystem = "windows"]

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use dust_view::{Bounds, DustView, Event, HWND, Progress, Result, Url, address, downloads_folder, open_profile};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

#[global_allocator]
static MEMORY: dust_view::Memory = dust_view::Memory;

const BACK: usize = 1;
const FORWARD: usize = 2;
const RELOAD: usize = 3;
const ADDRESS: usize = 4;
const BAR: i32 = 44;

struct Browser {
    window: HWND,
    back: HWND,
    forward: HWND,
    reload: HWND,
    address: HWND,
    status: HWND,
    views: Vec<DustView>,
    /// The view that the toolbar is about.
    active: Cell<usize>,
    font: Cell<HFONT>,
    downloads: Option<PathBuf>,
}

thread_local!(static BROWSER: RefCell<Option<Rc<Browser>>> = const { RefCell::new(None) });

fn with<T>(f: impl FnOnce(&Browser) -> T) -> Option<T> {
    let browser = BROWSER.with_borrow(|b| b.clone())?;
    Some(f(&browser))
}

impl Browser {
    fn view(&self) -> &DustView {
        &self.views[self.active.get()]
    }

    fn arrange(&self) {
        unsafe {
            let mut area = RECT::default();
            let _ = GetClientRect(self.window, &mut area);
            let dpi = GetDpiForWindow(self.window) as i32;
            let px = |v: i32| v * dpi / 96;
            let (top, status) = (px(BAR), px(24));
            let place = |w: HWND, x: i32, width: i32| {
                let _ = MoveWindow(w, x, px(8), width, px(28), true);
            };
            place(self.back, px(8), px(36));
            place(self.forward, px(48), px(36));
            place(self.reload, px(88), px(64));
            let _ = MoveWindow(self.address, px(160), px(10), (area.right - px(168)).max(0), px(24), true);
            let _ = MoveWindow(self.status, px(8), area.bottom - status + px(3), area.right - px(16), status - px(4), true);
            let count = self.views.len() as i32;
            for (i, view) in self.views.iter().enumerate() {
                let gap = if count > 1 { px(4) } else { 0 };
                let (left, right) = (area.right * i as i32 / count, area.right * (i as i32 + 1) / count);
                view.set_bounds(Bounds { x: left, y: top, width: right - left - gap, height: area.bottom - top - status });
            }
        }
    }

    fn set_font(&self) {
        unsafe {
            let height = -(GetDpiForWindow(self.window) as i32 * 10 / 72);
            let (charset, quality) = (DEFAULT_CHARSET, CLEARTYPE_QUALITY);
            let font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, charset, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, quality, 0, w!("Segoe UI"));
            for w in [self.back, self.forward, self.reload, self.address, self.status] {
                SendMessageW(w, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            }
            let _ = DeleteObject(self.font.replace(font).into());
        }
    }

    /// Makes the toolbar fit the view it is about.
    fn show_state(&self) {
        let view = self.view();
        unsafe {
            let _ = EnableWindow(self.back, view.can_go_back());
            let _ = EnableWindow(self.forward, view.can_go_forward());
            let _ = SetWindowTextW(self.reload, if view.is_loading() { w!("Stop") } else { w!("Reload") });
            if GetFocus() != self.address {
                let _ = SetWindowTextW(self.address, &HSTRING::from(view.url().unwrap_or_default()));
            }
            let _ = SetWindowTextW(self.window, &HSTRING::from(format!("{} - Dust View", view.title())));
        }
    }

    fn say(&self, text: &str) {
        unsafe {
            let _ = SetWindowTextW(self.status, &HSTRING::from(text));
        }
    }

    fn event(&self, index: usize, event: Event) {
        match event {
            Event::LinkHovered(link) => self.say(&link.unwrap_or_default()),
            Event::NewViewRequested(url) => {
                // Here, "another view" is the other half, if there is one.
                self.views[(index + 1) % self.views.len()].navigate(&url);
            }
            Event::ExternalLink(url) => self.say(&format!("Not a page: {url}")),
            Event::Failed { reason, .. } => self.say(&reason),
            Event::DownloadRequested(file) => match &self.downloads {
                Some(folder) => self.views[index].save(&file, &file.free_path(folder)),
                None => self.say("There is no folder for downloads"),
            },
            Event::DownloadProgress(file, progress) => self.say(&match progress {
                Progress::Running(size) => match file.size() {
                    Some(all) => format!("Saving {}: {} %", file.name(), size * 100 / all.max(1)),
                    None => format!("Saving {}: {} KB", file.name(), size >> 10),
                },
                Progress::Done(_) => format!("Saved {} in {}", file.name(), self.downloads.as_ref().map_or(String::new(), |f| f.display().to_string())),
                Progress::Failed(why) => format!("{} was not saved. {why}", file.name()),
                Progress::Cancelled => format!("{} was not saved", file.name()),
            }),
            Event::Started(url) if index == self.active.get() => self.say(&format!("Loading {url}")),
            Event::Finished if index == self.active.get() => self.say(""),
            _ => {}
        }
        if index == self.active.get() {
            self.show_state();
        }
    }

    fn go(&self) {
        unsafe {
            let mut text = vec![0u16; GetWindowTextLengthW(self.address) as usize + 1];
            let length = GetWindowTextW(self.address, &mut text) as usize;
            let text = String::from_utf16_lossy(&text[..length]);
            self.view().focus();
            if !self.view().navigate(&text) {
                self.say(&format!("\"{text}\" is not an address"));
            }
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_SIZE => {
            with(|b| b.arrange());
        }
        WM_DPICHANGED => unsafe {
            let r = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            with(|b| {
                b.set_font();
                b.arrange();
            });
        },
        WM_COMMAND => {
            with(|b| match wparam.0 & 0xffff {
                BACK => _ = b.view().back(),
                FORWARD => _ = b.view().forward(),
                RELOAD if b.view().is_loading() => b.view().stop(),
                RELOAD => b.view().reload(),
                _ => {}
            });
        }
        WM_CTLCOLORSTATIC => return LRESULT(unsafe { GetSysColorBrush(COLOR_WINDOW) }.0 as isize),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

/// Keys that work wherever the focus is. Says whether the message was used up.
fn shortcut(message: &MSG) -> bool {
    with(|b| unsafe {
        if message.message == WM_LBUTTONDOWN
            && let Some(i) = b.views.iter().position(|v| v.hwnd() == message.hwnd)
            && b.active.replace(i) != i
        {
            b.show_state();
        }
        if message.message != WM_KEYDOWN {
            return false;
        }
        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
        match VIRTUAL_KEY(message.wParam.0 as u16) {
            VK_RETURN if message.hwnd == b.address => b.go(),
            VK_ESCAPE if message.hwnd == b.address => {
                b.view().focus();
                b.show_state();
            }
            VK_L if ctrl => {
                let _ = SetFocus(Some(b.address));
                // Select everything in the field.
                SendMessageW(b.address, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            _ => return false,
        }
        true
    })
    .unwrap_or(false)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let split = args.iter().any(|a| a == "--split");
    let demo = || Url::from_path(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/demo.html")));
    let given = args.iter().find(|a| !a.starts_with("--"));
    let start = given
        .and_then(|a| std::path::absolute(a).ok().filter(|p| p.is_file()).and_then(|p| Url::from_path(&p)).or_else(|| address(a)))
        .or_else(demo)
        .expect("the demo has an address")
        .to_string();
    // Without a folder of its own, a second window would forget its cookies, which is no harm.
    if let Some(folder) = std::env::var_os("LOCALAPPDATA") {
        let _ = open_profile(&std::path::Path::new(&folder).join("Dust View Example"));
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszClassName: w!("DustViewBrowser"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0), class.lpszClassName, w!("Dust View"), style, CW_USEDEFAULT, CW_USEDEFAULT, 1100, 800, None, None, Some(module), None,
        )?;
        let child = |class: PCWSTR, text: PCWSTR, style: u32, id: usize| {
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style);
            CreateWindowExW(WINDOW_EX_STYLE(0), class, text, style, 0, 0, 0, 0, Some(window), Some(HMENU(id as _)), Some(module), None)
        };
        let nothing = Bounds { x: 0, y: 0, width: 0, height: 0 };
        let views = (0..if split { 2 } else { 1 }).map(|_| DustView::new(window, nothing)).collect::<Result<Vec<_>>>()?;
        let browser = Browser {
            window,
            back: child(w!("BUTTON"), w!("\u{2190}"), WS_TABSTOP.0, BACK)?,
            forward: child(w!("BUTTON"), w!("\u{2192}"), WS_TABSTOP.0, FORWARD)?,
            reload: child(w!("BUTTON"), w!("Reload"), WS_TABSTOP.0, RELOAD)?,
            address: child(w!("EDIT"), w!(""), WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32, ADDRESS)?,
            status: child(w!("STATIC"), w!(""), 0x4000, 0)?,
            views: views.clone(),
            active: Cell::new(0),
            font: Cell::default(),
            downloads: args.iter().find_map(|a| a.strip_prefix("--downloads=").map(PathBuf::from)).or_else(downloads_folder),
        };
        browser.set_font();
        browser.arrange();
        BROWSER.set(Some(Rc::new(browser)));
        for (i, view) in views.iter().enumerate() {
            view.on_event(move |_, event| _ = with(|b| b.event(i, event)));
            view.navigate(if i == 0 { &start } else { "https://example.com" });
        }
        views[0].focus();
        let _ = ShowWindow(window, SW_SHOW);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if !shortcut(&message) {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        // Left to the end of the program, it would go when the threads it knows are gone already.
        BROWSER.take();
    }
    Ok(())
}
