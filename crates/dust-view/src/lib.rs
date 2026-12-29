//! Dust View: the one place that knows the engine. On Windows that is WebView2, on the Mac it is Chromium through CEF.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use crate::windows::*;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
