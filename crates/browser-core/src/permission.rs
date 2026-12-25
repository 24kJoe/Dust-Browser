use crate::address::is_local;
use url::Url;

const ASKABLE: [&str; 6] =
    ["Camera", "Microphone", "Geolocation", "Notifications", "ClipboardRead", "MultipleDownloads"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionAction {
    Ask,
    Deny,
}

pub fn decide(kind: &str, origin: &Url) -> PermissionAction {
    if ASKABLE.contains(&kind) && (origin.scheme() == "https" || is_local(origin)) {
        PermissionAction::Ask
    } else {
        PermissionAction::Deny
    }
}
