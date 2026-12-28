//! Dust View: a browser view with an engine of its own, to be placed in any window.
//!
//! ```no_run
//! use dust_view::{Bounds, DustView, Event};
//! # fn main() -> dust_view::Result<()> {
//! # let window = dust_view::HWND::default();
//! let view = DustView::new(window, Bounds { x: 0, y: 40, width: 800, height: 560 })?;
//! view.on_event(|view, event| match event {
//!     Event::TitleChanged(title) => println!("{title}"),
//!     Event::NewViewRequested(url) => { view.navigate(&url); }
//!     _ => {}
//! });
//! view.navigate("https://example.com");
//! # Ok(()) }
//! ```
//!
//! Each view is a child window and lives on the thread that made it, which has to run a message
//! loop. Any number of them can be used at once. Loading happens on other threads. Views should
//! be dropped before the program ends, and not be left to the end of a thread local.

mod choose;
mod dialog;
mod history;
mod keys;
mod page;
mod profile;
mod snapshot;
mod system;
mod view;

/// Makes heavy pages much quicker if the program uses it: `#[global_allocator] static MEMORY: Memory = Memory;`
pub use dust_memory::Memory;
pub use choose::downloads_folder;
pub use dust_net::{Download, Progress, Url};
pub use dust_render::{Image, save_png};
pub use profile::{clear_profile, open_profile, save_profile};
pub use snapshot::{Source, snapshot, snapshot_with_log};
pub use view::{Bounds, DustView, Event};
pub use windows::Win32::Foundation::HWND;
pub use windows::core::{Error, Result};

/// The address someone means by what they typed: `example.com`, `localhost:8000`, a whole
/// address, or the path of a file.
pub fn address(text: &str) -> Option<Url> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let path = std::path::Path::new(text);
    if path.is_absolute() {
        return Url::from_path(path);
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or("");
    let port = host.rsplit_once(':').is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()));
    if !port && let Some(url) = Url::parse(text) {
        return Some(url);
    }
    let name = host.split(':').next().unwrap_or("");
    if name.contains(char::is_whitespace) || !(name.contains('.') || name == "localhost") {
        return None;
    }
    let local = name == "localhost" || name.starts_with("127.");
    Url::parse(&format!("{}://{text}", if local { "http" } else { "https" }))
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn typed_addresses() {
        let read = |text: &str| address(text).map(|u| u.to_string());
        assert_eq!(read(" example.com/a b ").as_deref(), Some("https://example.com/a%20b"));
        assert_eq!(read("http://example.com").as_deref(), Some("http://example.com/"));
        assert_eq!(read("localhost:8000/x").as_deref(), Some("http://localhost:8000/x"));
        assert_eq!(read("example.com:8443").as_deref(), Some("https://example.com:8443/"));
        assert_eq!(read(r"C:\pages\a.html").as_deref(), Some("file:///C:/pages/a.html"));
        assert_eq!(read("about:blank").as_deref(), Some("about:blank"));
        for not in ["", "two words", "word", "what is this?"] {
            assert_eq!(read(not), None, "{not}");
        }
    }
}
