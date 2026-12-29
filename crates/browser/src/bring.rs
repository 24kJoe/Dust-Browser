//! Finds the other browsers on this computer and reads what they keep. Their files are only read, or copied and then read.
//! Passwords and cookies are sealed for the browser they belong to, so Dust does not touch them.

use browser_core::{bring::{self, BROWSERS, Family, Mark, OpenTabs}, migration::{self, Address, Preferences}, stores::PageEntry};
use std::{ffi::{CStr, CString, c_char, c_int, c_void}, fs, io, path::{Path, PathBuf}, ptr::null_mut};

/// One profile of another browser.
#[derive(Debug, Clone)]
pub struct Source {
    pub browser: &'static str,
    pub profile: String,
    pub bookmarks: usize,
    pub visits: usize,
    pub tabs: usize,
    /// A vault exists; only the browser's explicit CSV export is imported.
    pub passwords: bool,
    pub settings: usize,
    pub addresses: usize,
    pub extensions: usize,
    /// The browser is open and lets nobody read its list of open tabs meanwhile.
    pub held: bool,
    folder: PathBuf,
    family: Option<Family>,
}

/// What one profile holds.
#[derive(Debug, Default)]
pub struct Load {
    pub bookmarks: Vec<Mark>,
    pub visits: Vec<PageEntry>,
    pub open: OpenTabs,
    pub held: bool,
    pub preferences: Preferences,
    pub addresses: Vec<Address>,
    pub extensions: Vec<ExtensionSource>,
    pub ready_extensions: Vec<crate::extensions::PreparedImport>,
    pub warnings: Vec<String>,
}

#[derive(Debug)]
pub struct ExtensionSource { pub id: String, pub path: PathBuf }

impl Load {
    /// Package copying happens on the import worker, never on the window thread.
    pub fn prepare_extensions(&mut self, spare: &Path) {
        for extension in std::mem::take(&mut self.extensions) {
            match crate::extensions::prepare_import(spare, &extension.id, &extension.path) {
                Ok(ready) => self.ready_extensions.push(ready),
                Err(_) => self.warnings.push("An extension was skipped because its package is unreadable or incompatible.".into()),
            }
        }
    }
}

fn text_file(path: &Path) -> String {
    use std::io::Read;
    let mut bytes = Vec::new();
    if fs::File::open(path).and_then(|f| f.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes)).is_err() || bytes.len() > 16 * 1024 * 1024 { return String::new() }
    String::from_utf8(bytes).unwrap_or_default()
}

fn chromium_extensions(folder: &Path) -> Vec<ExtensionSource> {
    let root = folder.join("Extensions");
    let Ok(base) = root.canonicalize() else { return Vec::new() };
    let mut all = Vec::new();
    for entry in fs::read_dir(&root).into_iter().flatten().flatten().take(200) {
        let id = entry.file_name().to_string_lossy().into_owned();
        if id.len() != 32 || !id.bytes().all(|c| (b'a'..=b'p').contains(&c)) { continue }
        let mut versions: Vec<_> = fs::read_dir(entry.path()).into_iter().flatten().flatten().filter_map(|v| {
            let path = v.path().canonicalize().ok()?;
            (path.starts_with(&base) && path.join("manifest.json").is_file()).then(|| {
                let version = v.file_name().to_string_lossy().split(['.', '_']).map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
                (version, path)
            })
        }).collect();
        versions.sort_by(|a,b| a.0.cmp(&b.0));
        if let Some((_, path)) = versions.pop() { all.push(ExtensionSource { id: format!("chromium:{id}"), path }); }
        if all.len() == 100 { break }
    }
    all
}

fn firefox_extensions(folder: &Path) -> Vec<ExtensionSource> {
    let Ok(base) = folder.canonicalize() else { return Vec::new() };
    let data: serde_json::Value = serde_json::from_str(&text_file(&folder.join("extensions.json"))).unwrap_or_default();
    data["addons"].as_array().into_iter().flatten().filter(|a| a["type"] == "extension" && a["isSystem"] != true && a["isBuiltin"] != true).take(100).filter_map(|a| {
        let id = a["id"].as_str().filter(|s| !s.is_empty() && s.len() <= 150)?;
        let path = PathBuf::from(a["path"].as_str()?).canonicalize().ok()?;
        path.starts_with(base.join("extensions")).then(|| ExtensionSource { id: format!("firefox:{id}"), path })
    }).collect()
}

