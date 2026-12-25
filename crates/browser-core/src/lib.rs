//! Every decision the browser makes that does not need a window.

pub mod connection;
pub mod address;
pub mod closed_tabs;
pub mod download_risk;
pub mod https_policy;
pub mod json_file;
pub mod permission;
pub mod rename;
pub mod stores;

pub use url::Url;
