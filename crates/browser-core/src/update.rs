//! Which release is newer, and whether this computer should get it. What a release says about itself is signed; see `crates/browser/src/update.rs`.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Number(u64),
    Word(String),
}

/// As in "1.4.0" or "1.4.0-beta.2". A beta comes before the version it leads to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    numbers: [u64; 3],
    finished: bool,
    pieces: Vec<Piece>,
}

impl Version {
    pub fn read(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let (numbers, rest) = text.split_once('-').map_or((text, None), |(n, r)| (n, Some(r)));
        let number = |t: &str| t.parse::<u64>().ok().filter(|_| t.bytes().all(|b| b.is_ascii_digit()));
        let numbers: Vec<u64> = numbers.split('.').map(number).collect::<Option<_>>()?;
        let pieces: Vec<Piece> = rest.map(|r| r.split('.').map(|p| {
            let fine = !p.is_empty() && p.len() < 40 && p.bytes().all(|b| b.is_ascii_alphanumeric());
            fine.then(|| number(p).map_or_else(|| Piece::Word(p.to_ascii_lowercase()), Piece::Number))
        }).collect::<Option<_>>()).unwrap_or(Some(Vec::new()))?;
        Some(Self { numbers: numbers.try_into().ok()?, finished: pieces.is_empty(), pieces })
    }

    /// The calmest channel that gets it.
    pub fn channel(&self) -> Channel {
        match self.pieces.first() {
            None => Channel::Stable,
            Some(Piece::Word(w)) if w == "beta" => Channel::Beta,
            Some(_) => Channel::Nightly,
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.numbers[0], self.numbers[1], self.numbers[2])?;
        for (at, piece) in self.pieces.iter().enumerate() {
            f.write_str(if at == 0 { "-" } else { "." })?;
            match piece {
                Piece::Number(n) => write!(f, "{n}")?,
                Piece::Word(w) => f.write_str(w)?,
            }
        }
        Ok(())
    }
}

/// How early someone wants what is new. Each channel also gets what the calmer ones get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    Stable,
    Beta,
    Nightly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// Loads it, and puts it in place when Dust closes.
    #[default]
    Auto,
    /// Says that there is one. The person decides.
    Tell,
    Off,
}

/// While Dust is open it looks this often, in seconds.
const AGAIN: u64 = 2 * 3600;
/// A Dust that was just opened looks at once, unless somebody did a moment ago.
const AFTER_OPENING: u64 = 10 * 60;
/// The computer may have been without a network, so a look that reached nobody is soon done again.
const AFTER_FAILING: u64 = 10 * 60;

/// Whether it is time to look by itself. A look counts only when it reached somebody. A clock that was set back must not stop this for days.
pub fn is_due(now: u64, checked_at: u64, looked_since_opening: bool, failed_at: Option<u64>) -> bool {
    let (from, wait) = failed_at.map_or((checked_at, if looked_since_opening { AGAIN } else { AFTER_OPENING }), |at| (at, AFTER_FAILING));
    now.checked_sub(from).is_none_or(|passed| passed >= wait)
}

/// What all profiles know about updates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    pub how: How,
    pub channel: Channel,
    /// In seconds since 1970.
    pub checked_at: u64,
    /// Versions that did not work here, or that the person went back from. They are never offered by themselves again.
    pub refused: Vec<String>,
    /// The version whose installer was checked and waits in the folder.
    pub ready: Option<String>,
    /// The version that Dust tried to put in while opening. It does so once, so a version that never arrives cannot keep Dust closed.
    pub begun: Option<String>,
    /// The version whose page of news was opened last, or that was the first one here.
    pub seen: Option<String>,
    /// Whether a finished update is counted on the website. Only that, without who or where.
    pub count: bool,
    /// Whether nothing is told about problems in Dust itself.
    pub quiet: bool,
    /// Whether the person was told that a report had been sent.
    pub told: bool,
}

/// One file of a release.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub arch: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// What a release says about itself. Its maker signed exactly these bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub files: Vec<Part>,
}