fn chromium_addresses(folder: &Path, spare: &Path) -> (Vec<Address>, bool) {
    let file = folder.join("Web Data");
    if !file.exists() { return (Vec::new(), true) }
    let tokens = with_copy(&file, spare, |db| {
        let tables = db.rows("SELECT name, '', 0 FROM sqlite_master WHERE type='table'")?;
        let has = |name| tables.iter().any(|t| t.0 == name);
        let mut rows = Vec::new();
        let mut supported = false;
        for table in ["address_type_tokens", "local_addresses_type_tokens", "contact_info_type_tokens"] {
            if has(table) {
                supported = true;
                rows.extend(db.rows(&format!("SELECT guid, value, type FROM {table} WHERE type IN (3,5,7,9,14,30,31,33,34,35,36,60,77,83) ORDER BY guid LIMIT 8000"))?);
            }
        }
        if has("autofill_profiles") {
            supported = true;
            for (field, kind) in [("company_name",60),("street_address",77),("city",33),("state",34),("zipcode",35),("country_code",36)] {
                rows.extend(db.rows(&format!("SELECT guid, {field}, {kind} FROM autofill_profiles LIMIT 500")).unwrap_or_default());
            }
            for (table, field, kind) in [("autofill_profile_names","full_name",7),("autofill_profile_emails","email",9),("autofill_profile_phones","number",14)] {
                if has(table) { rows.extend(db.rows(&format!("SELECT guid, {field}, {kind} FROM {table} LIMIT 500")).unwrap_or_default()); }
            }
        }
        supported.then_some(rows)
    });
    match tokens { Some(tokens) => (migration::chromium_addresses(tokens), true), None => (Vec::new(), false) }
}

fn homes(roaming: bool) -> Option<PathBuf> {
    // Tests have a home of their own, so that they never read the real ones.
    if crate::window::in_background() {
        return std::env::var_os("BROWSER_TEST_BROWSERS").map(PathBuf::from);
    }
    std::env::var_os(if roaming { "APPDATA" } else { "LOCALAPPDATA" }).map(PathBuf::from)
}

/// Every profile of every browser here that holds something. `spare` is a folder for copies, which are deleted again.
pub fn find(spare: &Path) -> Vec<Source> {
    let mut found = Vec::new();
    for (browser, roaming, path, family) in BROWSERS {
        let Some(root) = homes(roaming).map(|h| h.join(path)).filter(|p| p.is_dir()) else { continue };
        let profiles: Vec<(PathBuf, String)> = match family {
            Family::Firefox => bring::firefox_profiles(&fs::read_to_string(root.join("profiles.ini")).unwrap_or_default()).into_iter()
                .map(|(name, path, beside)| (if beside { root.join(path) } else { path.into() }, name)).collect(),
            _ => {
                let known = bring::chromium_profiles(&fs::read_to_string(root.join("Local State")).unwrap_or_default());
                let mut list: Vec<_> = known.into_iter().map(|(folder, name)| (root.join(folder), name)).filter(|(p, _)| p.is_dir()).collect();
                if family == Family::Opera && root.join("Bookmarks").is_file() && list.is_empty() {
                    list.push((root.clone(), browser.to_owned()));
                }
                list
            }
        };
        for (folder, profile) in profiles {
            let passwords = folder.join(if family == Family::Firefox { "logins.json" } else { "Login Data" }).is_file();
            let mut source = Source { browser, profile, bookmarks: 0, visits: 0, tabs: 0, passwords, settings: 0, addresses: 0, extensions: 0, held: false, folder, family: Some(family) };
            let load = source.read(spare);
            (source.bookmarks, source.visits, source.tabs) = (load.bookmarks.len(), load.visits.len(), load.open.tabs.len());
            source.held = load.held;
            (source.settings, source.addresses, source.extensions) = (load.preferences.count(), load.addresses.len(), load.extensions.len());
            if source.bookmarks + source.visits + source.tabs + source.settings + source.addresses + source.extensions > 0 || source.passwords || source.held {
                found.push(source);
            }
        }
    }
    found
}

/// As many visits as Dust itself remembers.
const VISITS: usize = 10_000;

impl Source {
    /// The same profile has the same one every time.
    pub fn key(&self) -> String {
        self.folder.to_string_lossy().into_owned()
    }

    pub fn read(&self, spare: &Path) -> Load {
        if self.family == Some(Family::Firefox) { self.read_firefox(spare) } else { self.read_chromium(spare) }
    }

