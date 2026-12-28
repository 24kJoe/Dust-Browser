//! Loading: addresses, HTTP and HTTPS, files, `data:`, and turning bytes into text.
//!
//! HTTP and TLS are those of Windows (WinHTTP and Schannel), so certificates are checked against
//! the Windows store, proxies are those of the system, and fixes come with Windows Update.

mod cache;
mod cookies;
mod decode;
mod download;
mod http;
mod loader;
pub mod profile;
mod url;

pub use cache::clear_cache;
pub use cookies::{is_same_site, script_cookies, set_script_cookie};
pub use decode::decode_text;
pub use download::{Download, Keep, Progress, is_attachment};
pub use loader::{Error, Loader, MAX_SIZE, Request, Response, fetch, may_load};
pub use url::Url;
