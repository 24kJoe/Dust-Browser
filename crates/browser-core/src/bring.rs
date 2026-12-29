//! Reads what other browsers keep, to bring it into Dust. Nothing of theirs is ever changed.

use crate::{groups::GROUP_COLORS, json_file, look::short, saved_groups::SavedTab, stores::PageEntry};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, HashSet}, io, path::Path};
use url::Url;

/// How a browser keeps its profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Chromium,
    /// Keeps its only profile, or its profiles beside each other, without a folder for all of them.
    Opera,
    Firefox,
}

/// Name, whether its data moves with the person to other computers of a company, folder and family.
pub const BROWSERS: [(&str, bool, &str, Family); 17] = [
    ("Chrome", false, "Google/Chrome/User Data", Family::Chromium),
    ("Chrome Beta", false, "Google/Chrome Beta/User Data", Family::Chromium),
    ("Chrome Canary", false, "Google/Chrome SxS/User Data", Family::Chromium),
    // Named by what it is: the one that comes with Windows.
    ("The browser of Windows", false, "Microsoft/Edge/User Data", Family::Chromium),
    ("Brave", false, "BraveSoftware/Brave-Browser/User Data", Family::Chromium),
    ("Vivaldi", false, "Vivaldi/User Data", Family::Chromium),
    ("Yandex", false, "Yandex/YandexBrowser/User Data", Family::Chromium),
    ("Chromium", false, "Chromium/User Data", Family::Chromium),
    ("Thorium", false, "Thorium/User Data", Family::Chromium),
    ("Opera", true, "Opera Software/Opera Stable", Family::Opera),
    ("Opera GX", true, "Opera Software/Opera GX Stable", Family::Opera),
    ("Firefox", true, "Mozilla/Firefox", Family::Firefox),
    ("Zen", true, "zen", Family::Firefox),
    ("LibreWolf", true, "librewolf", Family::Firefox),
    ("Waterfox", true, "Waterfox", Family::Firefox),
    ("Floorp", true, "Floorp", Family::Firefox),
    ("Tor Browser", true, "Tor Browser", Family::Firefox),
];

/// The other browsers that somebody used here, by their folders alone. `home` tells the folder of programs' data, for those that move along or not.
pub fn browsers_here(home: impl Fn(bool) -> Option<std::path::PathBuf>) -> Vec<&'static str> {
    BROWSERS.iter().filter(|(_, roaming, path, family)| home(*roaming).is_some_and(|h| {
        let root = h.join(path);
        match family {
            Family::Firefox => root.join("profiles.ini").is_file(),
            Family::Opera => root.join("Local State").is_file() || root.join("Bookmarks").is_file(),
            Family::Chromium => root.join("Local State").is_file(),
        }
    })).map(|(name, ..)| *name).collect()
}

/// A page someone kept in another browser, and the folders it was in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub page: PageEntry,
    pub folder: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    /// Its place in the list of groups.
    pub group: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenTabs {
    pub tabs: Vec<OpenTab>,
    /// Name and colour.
    pub groups: Vec<(String, String)>,
}

impl Mark {
    /// As Dust keeps it.
    pub fn into_page(self) -> PageEntry {
        PageEntry { title: short(&self.page.title, 200), folder: short(&self.folder.join(" / "), 200), ..self.page }
    }
}

impl OpenTabs {
    /// As groups that are kept: name, colour and tabs. Those without a group get one with this name, so that none of them has to be loaded now.
    pub fn into_groups(self, rest: &str) -> Vec<(String, String, Vec<SavedTab>)> {
        let mut all: Vec<_> = self.groups.into_iter().map(|(name, color)| (if name.trim().is_empty() { rest.to_owned() } else { short(&name, 40) }, color, Vec::<SavedTab>::new())).collect();
        all.push((short(rest, 40), GROUP_COLORS[1].to_owned(), Vec::new()));
        let last = all.len() - 1;
        for t in self.tabs {
            let to = &mut all[t.group.unwrap_or(last).min(last)].2;
            if !to.iter().any(|s| s.url == t.url) {
                to.push(SavedTab { url: t.url, title: short(&t.title, 200) });
            }
        }
        all.retain(|(.., tabs)| !tabs.is_empty());
        all
    }
}

