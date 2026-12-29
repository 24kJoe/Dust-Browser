//! Fetches the public lists of advertisers, trackers and betting sites, and keeps them ready for all profiles.
//! Nothing is sent but the lists' own addresses, so nobody learns which pages were opened.

use crate::{events::{Distant, tell_from_afar}, store::test_store, web::{Place, Web}};
use browser_core::{Url, shield::Shield};
use std::{fs, path::{Path, PathBuf}, sync::Arc, time::Duration};

const LISTS: [&str; 6] = [
    "https://easylist.to/easylist/easylist.txt",
    "https://easylist-downloads.adblockplus.org/liste_ar.txt",
    "https://ublockorigin.github.io/uAssets/filters/filters.min.txt",
    "https://ublockorigin.github.io/uAssets/filters/quick-fixes.min.txt",
    "https://ublockorigin.github.io/uAssets/filters/badware.min.txt",
    "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt",
];
const TRACKERS: [&str; 2] = ["https://easylist.to/easylist/easyprivacy.txt", "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt"];
const BETTING: &str = "https://raw.githubusercontent.com/StevenBlack/hosts/master/alternates/gambling-only/hosts";
const LARGEST: usize = 12_000_000;
/// YouTube changes often, and the lists follow within a day.
const FRESH: Duration = Duration::from_secs(24 * 3600);
/// Goes up when Dust reads the lists in another way, so that an older file is made anew.
const FORM: &str = "shield-5.bin";

fn age(file: &Path) -> Option<Duration> {
    fs::metadata(file).ok()?.modified().ok()?.elapsed().ok()
}

fn load(web: &Web, address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let answer = match test_store() {
        // Tests have a list of their own.
        Some(own) => web.get(&Place { host: "127.0.0.1", port: own.port()?, secure: false }, &format!("/list{}", url.path()), LARGEST),
        None => web.get(&Place { host: url.host_str()?, port: 443, secure: true }, url.path(), LARGEST),
    };
    String::from_utf8(answer.ok()?).ok()
}

/// Brings back what was made last time at once, and makes it anew when it is old or when asked to.
pub fn prepare(root: &Path, window: isize, anew: bool) {
    let (folder, own) = (root.join("Shield"), std::process::id());
    std::thread::spawn(move || {
        let file: PathBuf = folder.join(FORM);
        let old = fs::read(&file).ok().and_then(|bytes| Shield::from_bytes(&bytes));
        let had = old.is_some();
        if let Some(shield) = old.filter(|_| !anew) {
            tell_from_afar(window, Distant::Shield { shield: Some(Arc::new(shield)), at: made(&file) });
        }
        if had && !anew && age(&file).is_some_and(|a| a < FRESH) {
            return;
        }
        let fresh = Web::new(20_000).ok().and_then(|web| {
            let lists: Vec<Option<String>> = LISTS.iter().map(|l| load(&web, l)).collect();
            // The first one is what matters most. Without it an older shield is better.
            lists[0].as_ref()?;
            let trackers: Vec<String> = TRACKERS.iter().filter_map(|l| load(&web, l)).collect();
            let betting = load(&web, BETTING).unwrap_or_default();
            Some(Shield::build_with(&lists.into_iter().flatten().collect::<Vec<_>>(), &trackers, &betting))
        });
        let Some(shield) = fresh else {
            return tell_from_afar(window, Distant::Shield { shield: None, at: made(&file) });
        };
        // Another profile may be writing it too, so each has its own name until it is whole.
        let part = folder.join(format!("{own}.tmp"));
        // Only the newest form is of use.
        for old in ["shield-2.bin", "shield-3.bin", "shield-4.bin"] {
            let _ = fs::remove_file(folder.join(old));
        }
        let _ = fs::create_dir_all(&folder).and_then(|()| fs::write(&part, shield.to_bytes())).and_then(|()| fs::rename(&part, &file));
        tell_from_afar(window, Distant::Shield { shield: Some(Arc::new(shield)), at: made(&file) });
    });
}

/// When it was made, in seconds since 1970.
fn made(file: &Path) -> Option<u64> {
    Some(fs::metadata(file).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
}