    fn read_chromium(&self, spare: &Path) -> Load {
        let bookmarks = bring::chromium_bookmarks(&fs::read_to_string(self.folder.join("Bookmarks")).unwrap_or_default());
        let visits: Vec<PageEntry> = with_copy(&self.folder.join("History"), spare, |db| {
            // Pages inside frames and the steps between two pages are not visits of a person.
            db.rows(&format!("SELECT u.url, u.title, v.visit_time FROM visits v JOIN urls u ON u.id = v.url WHERE u.hidden = 0 AND (v.transition & 255) NOT IN (3, 4) AND (v.transition & 536870912) != 0 ORDER BY v.visit_time DESC LIMIT {VISITS}"))
        }).unwrap_or_default().into_iter().map(|(url, title, at)| PageEntry { url, title, at: bring::since_1601(at), ..Default::default() }).filter(|p| bring::is_web(&p.url)).collect();
        // The newest is the one in use, unless the browser has just started and has nothing in it yet.
        let mut files: Vec<_> = fs::read_dir(self.folder.join("Sessions")).into_iter().flatten().flatten().map(|f| f.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Session_"))).collect();
        files.sort();
        // An older file would show tabs that were closed long ago.
        let held = files.last().is_some_and(|p| fs::read(p).is_err_and(|e| e.kind() != io::ErrorKind::NotFound));
        let mut open = files.iter().rev().filter(|_| !held).filter_map(|p| bring::chromium_tabs(&fs::read(p).ok()?)).find(|o| !o.tabs.is_empty()).unwrap_or_default();
        // The file often says where a tab is before the page has told its name.
        for tab in open.tabs.iter_mut().filter(|t| t.title.is_empty()) {
            tab.title = visits.iter().find(|p| p.url == tab.url).map(|p| p.title.clone()).unwrap_or_default();
        }
        let (addresses, readable) = chromium_addresses(&self.folder, spare);
        Load { bookmarks, visits, open, held, addresses, preferences: migration::chromium_preferences(&text_file(&self.folder.join("Preferences"))), extensions: chromium_extensions(&self.folder), warnings: if readable { Vec::new() } else { vec!["Address data was skipped because its format is unsupported or the file could not be read.".into()] }, ..Default::default() }
    }

    fn read_firefox(&self, spare: &Path) -> Load {
        let (bookmarks, visits) = with_copy(&self.folder.join("places.sqlite"), spare, |db| {
            // The folders above a bookmark, outermost first. The roots have names nobody gave.
            let marks = db.rows("WITH RECURSIVE up(mark, folder, depth) AS (SELECT id, parent, 0 FROM moz_bookmarks WHERE type = 1 UNION ALL SELECT up.mark, b.parent, up.depth + 1 FROM up JOIN moz_bookmarks b ON b.id = up.folder WHERE up.depth < 30) \
                SELECT p.url, coalesce(m.title, p.title, p.url) || char(31) || coalesce((SELECT group_concat(title, char(31)) FROM (SELECT f.title AS title FROM up JOIN moz_bookmarks f ON f.id = up.folder WHERE up.mark = m.id AND f.parent > 1 ORDER BY up.depth DESC)), ''), m.dateAdded \
                FROM moz_bookmarks m JOIN moz_places p ON p.id = m.fk WHERE m.type = 1 AND NOT EXISTS (SELECT 1 FROM up JOIN moz_bookmarks f ON f.id = up.folder WHERE up.mark = m.id AND f.guid = 'tags________') ORDER BY m.parent, m.position")?;
            let visits = db.rows(&format!("SELECT p.url, coalesce(p.title, ''), v.visit_date FROM moz_historyvisits v JOIN moz_places p ON p.id = v.place_id WHERE p.hidden = 0 AND v.visit_type NOT IN (4, 7, 8) ORDER BY v.visit_date DESC LIMIT {VISITS}"))?;
            Some((marks, visits))
        }).unwrap_or_default();
        let seconds = |micros: i64| micros.max(0) as u64 / 1_000_000;
        let open = ["sessionstore.jsonlz4", "sessionstore-backups/recovery.jsonlz4", "sessionstore-backups/previous.jsonlz4"].iter()
            .filter_map(|f| bring::unpack_mozilla(&fs::read(self.folder.join(f)).ok()?)).map(|s| bring::firefox_tabs(&s)).find(|o| !o.tabs.is_empty()).unwrap_or_default();
        Load {
            bookmarks: bookmarks.into_iter().filter(|(url, ..)| bring::is_web(url)).map(|(url, words, at)| {
                let mut words = words.split('\u{1f}').map(str::to_owned);
                let title = words.next().unwrap_or_default();
                Mark { page: PageEntry { url, title, at: seconds(at), ..Default::default() }, folder: words.filter(|w| !w.is_empty()).collect() }
            }).collect(),
            visits: visits.into_iter().filter(|(url, ..)| bring::is_web(url)).map(|(url, title, at)| PageEntry { url, title, at: seconds(at), ..Default::default() }).collect(),
            open,
            held: false,
            preferences: migration::firefox_preferences(&text_file(&self.folder.join("prefs.js"))),
            addresses: migration::firefox_addresses(&text_file(&self.folder.join("autofill-profiles.json"))),
            extensions: firefox_extensions(&self.folder),
            ..Default::default()
        }
    }
}

type Row = (String, String, i64);

/// Copies a database with what belongs to it, reads the copy, and deletes it. The other browser may be using the real one.
fn with_copy<T>(file: &Path, spare: &Path, read: impl FnOnce(&Database) -> Option<T>) -> Option<T> {
    let folder = spare.join(format!("bring-{:x}", std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), file)));
    let result = (|| {
        fs::create_dir_all(&folder).ok()?;
        fs::copy(file, folder.join("copy")).ok()?;
        for more in ["-wal", "-journal"] {
            let mut name = file.as_os_str().to_owned();
            name.push(more);
            match fs::copy(name, folder.join(format!("copy{more}"))) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return None,
                _ => {}
            }
        }
        read(&Database::open(&folder.join("copy"))?)
    })();
    let _ = fs::remove_dir_all(&folder);
    result
}

