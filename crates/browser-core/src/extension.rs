//! Reads what an extension says about itself before it is allowed in.

use serde_json::Value;
use url::Url;
use crate::{say, words::tr};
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
    /// Its picture, about as large as a button.
    pub icon: Option<String>,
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

/// What an extension may do, in the chosen language. It is kept in English, as it was when the extension was added.
pub fn power(power: &str) -> String {
    if let Some(sites) = power.strip_prefix("Read and change ").filter(|_| tr(power) == power) {
        return match sites.strip_suffix(" more").and_then(|s| s.rsplit_once(" and ")) {
            Some((sites, more)) => say!("Read and change {0} and {1} more", sites, more),
            None => say!("Read and change {0}", sites),
        };
    }
    match power.strip_prefix("Use \"").and_then(|p| p.strip_suffix('"')) {
        Some(name) => say!("Use \"{0}\"", name),
        None => tr(power),
    }
}

/// Where an extension runs, from what it was allowed when it was added.
pub fn reach(powers: &[String]) -> &'static str {
    match powers.first().and_then(|p| p.strip_prefix("Read and change ")) {
        Some(_) if powers[0] == EVERYWHERE => "On all websites",
        Some(sites) if everywhere(sites) || sites.contains("://") => "On some websites",
        _ => "No website access",
    }
}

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
            name: Some(words("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("Unnamed extension")),
            version: m["version"].as_str().unwrap_or_default().chars().take(30).collect(), about: words("description"), powers,
            options: own_page(&m["options_page"]).or_else(|| own_page(&m["options_ui"]["page"])), popup: action, icon: picture(&m["icons"]),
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

/// The smallest picture that is still sharp on a button, or else the largest.
fn picture(icons: &Value) -> Option<String> {
    let mut sizes: Vec<(u32, String)> = icons.as_object()?.iter().filter_map(|(size, path)| Some((size.parse().ok()?, own_page(path)?))).collect();
    sizes.sort();
    sizes.iter().find(|(size, _)| *size >= 32).or(sizes.last()).map(|(_, path)| path.clone())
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

/// The number of the extension whose page in Chrome's store this is.
pub fn store_id(page: &Url) -> Option<String> {
    if page.scheme() != "https" || page.port().is_some() {
        return None;
    }
    let mut parts = page.path_segments()?;
    match page.host_str()? {
        "chromewebstore.google.com" => {}
        "chrome.google.com" if parts.next() == Some("webstore") => {}
        _ => return None,
    }
    if parts.next() != Some("detail") {
        return None;
    }
    // The name before it may be missing.
    parts.take(2).find(|p| is_id(p)).map(str::to_owned)
}

pub fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Extensions' numbers are written with the letters a to p.
pub fn letters(id: &[u8; 16]) -> String {
    id.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

/// A file from Chrome's store, taken apart but not yet checked.
pub struct Crx<'a> {
    pub id: [u8; 16],
    /// Public keys, each with what it signed the file with.
    pub proofs: Vec<(&'a [u8], &'a [u8])>,
    pub archive: &'a [u8],
    statement: &'a [u8],
}

impl<'a> Crx<'a> {
    pub fn read(file: &'a [u8]) -> Option<Self> {
        let rest = file.strip_prefix(b"Cr24\x03\0\0\0")?;
        let (size, rest) = rest.split_first_chunk::<4>()?;
        let (header, archive) = rest.split_at_checked(u32::from_le_bytes(*size) as usize)?;
        let header = fields(header)?;
        let statement = header.iter().find(|(n, _)| *n == 10_000)?.1;
        let id = fields(statement)?.iter().find(|(n, _)| *n == 1)?.1.try_into().ok()?;
        // Number 2 is the kind of signature that makers of extensions have.
        let proofs = header.iter().filter(|(n, _)| *n == 2).map(|(_, proof)| {
            let proof = fields(proof)?;
            let part = |number| proof.iter().find(|(n, _)| *n == number).map(|(_, data)| *data);
            Some((part(1)?, part(2)?))
        }).collect::<Option<_>>()?;
        archive.starts_with(b"PK").then_some(Self { id, proofs, archive, statement })
    }

    /// Exactly what the signatures are about.
    pub fn signed(&self) -> Vec<u8> {
        [&b"CRX3 SignedData\0"[..], &(self.statement.len() as u32).to_le_bytes(), self.statement, self.archive].concat()
    }
}

/// The parts of a message in Google's format. All of ours are plain bytes, so anything else means damage.
fn fields(mut data: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    fn number(data: &mut &[u8]) -> Option<u64> {
        let mut value = 0;
        for shift in (0..35).step_by(7) {
            let (first, rest) = data.split_first()?;
            *data = rest;
            value |= u64::from(first & 0x7f) << shift;
            if first & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
    let mut found = Vec::new();
    while !data.is_empty() {
        let tag = number(&mut data)?;
        if tag & 7 != 2 {
            return None;
        }
        let size = usize::try_from(number(&mut data)?).ok()?;
        let (value, rest) = data.split_at_checked(size)?;
        found.push((tag >> 3, value));
        data = rest;
    }
    Some(found)
}

/// What the maker wrote, kept beside what the engine reads.
const WHOLE: &str = "dust-manifest.json";

/// A name of a site as someone may write it: with or without https and www.
pub fn site_name(text: &str) -> Option<String> {
    let text = text.trim().trim_start_matches("*.");
    let url = Url::parse(&if text.contains("://") { text.to_owned() } else { format!("https://{text}") }).ok()?;
    let host = url.host_str().filter(|_| matches!(url.scheme(), "http" | "https"))?;
    Some(host.strip_prefix("www.").unwrap_or(host).to_owned())
}

/// What is left of a pattern on one site: nothing, the pattern itself, or that site.
fn narrowed(pattern: &str, site: &str) -> Option<String> {
    let (scheme, rest) = if pattern == "<all_urls>" { ("*", "*/*") } else { pattern.split_once("://")? };
    if !matches!(scheme, "*" | "http" | "https") {
        return None;
    }
    let (host, path) = rest.split_once('/')?;
    let inside = |a: &str, b: &str| a == b || a.strip_suffix(b).is_some_and(|front| front.ends_with('.'));
    let named = host.strip_prefix("*.").unwrap_or(host);
    let covers = host == "*" || host.starts_with("*.") && inside(site, named);
    if covers {
        Some(format!("{scheme}://*.{site}/{path}"))
    } else if inside(named, site) {
        Some(pattern.to_owned())
    } else {
        None
    }
}

fn limited(list: &Value, sites: &[String]) -> Value {
    let mut left: Vec<Value> = Vec::new();
    for one in list.as_array().into_iter().flatten() {
        let Some(text) = one.as_str() else { continue };
        if text != "<all_urls>" && !text.contains("://") {
            left.push(one.clone()); // not a site, but something it may do
            continue;
        }
        for found in sites.iter().filter_map(|s| narrowed(text, s)).map(Value::from) {
            if !left.contains(&found) {
                left.push(found);
            }
        }
    }
    left.into()
}

/// Lets an extension reach only these sites, or everything it asked for when there are none.
pub fn limit(dir: &Path, sites: &[String]) -> Result<(), String> {
    let failed = |e: std::io::Error| say!("The extension couldn't be prepared: {0}", e);
    let (file, whole) = (dir.join("manifest.json"), dir.join(WHOLE));
    if !whole.is_file() {
        if sites.is_empty() {
            return Ok(());
        }
        fs::copy(&file, &whole).map_err(failed)?;
    }
    let mut m: Value = read(&whole).and_then(|text| serde_json::from_str(&text).ok()).filter(Value::is_object).ok_or("The extension's manifest.json couldn't be read.")?;
    if !sites.is_empty() {
        for key in ["permissions", "optional_permissions", "host_permissions", "optional_host_permissions"] {
            if m[key].is_array() {
                m[key] = limited(&m[key], sites);
            }
        }
        if let Some(scripts) = m["content_scripts"].as_array_mut() {
            scripts.iter_mut().for_each(|s| s["matches"] = limited(&s["matches"], sites));
            scripts.retain(|s| s["matches"].as_array().is_some_and(|m| !m.is_empty()));
        }
    }
    fs::write(file, m.to_string()).map_err(failed)
}

/// Makes an unpacked extension from the store one that the engine loads under the same number.
pub fn prepare(dir: &Path, key: &str) -> Result<(), String> {
    let failed = |e: std::io::Error| say!("The extension couldn't be prepared: {0}", e);
    let own = dir.join("_metadata");
    if own.is_dir() {
        fs::remove_dir_all(own).map_err(failed)?;
    }
    let file = dir.join("manifest.json");
    let mut m: Value = read(&file).and_then(|text| serde_json::from_str(&text).ok()).filter(Value::is_object).ok_or("The extension's manifest.json couldn't be read.")?;
    m["key"] = key.into();
    fs::write(file, m.to_string()).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_extension_reaches_only_the_chosen_sites() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("manifest.json");
        fs::write(&file, r#"{"manifest_version":3,"version":"1","permissions":["storage","https://b.test/*"],"host_permissions":["<all_urls>","https://*.a.test/x/*","https://c.test/*"],
            "content_scripts":[{"matches":["http://*/*","https://m.a.test/*"],"js":["a.js"]},{"matches":["https://c.test/*"],"js":["c.js"]}]}"#).unwrap();
        let before: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        let now = || -> Value { serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap() };
        limit(dir.path(), &["a.test".into()]).unwrap();
        let m = now();
        assert_eq!(m["host_permissions"], serde_json::json!(["*://*.a.test/*", "https://*.a.test/x/*"]));
        assert_eq!(m["permissions"], serde_json::json!(["storage"]));
        assert_eq!(m["content_scripts"], serde_json::json!([{ "matches": ["http://*.a.test/*", "https://m.a.test/*"], "js": ["a.js"] }]));
        // Another choice starts from what the maker wrote, and none gives all of it back.
        limit(dir.path(), &["c.test".into()]).unwrap();
        assert_eq!(now()["content_scripts"][1]["js"][0], "c.js");
        limit(dir.path(), &[]).unwrap();
        assert_eq!(now(), before);
        // A name that only ends the same is another site.
        assert_eq!(narrowed("https://nota.test/*", "a.test"), None);
        assert_eq!([site_name("https://www.a.test/page"), site_name("*.b.test"), site_name("not a site"), site_name("file:///c:/")], [Some("a.test".into()), Some("b.test".into()), None, None]);
    }
}
