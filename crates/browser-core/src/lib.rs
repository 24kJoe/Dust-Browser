//! Every decision the browser makes that does not need a window.

pub mod connection;
pub mod address;
pub mod closed_tabs;
pub mod download_log;
pub mod download_risk;
pub mod extension;
pub mod focus;
pub mod groups;
pub mod https_policy;
pub mod json_file;
pub mod look;
pub mod media;
pub mod menu_watch;
pub mod passwords;
pub mod permission;
pub mod profiles;
pub mod reader;
pub mod rename;
pub mod shield;
pub mod site_rules;
pub mod stores;
pub mod suggest;
pub mod words;

pub use url::Url;
