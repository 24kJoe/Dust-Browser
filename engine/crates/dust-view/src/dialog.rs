//! The messages and questions of scripts.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

/// Shows a message of a page, and says whether it was agreed to.
///
/// The view is in use while a script waits for the answer, so no messages may be handled here.
/// The window that asks therefore runs on another thread, and this one only waits.
pub fn show(view: HWND, title: &str, question: bool, text: &str) -> bool {
    static OPEN: AtomicBool = AtomicBool::new(false);
    let mut text: String = text.chars().take(2000).collect();
    if text.is_empty() {
        text.push(' ');
    }
    if OPEN.swap(true, Ordering::Relaxed) {
        return false;
    }
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    let (sender, answer) = channel();
    let root = unsafe { GetAncestor(view, GA_ROOT) };
    let enabled = unsafe { IsWindowVisible(root).as_bool() && !EnableWindow(root, false).as_bool() };
    std::thread::spawn(move || {
        let kind = if question { MB_OKCANCEL | MB_ICONQUESTION } else { MB_OK };
        let pressed = unsafe { MessageBoxW(None, &text, &title, kind | MB_SETFOREGROUND | MB_TOPMOST) };
        let _ = sender.send(pressed == IDOK);
    });
    let answer = loop {
        match answer.recv_timeout(Duration::from_millis(100)) {
            Ok(answer) => break answer,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break false,
            // Windows takes a window for hanging whose messages nobody looks at.
            Err(_) => unsafe {
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            },
        }
    };
    if enabled {
        unsafe {
            let _ = EnableWindow(root, true);
            let _ = SetForegroundWindow(root);
        }
    }
    OPEN.store(false, Ordering::Relaxed);
    answer
}