/// Copies that stayed behind because Dust was ended in the middle.
pub fn tidy(spare: &Path) {
    for old in fs::read_dir(spare).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("bring-")) {
        let _ = fs::remove_dir_all(old.path());
    }
}

/// The database engine that is a part of Windows. It is looked for when something is brought in, so that Dust also starts where it is missing.
struct Engine {
    open: unsafe extern "system" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int,
    close: unsafe extern "system" fn(*mut c_void) -> c_int,
    prepare: unsafe extern "system" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int,
    step: unsafe extern "system" fn(*mut c_void) -> c_int,
    text: unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char,
    number: unsafe extern "system" fn(*mut c_void, c_int) -> i64,
    finish: unsafe extern "system" fn(*mut c_void) -> c_int,
}

fn engine() -> Option<&'static Engine> {
    use windows::{Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32}, core::{s, w}};
    static ENGINE: std::sync::OnceLock<Option<Engine>> = std::sync::OnceLock::new();
    ENGINE.get_or_init(|| unsafe {
        let library = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        // Each is what the headers of the engine say it is.
        Some(Engine {
            open: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int>(GetProcAddress(library, s!("sqlite3_open_v2"))?),
            close: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut c_void) -> c_int>(GetProcAddress(library, s!("sqlite3_close"))?),
            prepare: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int>(GetProcAddress(library, s!("sqlite3_prepare_v2"))?),
            step: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut c_void) -> c_int>(GetProcAddress(library, s!("sqlite3_step"))?),
            text: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char>(GetProcAddress(library, s!("sqlite3_column_text"))?),
            number: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut c_void, c_int) -> i64>(GetProcAddress(library, s!("sqlite3_column_int64"))?),
            finish: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(*mut c_void) -> c_int>(GetProcAddress(library, s!("sqlite3_finalize"))?),
        })
    }).as_ref()
}

struct Database(*mut c_void, &'static Engine);

impl Database {
    fn open(file: &Path) -> Option<Self> {
        let name = CString::new(file.to_str()?).ok()?;
        let mut db = Self(null_mut(), engine()?);
        // Read and write: what waits in the file beside it is put in first. It is only a copy.
        (unsafe { (db.1.open)(name.as_ptr(), &mut db.0, 2, null_mut()) } == 0).then_some(db)
    }

    /// Two texts and a number of every row.
    fn rows(&self, sql: &str) -> Option<Vec<Row>> {
        let sql = CString::new(sql).ok()?;
        let mut statement = null_mut();
        let mut rows = Vec::new();
        unsafe {
            if (self.1.prepare)(self.0, sql.as_ptr(), -1, &mut statement, null_mut()) != 0 {
                return None;
            }
            let text = |column| {
                let text = (self.1.text)(statement, column);
                if text.is_null() { String::new() } else { CStr::from_ptr(text).to_string_lossy().into_owned() }
            };
            while (self.1.step)(statement) == 100 {
                rows.push((text(0), text(1), (self.1.number)(statement, 2)));
            }
            (self.1.finish)(statement);
        }
        Some(rows)
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        unsafe { (self.1.close)(self.0) };
    }
}
