//! What sites keep: for as long as the program runs, or longer if there is a profile.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use dust_net::profile;

type Entries = Vec<(String, String)>;

#[derive(Default)]
struct Site {
    entries: Entries,
    /// Not written down yet.
    changed: bool,
}

/// The local storage of all sites that were asked for, by their origins.
static LOCAL: Mutex<Option<HashMap<String, Site>>> = Mutex::new(None);
/// Sites may only be written down one after the other.
static SAVING: Mutex<()> = Mutex::new(());

const ENDING: &str = ".site";
const PAUSE: Duration = Duration::from_secs(2);

/// The name of the file for a site. Two sites with the same name would only push each other out,
/// since each file says whose it is.
fn file(origin: &str) -> String {
    let mut hasher = Name(0xcbf2_9ce4_8422_2325);
    origin.hash(&mut hasher);
    format!("{:016x}{ENDING}", hasher.finish())
}

/// The hasher of the standard library may give other numbers in the next version.
struct Name(u64);

impl Hasher for Name {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Only real sites have something that lasts; anyone can make a file or a `data:` address.
fn lasts(origin: &str) -> bool {
    origin.starts_with("https://") || origin.starts_with("http://")
}

fn read(origin: &str) -> Entries {
    if !lasts(origin) {
        return Entries::new();
    }
    let Some(texts) = profile::read_kept(&file(origin)) else { return Entries::new() };
    match texts.split_first() {
        Some((name, rest)) if name == origin => rest.as_chunks::<2>().0.iter().map(|[k, v]| (k.clone(), v.clone())).collect(),
        _ => Entries::new(),
    }
}

/// Does something with the local storage of a site.
pub(crate) fn local<T>(origin: &str, f: impl FnOnce(&mut Entries) -> T) -> T {
    let mut all = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    let site = all.get_or_insert_default().entry(origin.into()).or_insert_with(|| Site { entries: read(origin), changed: false });
    f(&mut site.entries)
}

/// To be called after a change.
pub(crate) fn changed(origin: &str) {
    if let Some(site) = LOCAL.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|all| all.get_mut(origin)) {
        site.changed = lasts(origin);
    }
}

/// Keeps cookies and what sites store in a folder, so that people stay signed in when the program
/// starts again. Without this, all is forgotten when the program ends. To be called once, before
/// the first view is made.
///
/// The files are encrypted for the Windows account of the person. Only one program at a time can
/// use a folder; for others, this gives an error, and they work without.
pub fn open_profile(folder: &Path) -> io::Result<()> {
    profile::open_profile(folder.to_path_buf())?;
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(PAUSE);
            let _ = save_profile();
        }
    });
    Ok(())
}

/// Writes down what has changed. This happens by itself every few seconds, and when a view is
/// dropped.
pub fn save_profile() -> io::Result<()> {
    if !profile::has_profile() {
        return Ok(());
    }
    let _saving = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    let sites: Vec<(String, Entries)> = {
        let mut all = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
        let sites = all.iter_mut().flatten();
        sites.filter_map(|(origin, s)| std::mem::take(&mut s.changed).then(|| (origin.clone(), s.entries.clone()))).collect()
    };
    let mut result = profile::keep_cookies();
    for (origin, entries) in sites {
        if entries.is_empty() {
            profile::forget(&file(&origin));
            continue;
        }
        let texts = std::iter::once(origin.as_str()).chain(entries.iter().flat_map(|(k, v)| [k.as_str(), v.as_str()]));
        if let Err(e) = profile::keep(&file(&origin), &profile::join(texts)) {
            // It is tried again the next time.
            changed(&origin);
            result = Err(e);
        }
    }
    result
}

/// Forgets all cookies, everything that sites have stored and all kept files, also in the profile.
pub fn clear_profile() -> io::Result<()> {
    {
        let _saving = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        profile::clear_cookies();
        dust_net::clear_cache();
        LOCAL.lock().unwrap_or_else(|e| e.into_inner()).take();
        profile::kept().iter().filter(|name| name.ends_with(ENDING)).for_each(|name| profile::forget(name));
    }
    save_profile()
}