/// What came in with one import, so that exactly this can be taken out again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    pub at: u64,
    pub from: String,
    pub bookmarks: Vec<String>,
    /// Only numbers made of the visits. Otherwise a history that was deleted could still be read here.
    pub visits: Vec<u64>,
    /// The numbers of the groups.
    pub groups: Vec<usize>,
    /// How many bookmarks were there before.
    #[serde(default)]
    pub already: usize,
    #[serde(default)]
    pub addresses: Vec<usize>,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub preferences: Vec<crate::migration::Change>,
    #[serde(default)]
    pub skipped: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl Batch {
    pub fn is_empty(&self) -> bool {
        self.bookmarks.is_empty() && self.visits.is_empty() && self.groups.is_empty() && self.addresses.is_empty() && self.extensions.is_empty() && self.preferences.is_empty()
    }
}

/// The imports of a profile, the newest first.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Batches(pub Vec<Batch>);

const BATCHES: &str = "brought.json";

impl Batches {
    pub fn load(dir: &Path) -> io::Result<Self> {
        json_file::load(&dir.join(BATCHES))
    }

    pub fn add(dir: &Path, batch: Batch) -> io::Result<()> {
        let mut all = Self::load(dir)?;
        all.0.insert(0, batch);
        all.0.truncate(20);
        json_file::save(&dir.join(BATCHES), &all)
    }

    pub fn take(dir: &Path, at: u64, from: &str) -> io::Result<Option<Batch>> {
        let mut all = Self::load(dir)?;
        let Some(found) = all.0.iter().position(|b| b.at == at && b.from == from) else { return Ok(None) };
        let batch = all.0.remove(found);
        json_file::save(&dir.join(BATCHES), &all)?;
        Ok(Some(batch))
    }
}

