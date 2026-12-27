//! Every decision the browser makes that does not need a window.

pub mod connection;
pub mod address;
pub mod bring;
pub mod closed_tabs;
pub mod download_log;
pub mod download_risk;
pub mod extension;
pub mod film;
pub mod focus;
pub mod form_fill;
pub mod groups;
pub mod https_policy;
pub mod json_file;
pub mod look;
pub mod media;
pub mod menu_watch;
pub mod pace;
pub mod passwords;
pub mod permission;
pub mod profiles;
pub mod reader;
pub mod rename;
pub mod saved_groups;
pub mod screen;
pub mod shield;
pub mod site_rules;
pub mod split;
pub mod stand;
pub mod stores;
pub mod suggest;
pub mod trail;
pub mod trick;
pub mod update;
pub mod words;

pub use url::Url;
