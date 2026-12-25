//! Reads what an extension says about itself before it is allowed in.

use serde_json::Value;
use std::{fs, path::{Path, PathBuf}};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub about: String,
    /// What it will be able to do, in plain words.
    pub powers: Vec<String>,
    pub options: Option<String>,
    pub popup: Option<String>,
}

const EVERYWHERE: &str = "Read and change everything on all websites";
/// Too small a matter to ask about.
const HARMLESS: [&str; 12] = ["storage", "unlimitedStorage", "alarms", "contextMenus", "menus", "activeTab", "idle", "offscreen", "sidePanel", "fontSettings", "theme", "favicon"];
const NAMED: [(&str, &str); 20] = [
    ("tabs", "See the addresses of your open tabs"), ("history", "Read and change your history"), ("bookmarks", "Read and change bookmarks"),
    ("cookies", "Read the cookies that keep you signed in"), ("webRequest", "See what websites load"), ("webRequestBlocking", "Block or change what websites load"),
    ("declarativeNetRequest", "Block content on websites"), ("declarativeNetRequestWithHostAccess", "Block content on websites"), ("scripting", "Run its own code on websites it can reach"),
    ("downloads", "Manage your downloads"), ("management", "Manage your other extensions"), ("nativeMessaging", "Talk to other programs on this computer"),
    ("clipboardRead", "Read what you copy"), ("clipboardWrite", "Change what you have copied"), ("geolocation", "Know your location"),
    ("notifications", "Show notifications"), ("privacy", "Change privacy settings"), ("proxy", "Decide how you connect to the internet"),
    ("debugger", "Control pages completely"), ("webNavigation", "See which pages you open"),
];

/// Extensions' files often start with an invisible mark that is not part of the text.
fn read(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_owned())
}

/// A page inside the extension, never an address somewhere else.
fn own_page(value: &Value) -> Option<String> {
    let page = value.as_str()?.trim_start_matches("./");
    let page = if page.starts_with("//") { return None } else { page.trim_start_matches('/') };
    (!page.is_empty() && !page.contains([':', '\\']) && !page.split(['/', '?', '#']).any(|p| p == "..")).then(|| page.to_owned())
}

fn everywhere(pattern: &str) -> bool {
    pattern == "<all_urls>" || pattern.split_once("://").is_some_and(|(_, rest)| rest.starts_with("*/"))
}

impl Manifest {
    pub fn read(dir: &Path) -> Result<Self, String> {
        let text = read(&dir.join("manifest.json")).ok_or("There is no extension here: it has no manifest.json file.")?;
        let m: Value = serde_json::from_str(&text).map_err(|e| format!("The extension's manifest.json couldn't be read: {e}"))?;
        if !m["manifest_version"].is_u64() || !m["version"].is_string() {
            return Err("This doesn't look like a browser extension.".into());
        }
        let words = |key: &str| -> String {
            let raw = m[key].as_str().unwrap_or_default();
            translate(dir, m["default_locale"].as_str().unwrap_or("en"), raw).unwrap_or_else(|| raw.to_owned()).chars().take(if key == "name" { 80 } else { 300 }).collect()
        };
        let list = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect() };
        let mut sites = list(&m["host_permissions"]);
        for script in m["content_scripts"].as_array().into_iter().flatten() {
            sites.extend(list(&script["matches"]));
        }
        let mut powers = Vec::new();
        for permission in list(&m["permissions"]) {
            if permission == "<all_urls>" || permission.contains("://") {
                sites.push(permission);
            } else if let Some((_, words)) = NAMED.iter().find(|(name, _)| *name == permission) {
                powers.push(words.to_string());
            } else if !HARMLESS.contains(&permission.as_str()) {
                powers.push(format!("Use \"{}\"", permission.chars().take(60).collect::<String>()));
            }
        }
        if sites.iter().any(|s| everywhere(s)) {
            powers.insert(0, EVERYWHERE.into());
        } else if !sites.is_empty() {
            sites.sort();
            sites.dedup();
            let more = sites.len().saturating_sub(3);
            sites.truncate(3);
            powers.insert(0, format!("Read and change {}{}", sites.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }));
        }
        powers.dedup();
        let action = ["action", "browser_action", "page_action"].into_iter().find_map(|k| own_page(&m[k]["default_popup"]));
        Ok(Self {
            name: Some(words("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Unnamed extension".into()),
            version: m["version"].as_str().unwrap_or_default().chars().take(30).collect(), about: words("description"), powers,
            options: own_page(&m["options_page"]).or_else(|| own_page(&m["options_ui"]["page"])), popup: action,
        })
    }
}

/// Names are often kept apart, once per language.
fn translate(dir: &Path, locale: &str, raw: &str) -> Option<String> {
    let key = raw.strip_prefix("__MSG_")?.strip_suffix("__")?;
    if !locale.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return None;
    }
    ["en", locale].iter().find_map(|l| {
        let all: Value = serde_json::from_str(&read(&dir.join("_locales").join(l).join("messages.json"))?).ok()?;
        all.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1["message"].as_str().map(str::to_owned)
    })
}

/// The folder with the manifest: this one, or the only one inside it, as in many archives.
pub fn find_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("manifest.json").is_file() {
        return Some(dir.to_owned());
    }
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.join("manifest.json").is_file())
}

/// A .crx file is a .zip file with a signature in front of it.
pub fn zip_part(file: &[u8]) -> Option<&[u8]> {
    let number = |at: usize| file.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let rest = if file.starts_with(b"Cr24") {
        let start = match number(4)? {
            2 => 16usize.checked_add(number(8)?)?.checked_add(number(12)?)?,
            3 => 12usize.checked_add(number(8)?)?,
            _ => return None,
        };
        file.get(start..)?
    } else {
        file
    };
    rest.starts_with(b"PK").then_some(rest)
}