impl Manifest {
    /// Only for a version that is newer than the one that runs: an old release has a good signature too.
    pub fn read(bytes: &[u8], now: &Version, channel: Channel) -> Option<(Self, Version)> {
        let own: Self = serde_json::from_slice(bytes).ok()?;
        let version = Version::read(&own.version)?;
        (version > *now && version.channel() <= channel).then_some((own, version))
    }

    pub fn part(&self, arch: &str) -> Option<&Part> {
        self.files.iter().find(|f| f.arch == arch).filter(|f| {
            let plain = f.name.len() < 100 && f.name.ends_with(".exe") && f.name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
            plain && f.sha256.len() == 64 && f.size > 0
        })
    }
}

/// A release as GitHub lists it.
#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Where the parts of the release to look at are.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub version: Version,
    files: Vec<(String, String)>,
}

impl Found {
    pub fn address(&self, name: &str) -> Option<&str> {
        self.files.iter().find(|(n, _)| n == name).map(|(_, a)| a.as_str())
    }
}

pub const MANIFEST: &str = "dust-update.json";
pub const SIGNATURE: &str = "dust-update.sig";

/// The newest release of this channel, and whether there is any release at all. None if the answer makes no sense.
pub fn choose(list: &[u8], channel: Channel, now: &Version, refused: &[String]) -> Option<(Option<Found>, bool)> {
    let list: Vec<Listed> = serde_json::from_slice(list).ok()?;
    let mut any = false;
    let mut best: Option<Found> = None;
    for one in list.into_iter().filter(|r| !r.draft) {
        let Some(version) = Version::read(&one.tag_name) else { continue };
        let files: Vec<_> = one.assets.into_iter().map(|a| (a.name, a.browser_download_url)).collect();
        if ![MANIFEST, SIGNATURE].iter().all(|n| files.iter().any(|(f, _)| f == n)) {
            continue;
        }
        any = true;
        let wanted = version > *now && version.channel() <= channel && !refused.contains(&version.to_string());
        if wanted && best.as_ref().is_none_or(|b| version > b.version) {
            best = Some(Found { version, files });
        }
    }
    Some((best, any))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::read(text).unwrap()
    }

    #[test]
    fn dust_looks_soon_after_opening_and_again_after_a_failure() {
        let now = 1_800_000_000;
        assert!(is_due(now, 0, false, None));
        assert!(is_due(now, now - 3600, false, None), "it was just opened");
        assert!(!is_due(now, now - 60, false, None), "another profile looked a minute ago");
        assert!(!is_due(now, now - 3600, true, None));
        assert!(is_due(now, now - 2 * 3600, true, None));
        assert!(!is_due(now, 0, true, Some(now - 60)), "not every minute without a network");
        assert!(is_due(now, now - 3600, true, Some(now - 600)));
        assert!(is_due(now, now + 90_000, true, None), "the clock was set back");
    }

    #[test]
    fn versions_follow_each_other() {
        let order = ["0.9.0", "0.10.0-beta.2", "0.10.0-beta.11", "0.10.0-nightly.20261226", "0.10.0", "1.0.0"];
        assert!(order.windows(2).all(|w| v(w[0]) < v(w[1])));
        assert!(order.iter().all(|t| v(&format!("v{t}")).to_string() == *t));
        for bad in ["", "1.0", "1.0.0.0", "1.0.x", "1.0.0-", "1.0.0-a b", "+1.0.0", "1.0.0-../x"] {
            assert_eq!(Version::read(bad), None, "{bad}");
        }
        assert_eq!([v("1.0.0").channel(), v("1.0.0-beta.1").channel(), v("1.0.0-rc.1").channel()], [Channel::Stable, Channel::Beta, Channel::Nightly]);
    }

    /// The Mac's installer is at GitHub too, beside the releases that this reads.
    #[test]
    fn a_release_for_the_mac_is_never_chosen() {
        let files = |names: &[&str]| names.iter().map(|n| format!(r#"{{"name":"{n}","browser_download_url":"https://x/{n}"}}"#)).collect::<Vec<_>>().join(",");
        let one = |tag: &str, names: &[&str]| format!(r#"{{"tag_name":"{tag}","draft":false,"assets":[{}]}}"#, files(names));
        let windows = one("v1.0.0", &["DustSetup-x64.exe", MANIFEST, SIGNATURE]);
        // As it is published, and with either of the two things wrong that keep it away.
        for mac in [one("mac-v2.0.0", &["Dust-mac.dmg"]), one("v2.0.0", &["Dust-mac.dmg"]), one("mac-v2.0.0", &["Dust-mac.dmg", MANIFEST, SIGNATURE])] {
            for channel in [Channel::Stable, Channel::Beta, Channel::Nightly] {
                let found = choose(format!("[{mac},{windows}]").as_bytes(), channel, &v("0.9.0"), &[]).unwrap().0.unwrap();
                assert_eq!(found.version, v("1.0.0"), "{mac}");
                assert_eq!(choose(format!("[{mac}]").as_bytes(), channel, &v("0.9.0"), &[]), Some((None, false)), "{mac}");
            }
        }
        let part = |name: &str| Manifest { version: "2.0.0".into(), notes: String::new(), files: vec![Part { arch: "x64".into(), name: name.into(), size: 1, sha256: "a".repeat(64) }] }.part("x64").is_some();
        assert_eq!([part("DustSetup-x64.exe"), part("Dust-mac.dmg")], [true, false]);
    }

    #[test]
    fn the_newest_release_of_the_channel_is_chosen() {
        let one = |tag: &str, draft: bool, whole: bool| {
            let files = if whole { r#"{"name":"dust-update.json","browser_download_url":"https://x/m"},{"name":"dust-update.sig","browser_download_url":"https://x/s"}"# } else { "" };
            format!(r#"{{"tag_name":"{tag}","draft":{draft},"assets":[{files}]}}"#)
        };
        let list = format!("[{}]", [one("v1.0.0", false, true), one("v1.1.0-beta.1", false, true), one("v1.1.0-nightly.5", false, true), one("v9.0.0", true, true), one("v8.0.0", false, false), one("words", false, true)].join(","));
        let get = |channel, now: &str, refused: &[&str]| choose(list.as_bytes(), channel, &v(now), &refused.iter().map(|r| r.to_string()).collect::<Vec<_>>()).unwrap().0.map(|f| f.version.to_string());
        assert_eq!(get(Channel::Stable, "0.9.0", &[]).as_deref(), Some("1.0.0"));
        assert_eq!(get(Channel::Beta, "0.9.0", &[]).as_deref(), Some("1.1.0-beta.1"));
        assert_eq!(get(Channel::Nightly, "0.9.0", &[]).as_deref(), Some("1.1.0-nightly.5"));
        assert_eq!(get(Channel::Stable, "1.0.0", &[]), None);
        assert_eq!(get(Channel::Stable, "0.9.0", &["1.0.0"]), None);
        assert_eq!(choose(b"[]", Channel::Stable, &v("1.0.0"), &[]), Some((None, false)));
        assert_eq!(choose(b"<html>", Channel::Stable, &v("1.0.0"), &[]), None);
    }

    #[test]
    fn an_older_release_or_a_strange_file_is_not_taken() {
        let text = |version: &str, name: &str| format!(r#"{{"version":"{version}","files":[{{"arch":"x64","name":"{name}","size":5,"sha256":"{}"}}]}}"#, "a".repeat(64));
        let read = |t: &str| Manifest::read(t.as_bytes(), &v("1.0.0"), Channel::Stable);
        assert!(read(&text("1.0.1", "DustSetup-x64.exe")).unwrap().0.part("x64").is_some());
        assert!(read(&text("1.0.1", "DustSetup-x64.exe")).unwrap().0.part("arm64").is_none());
        for name in ["..\\\\evil.exe", "a/b.exe", "a.bat"] {
            assert!(read(&text("1.0.1", name)).unwrap().0.part("x64").is_none(), "{name}");
        }
        assert!(read(&text("1.0.0", "a.exe")).is_none());
        assert!(read(&text("1.1.0-beta.1", "a.exe")).is_none());
    }
}