/// A number for a visit that stays the same in every version of Dust.
pub fn mark(p: &PageEntry) -> u64 {
    p.url.bytes().chain(p.at.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325, |sum, b| (sum ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// Seconds between 1601, where Chromium starts to count, and 1970.
const OLD_START: u64 = 11_644_473_600;

/// Chromium counts microseconds since 1601.
pub fn since_1601(micros: i64) -> u64 {
    (micros.max(0) as u64 / 1_000_000).saturating_sub(OLD_START)
}

pub fn is_web(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

/// The profiles a browser of the Chromium family lists in its file "Local State": folder and name.
pub fn chromium_profiles(local_state: &str) -> Vec<(String, String)> {
    let Ok(state) = serde_json::from_str::<Value>(local_state) else { return Vec::new() };
    let Some(all) = state["profile"]["info_cache"].as_object() else { return Vec::new() };
    let mut list: Vec<_> = all.iter()
        // The name becomes part of a path.
        .filter(|(folder, _)| !folder.is_empty() && !folder.contains(['/', '\\', ':']) && *folder != ".." && *folder != ".")
        .map(|(folder, p)| {
            let name = [&p["name"], &p["gaia_given_name"]].into_iter().filter_map(Value::as_str).map(str::trim).find(|n| !n.is_empty());
            (folder.clone(), name.unwrap_or(folder).to_owned())
        }).collect();
    list.sort_by_key(|(folder, _)| (folder != "Default", folder.len(), folder.clone()));
    list
}

/// The file "Bookmarks" of a browser of the Chromium family.
pub fn chromium_bookmarks(file: &str) -> Vec<Mark> {
    fn walk(node: &Value, folder: &mut Vec<String>, found: &mut Vec<Mark>) {
        for child in node["children"].as_array().into_iter().flatten() {
            let name = child["name"].as_str().unwrap_or_default().trim();
            if child["type"] == "folder" {
                folder.push(name.to_owned());
                walk(child, folder, found);
                folder.pop();
            } else if let Some(url) = child["url"].as_str().filter(|u| is_web(u)) {
                let at = child["date_added"].as_str().and_then(|t| t.parse().ok()).map_or(0, since_1601);
                found.push(Mark { page: PageEntry { url: url.into(), title: if name.is_empty() { url } else { name }.into(), at, ..Default::default() }, folder: folder.clone() });
            }
        }
    }
    let Ok(all) = serde_json::from_str::<Value>(file) else { return Vec::new() };
    let mut found = Vec::new();
    for root in ["bookmark_bar", "other", "synced"] {
        walk(&all["roots"][root], &mut Vec::new(), &mut found);
    }
    found
}

/// The file with bookmarks that every browser can write.
pub fn html_bookmarks(file: &str) -> Vec<Mark> {
    let plain = |text: &str| text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").trim().to_owned();
    let (mut found, mut folder, mut next) = (Vec::new(), Vec::new(), None::<String>);
    let mut rest = file;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let Some(end) = rest.find('>') else { break };
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        let name = tag.split_ascii_whitespace().next().unwrap_or_default().to_ascii_lowercase();
        let text = || plain(after.split('<').next().unwrap_or_default());
        rest = after;
        match name.as_str() {
            "h3" => next = Some(text()),
            // The first list is the file itself and has no name.
            "dl" => folder.push(next.take()),
            "/dl" => { folder.pop(); }
            "a" => {
                let value = |key: &str| {
                    let at = tag.to_ascii_lowercase().find(&format!("{key}=\""))? + key.len() + 2;
                    tag.get(at..)?.split('"').next().map(plain)
                };
                if let Some(url) = value("href").filter(|u| is_web(u)) {
                    let title = Some(text()).filter(|t| !t.is_empty()).unwrap_or_else(|| url.clone());
                    let at = value("add_date").and_then(|t| t.parse().ok()).unwrap_or(0);
                    found.push(Mark { page: PageEntry { url, title, at, ..Default::default() }, folder: folder.iter().flatten().cloned().collect() });
                }
            }
            _ => {}
        }
    }
    found
}

/// Reads what Chromium packs into its files, piece by piece.
struct Pack<'a>(&'a [u8]);

impl Pack<'_> {
    fn take(&mut self, count: usize) -> Option<&[u8]> {
        // Every piece fills up to four bytes.
        let whole = count.checked_next_multiple_of(4)?;
        let piece = self.0.get(..count)?;
        self.0 = self.0.get(whole..).unwrap_or_default();
        Some(piece)
    }

    fn int(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn long(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn text(&mut self) -> Option<String> {
        let count = usize::try_from(self.int()?).ok()?;
        Some(String::from_utf8_lossy(self.take(count)?).into_owned())
    }

    fn wide(&mut self) -> Option<String> {
        let count = usize::try_from(self.int()?).ok()?.checked_mul(2)?;
        let units: Vec<u16> = self.take(count)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(String::from_utf16_lossy(&units))
    }
}

/// Chromium's colours in its order, as the nearest ones of Dust.
const COLORS: [&str; 9] = ["grey", "blue", "red", "yellow", "green", "pink", "purple", "teal", "yellow"];

/// The open tabs of a browser of the Chromium family, from its newest file "Session_…". None if it is sealed or of another kind.
/// The file is a list of what happened, so it is played from the start.
pub fn chromium_tabs(file: &[u8]) -> Option<OpenTabs> {
    #[derive(Default)]
    struct Tab { window: i32, place: i32, now: i32, pages: BTreeMap<i32, (String, String)>, pinned: bool, group: Option<(u64, u64)> }
    if file.get(..4)? != b"SNSS" || !matches!(file.get(4..8)?, [1 | 3, 0, 0, 0]) {
        return None;
    }
    let (mut tabs, mut groups) = (BTreeMap::<i32, Tab>::new(), BTreeMap::<(u64, u64), (String, String)>::new());
    let mut rest = &file[8..];
    while let Some(size) = rest.get(..2).map(|s| usize::from(u16::from_le_bytes([s[0], s[1]]))).filter(|s| *s > 0) {
        // The browser may be writing the last one just now.
        let Some(body) = rest.get(2..2 + size) else { break };
        rest = &rest[2 + size..];
        let (what, mut p) = (body[0], Pack(&body[1..]));
        let _ = (|| {
            match what {
                0 => { let window = p.int()?; tabs.entry(p.int()?).or_default().window = window; }
                2 => { let tab = p.int()?; tabs.entry(tab).or_default().place = p.int()?; }
                5 => { let (tab, from) = (p.int()?, p.int()?); tabs.entry(tab).or_default().pages.retain(|i, _| *i < from); }
                6 => {
                    let _size = p.int()?;
                    let (tab, index) = (p.int()?, p.int()?);
                    let page = (p.text()?, p.wide().unwrap_or_default());
                    tabs.entry(tab).or_default().pages.insert(index, page);
                }
                7 => { let tab = p.int()?; tabs.entry(tab).or_default().now = p.int()?; }
                11 | 24 => {
                    let (tab, from) = (p.int()?, if what == 24 { p.int()? } else { 0 });
                    let count = p.int()?;
                    let t = tabs.entry(tab).or_default();
                    t.pages = std::mem::take(&mut t.pages).into_iter().filter(|(i, _)| *i < from || *i >= from.saturating_add(count))
                        .map(|(i, page)| (if i >= from { i - count } else { i }, page)).collect();
                    if t.now >= from.saturating_add(count) { t.now -= count } else if t.now >= from { t.now = (from - 1).max(0) }
                }
                12 => { let tab = p.int()?; tabs.entry(tab).or_default().pinned = p.0.first()? & 1 == 1; }
                16 => { tabs.remove(&p.int()?); }
                17 => { let window = p.int()?; tabs.retain(|_, t| t.window != window); }
                25 => {
                    let (tab, _) = (p.int()?, p.int()?);
                    let group = (p.long()?, p.long()?);
                    tabs.entry(tab).or_default().group = (p.0.first()? & 1 == 1).then_some(group);
                }
                27 => {
                    let _size = p.int()?;
                    let group = (p.long()?, p.long()?);
                    let name = p.wide()?;
                    groups.insert(group, (name, COLORS.get(p.int()? as usize).unwrap_or(&"blue").to_string()));
                }
                _ => {}
            }
            Some(())
        })();
    }
    let mut open: Vec<Tab> = tabs.into_values().collect();
    open.sort_by_key(|t| (t.window, t.place));
    let mut all = OpenTabs::default();
    let mut known: Vec<(u64, u64)> = Vec::new();
    for t in open {
        let page = t.pages.get(&t.now).or_else(|| t.pages.range(..t.now).next_back().map(|(_, p)| p)).or_else(|| t.pages.values().next());
        let Some((url, title)) = page.filter(|(url, _)| is_web(url)) else { continue };
        let group = t.group.map(|g| known.iter().position(|k| *k == g).unwrap_or_else(|| {
            known.push(g);
            all.groups.push(groups.get(&g).cloned().unwrap_or_else(|| (String::new(), "blue".into())));
            known.len() - 1
        }));
        all.tabs.push(OpenTab { url: url.clone(), title: title.clone(), pinned: t.pinned, group });
    }
    Some(all)
}

/// The profiles in Firefox's file "profiles.ini": name, folder, and whether the folder is beside that file.
pub fn firefox_profiles(ini: &str) -> Vec<(String, String, bool)> {
    let mut found = Vec::new();
    for part in ini.split("\n[").filter(|p| p.trim_start_matches('[').starts_with("Profile")) {
        let value = |key: &str| part.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=').map(str::to_owned));
        if let Some(path) = value("Path") {
            found.push((value("Name").unwrap_or_else(|| path.clone()), path, value("IsRelative").as_deref() != Some("0")));
        }
    }
    found
}

/// No list of open tabs is larger than this once it is unpacked.
const UNPACKED: usize = 256 << 20;

/// Unpacks one of Firefox's files that end in "lz4".
pub fn unpack_mozilla(file: &[u8]) -> Option<Vec<u8>> {
    let packed = file.strip_prefix(b"mozLz40\0")?;
    let size = u32::from_le_bytes(packed.get(..4)?.try_into().ok()?) as usize;
    if size > UNPACKED {
        return None;
    }
    let mut from = packed[4..].iter().copied();
    let mut out: Vec<u8> = Vec::with_capacity(size.min(16 << 20));
    let long = |from: &mut dyn Iterator<Item = u8>, short: u8| {
        let mut count = usize::from(short);
        if short == 15 {
            loop {
                let more = from.next()?;
                count += usize::from(more);
                if more != 255 { break }
            }
        }
        Some(count)
    };
    while let Some(token) = from.next() {
        let plain = long(&mut from, token >> 4)?;
        let before = out.len();
        out.extend(from.by_ref().take(plain));
        if out.len() != before + plain || out.len() > size {
            return None;
        }
        // The last piece has nothing to repeat.
        let Some(low) = from.next() else { break };
        let back = usize::from(u16::from_le_bytes([low, from.next()?]));
        let count = long(&mut from, token & 15)? + 4;
        let start = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + count > size {
            return None;
        }
        for i in 0..count {
            out.push(out[start + i]);
        }
    }
    (out.len() == size).then_some(out)
}

/// The open tabs in Firefox's unpacked session file.
pub fn firefox_tabs(session: &[u8]) -> OpenTabs {
    let mut all = OpenTabs::default();
    let Ok(session) = serde_json::from_slice::<Value>(session) else { return all };
    for window in session["windows"].as_array().into_iter().flatten() {
        let mut known = Vec::new();
        for g in window["groups"].as_array().into_iter().flatten() {
            let color = match g["color"].as_str() { Some("gray") => "grey", Some("cyan") => "teal", Some("orange") => "yellow", other => other.unwrap_or("blue") };
            known.push((g["id"].clone(), all.groups.len()));
            all.groups.push((g["name"].as_str().unwrap_or_default().into(), COLORS.iter().find(|c| **c == color).unwrap_or(&"blue").to_string()));
        }
        for tab in window["tabs"].as_array().into_iter().flatten() {
            let Some(pages) = tab["entries"].as_array().filter(|p| !p.is_empty()) else { continue };
            let now = (tab["index"].as_u64().unwrap_or(1) as usize).clamp(1, pages.len()) - 1;
            let Some(url) = pages[now]["url"].as_str().filter(|u| is_web(u)) else { continue };
            let group = known.iter().find(|(id, _)| !id.is_null() && *id == tab["groupId"]).map(|(_, at)| *at);
            all.tabs.push(OpenTab { url: url.into(), title: pages[now]["title"].as_str().unwrap_or(url).into(), pinned: tab["pinned"] == true, group });
        }
    }
    all
}

/// Whether a website is one of these, or a part of one.
pub fn is_left_out(url: &str, sites: &[String]) -> bool {
    let Some(host) = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)) else { return false };
    sites.iter().any(|s| host == *s || host.strip_suffix(s.as_str()).is_some_and(|rest| rest.ends_with('.')))
}

/// What somebody typed as websites to leave out, one after the other.
pub fn sites_in(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    text.split([',', ' ', '\n', '\t', ';', '،']).map(str::trim).filter(|s| !s.is_empty()).filter_map(|s| {
        let url = Url::parse(s).ok().filter(|u| u.host_str().is_some()).or_else(|| Url::parse(&format!("https://{s}")).ok())?;
        let host = url.host_str()?;
        Some(host.strip_prefix("www.").unwrap_or(host).to_owned())
    }).filter(|s| seen.insert(s.clone())).collect()
}

/// The entries that are not there yet, each only once. Bookmarks count as the same by their address, visits also by their time.
pub fn only_new<'a>(there: impl Iterator<Item = &'a PageEntry>, new: Vec<PageEntry>, times: bool) -> Vec<PageEntry> {
    let key = |p: &PageEntry| (p.url.clone(), if times { p.at } else { 0 });
    let mut seen: HashSet<_> = there.map(key).collect();
    new.into_iter().filter(|p| seen.insert(key(p))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, at: u64) -> PageEntry {
        PageEntry { url: url.into(), at, ..Default::default() }
    }

    #[test]
    fn profiles_come_with_their_names_and_only_real_folders() {
        let list = chromium_profiles(r#"{"profile":{"info_cache":{"Profile 12":{"name":"Work"},"Default":{"name":""},"Profile 3":{"name":"Home"},"..\\x":{"name":"bad"}}}}"#);
        assert_eq!(list, [("Default".into(), "Default".into()), ("Profile 3".into(), "Home".into()), ("Profile 12".into(), "Work".into())]);
        assert!(chromium_profiles("not a file").is_empty());
        let fox = firefox_profiles("[Install1]\nDefault=x\n\n[Profile1]\nName=second\nIsRelative=0\nPath=D:\\fox\n\n[Profile0]\r\nName=default\r\nIsRelative=1\r\nPath=Profiles/ab.default\r\n");
        assert_eq!(fox, [("second".into(), "D:\\fox".into(), false), ("default".into(), "Profiles/ab.default".into(), true)]);
    }

    #[test]
    fn bookmarks_keep_their_folders() {
        let marks = chromium_bookmarks(r#"{"roots":{"bookmark_bar":{"children":[{"type":"folder","name":"News","children":[{"type":"url","name":"A","url":"https://a.test/","date_added":"13253760000000000"}]},{"type":"url","name":"x","url":"javascript:1"}]},"other":{"children":[{"type":"url","name":"","url":"https://b.test/"}]}}}"#);
        assert_eq!(marks.len(), 2);
        assert_eq!((marks[0].folder.as_slice(), marks[0].page.at), (["News".to_owned()].as_slice(), 1_609_286_400));
        assert_eq!(marks[1].page.title, "https://b.test/");
        let marks = html_bookmarks("<!DOCTYPE NETSCAPE-Bookmark-file-1><H1>Bookmarks</H1><DL><p><DT><H3 ADD_DATE=\"1\">Food &amp; more</H3><DL><p><DT><A HREF=\"https://a.test/?a=1&amp;b=2\" ADD_DATE=\"77\">A</A></DL><p><DT><A HREF=\"https://b.test/\">B &lt;3</A></DL>");
        assert_eq!((marks[0].folder[0].as_str(), marks[0].page.url.as_str(), marks[0].page.at), ("Food & more", "https://a.test/?a=1&b=2", 77));
        assert_eq!((marks[1].folder.len(), marks[1].page.title.as_str()), (0, "B <3"));
    }

    fn command(id: u8, body: &[u8]) -> Vec<u8> {
        [&(body.len() as u16 + 1).to_le_bytes()[..], &[id], body].concat()
    }

    fn ints(list: &[i32]) -> Vec<u8> {
        list.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    fn filled(mut bytes: Vec<u8>) -> Vec<u8> {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    fn went(tab: i32, index: i32, url: &str, title: &str) -> Vec<u8> {
        let wide: Vec<u8> = title.encode_utf16().flat_map(u16::to_le_bytes).collect();
        command(6, &[ints(&[0, tab, index, url.len() as i32]), filled(url.into()), ints(&[title.encode_utf16().count() as i32]), filled(wide)].concat())
    }

    #[test]
    fn open_tabs_are_found_with_their_order_pins_and_groups() {
        let mut file = [&b"SNSS"[..], &ints(&[3])].concat();
        for part in [
            command(0, &ints(&[1, 10])), command(0, &ints(&[1, 11])), command(0, &ints(&[1, 12])), command(0, &ints(&[2, 13])),
            command(2, &ints(&[10, 1])), command(2, &ints(&[11, 0])), command(2, &ints(&[12, 2])),
            went(10, 0, "https://a.test/", "A"), went(10, 1, "https://b.test/x", "بي"), command(7, &ints(&[10, 1])),
            went(11, 0, "https://pin.test/", "Pin"), command(12, &ints(&[11, 1])),
            went(12, 0, "https://gone.test/", "Gone"), command(16, &ints(&[12, 0, 0, 0])),
            went(13, 0, "https://closed.test/", "Closed"), command(17, &ints(&[2, 0, 0, 0])),
            command(25, &ints(&[10, 0, 7, 0, 8, 0, 1, 0])),
            command(27, &[ints(&[0, 7, 0, 8, 0, 2]), "Ab".encode_utf16().flat_map(u16::to_le_bytes).collect(), ints(&[4])].concat()),
        ] {
            file.extend(part);
        }
        // Cut in the middle of what is being written.
        file.extend([200, 0, 6, 1]);
        let open = chromium_tabs(&file).unwrap();
        assert_eq!(open.groups, [("Ab".to_owned(), "green".to_owned())]);
        assert_eq!(open.tabs, [
            OpenTab { url: "https://pin.test/".into(), title: "Pin".into(), pinned: true, group: None },
            OpenTab { url: "https://b.test/x".into(), title: "بي".into(), pinned: false, group: Some(0) },
        ]);
        file[4] = 5;
        assert_eq!(chromium_tabs(&file), None, "a sealed file is left alone");
    }

    #[test]
    fn the_packed_file_of_firefox_is_read_and_a_broken_one_is_not() {
        let text = br#"{"windows":[{"groups":[{"id":"g","name":"Trip","color":"gray"}],"tabs":[{"index":2,"groupId":"g","pinned":false,"entries":[{"url":"https://a.test/"},{"url":"https://b.test/","title":"B"}]},{"index":1,"entries":[{"url":"about:blank"}]}]}]}"#;
        let mut packed = [&b"mozLz40\0"[..], &(text.len() as u32).to_le_bytes(), &[0xf0]].concat();
        let mut left = text.len() - 15;
        while left >= 255 { packed.push(255); left -= 255; }
        packed.push(left as u8);
        packed.extend(text);
        let open = firefox_tabs(&unpack_mozilla(&packed).unwrap());
        assert_eq!((open.tabs.len(), open.tabs[0].url.as_str(), open.tabs[0].group, open.groups[0].1.as_str()), (1, "https://b.test/", Some(0), "grey"));
        // "abc" and then six more of the same.
        assert_eq!(unpack_mozilla(&[b"mozLz40\0", &9u32.to_le_bytes()[..], &[0x32, b'a', b'b', b'c', 3, 0]].concat()).unwrap(), b"abcabcabc");
        assert_eq!(unpack_mozilla(&[b"mozLz40\0", &9u32.to_le_bytes()[..], &[0x32, b'a', b'b', b'c', 9, 0]].concat()), None);
        assert_eq!(unpack_mozilla(&packed[..40]), None);
    }

    #[test]
    fn an_import_can_be_taken_out_and_leaves_the_rest() {
        use crate::stores::{FavoritesStore, HistoryStore};
        let dir = std::env::temp_dir().join(format!("dust-bring-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut favorites, mut history) = (FavoritesStore::open(&dir).unwrap(), HistoryStore::open(&dir).unwrap());
        favorites.toggle(page("https://own.test/", 1)).unwrap();
        history.add(page("https://own.test/", 50)).unwrap();
        let urls = favorites.bring(vec![page("https://own.test/", 9), page("https://a.test/", 9)]).unwrap();
        let marks = history.bring(vec![page("https://a.test/", 10), page("https://b.test/", 90), page("https://own.test/", 50)]).unwrap();
        assert_eq!((urls.len(), marks.len()), (1, 2));
        assert_eq!(history.all().map(|p| p.at).collect::<Vec<_>>(), [90, 50, 10]);
        assert!(history.bring(vec![page("https://a.test/", 10)]).unwrap().is_empty(), "a second time brings nothing");
        Batches::add(&dir, Batch { at: 5, from: "x".into(), bookmarks: urls, visits: marks, ..Batch::default() }).unwrap();
        let batch = Batches::take(&dir, 5, "x").unwrap().unwrap();
        assert!(Batches::load(&dir).unwrap().0.is_empty());
        favorites.take_back(&batch.bookmarks).unwrap();
        history.take_back(&batch.visits).unwrap();
        assert_eq!((favorites.search("").len(), history.all().count()), (1, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_tabs_become_groups() {
        let tab = |url: &str, group| OpenTab { url: url.into(), group, ..OpenTab::default() };
        let open = OpenTabs { tabs: vec![tab("https://a.test/", None), tab("https://b.test/", Some(0)), tab("https://a.test/", None)], groups: vec![("Trip".into(), "red".into()), ("Empty".into(), "red".into())] };
        let groups = open.into_groups("Tabs from X");
        assert_eq!(groups.iter().map(|(n, _, t)| (n.as_str(), t.len())).collect::<Vec<_>>(), [("Trip", 1), ("Tabs from X", 1)]);
    }

    #[test]
    fn nothing_comes_twice_and_what_was_left_out_stays_out() {
        let there = [page("https://a.test/", 5)];
        let new = vec![page("https://a.test/", 6), page("https://b.test/", 1), page("https://b.test/", 2)];
        assert_eq!(only_new(there.iter(), new.clone(), false).len(), 1);
        assert_eq!(only_new(there.iter(), new, true).len(), 3);
        let out = sites_in("https://www.bank.test/login, shop.test");
        assert_eq!(out, ["bank.test", "shop.test"]);
        assert!(is_left_out("https://my.bank.test/x", &out) && !is_left_out("https://notbank.test/", &out));
    }
}
