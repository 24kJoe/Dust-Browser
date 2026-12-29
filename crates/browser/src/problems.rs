//! Tells Dust's maker when Dust itself stops, freezes or is slow: what kind of problem, where in Dust's own code, and the versions of Dust, the
//! engine and Windows. Never an address, a title, a file, a name or a word that someone typed. Every report is a small file first, so that one
//! about a sudden end, or without a connection, is sent at a later start.

use crate::{events::{Distant, tell_from_afar}, store::test_store, update, web::{Place, Problem, Web}};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fmt::Write, path::{Path, PathBuf}, sync::{Mutex, OnceLock, atomic::{AtomicBool, AtomicU32, Ordering}}, time::{Duration, SystemTime, UNIX_EPOCH}};
use windows::Win32::{Foundation::HMODULE, System::{Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter}, LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW}, SystemInformation::GetPhysicallyInstalledSystemMemory, WindowsProgramming::QueryUnbiasedInterruptTime}};
use windows::core::PCWSTR;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    /// Dust ended by a mistake of its own.
    Stopped,
    /// It could not start.
    NoStart,
    /// The engine, the window's own page, or a website's page ended by itself.
    Engine,
    Window,
    Page,
    /// A step after which the whole window could not answer for a while.
    Froze,
    SlowStart,
    /// The same inside the window's own page, and a mistake there.
    SlowScreen,
    Script,
}

#[derive(Serialize, Deserialize)]
struct Report {
    kind: What,
    place: String,
    ms: u64,
    version: String,
    engine: String,
    windows: String,
    /// Of the whole computer, in steps: 4, 8, 16...
    memory: u32,
    channel: browser_core::update::Channel,
}

/// A report is kept only as long as it is worth something, and there are never many.
const MOST: usize = 20;
const SAME: u32 = 2;
const FREEZE: u64 = 1500;
const SLOW_START: u64 = 8000;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static ALLOWED: AtomicBool = AtomicBool::new(false);
static ENGINE: OnceLock<String> = OnceLock::new();
static TOLD: Mutex<Option<HashMap<(What, String), u32>>> = Mutex::new(None);
static NUMBER: AtomicU32 = AtomicU32::new(0);
/// Set while a question or a file dialog waits for the person, whose time is not Dust's.
static ASKED: AtomicBool = AtomicBool::new(false);

fn folder(root: &Path) -> PathBuf {
    root.join("problems")
}

/// Time without that in which the computer slept.
pub fn now() -> u64 {
    let mut at = 0;
    unsafe {
        let _ = QueryUnbiasedInterruptTime(&mut at);
    }
    at / 10_000
}

/// From here on, problems are noticed. Builds of developers tell nobody.
pub fn watch(root: &Path) {
    if cfg!(debug_assertions) && test_store().is_none() || ROOT.set(root.to_owned()).is_err() {
        return;
    }
    ALLOWED.store(!update::load(root).quiet, Ordering::Relaxed);
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map(|l| format!("{}:{}", short(l.file()), l.line())).unwrap_or_default();
        // Inside a call from Windows a second one follows, which only says that the first couldn't go on.
        if !place.starts_with("src/panicking.rs") && std::thread::current().name() != Some(crate::pdf::THREAD) {
            note(What::Stopped, &place, 0);
        }
        usual(info);
    }));
    unsafe {
        SetUnhandledExceptionFilter(Some(ended));
    }
}

pub fn allow(yes: bool) {
    ALLOWED.store(yes, Ordering::Relaxed);
    if !yes && let Some(root) = ROOT.get() {
        let _ = std::fs::remove_dir_all(folder(root));
    }
}

/// The engine's version is known only after it has started.
pub fn engine_is(version: &str) {
    let _ = ENGINE.set(version.to_owned());
}

pub fn asked() {
    ASKED.store(true, Ordering::Relaxed);
}

/// The last two steps of a path in the code. What comes before them is only where it was built.
fn short(file: &str) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

/// Windows is about to end Dust, for example because of a mistake in a library.
unsafe extern "system" fn ended(what: *const EXCEPTION_POINTERS) -> i32 {
    if let Some(record) = unsafe { what.as_ref().and_then(|w| w.ExceptionRecord.as_ref()) } {
        let (mut module, mut name) = (HMODULE::default(), [0u16; 400]);
        let place = unsafe {
            let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(record.ExceptionAddress as *const u16), &mut module);
            let length = GetModuleFileNameW(Some(module), &mut name) as usize;
            let file = String::from_utf16_lossy(&name[..length]);
            format!("{:08x}:{}+{:x}", record.ExceptionCode.0, file.rsplit('\\').next().unwrap_or_default(), (record.ExceptionAddress as usize).wrapping_sub(module.0 as usize))
        };
        note(What::Stopped, &place, 0);
    }
    0
}

/// Writes it down. Says whether there is something new to send.
fn note(kind: What, place: &str, ms: u64) -> bool {
    let Some(root) = ROOT.get().filter(|_| ALLOWED.load(Ordering::Relaxed)) else { return false };
    // Only what can stand in the name of a place in the code gets out.
    let place: String = place.chars().filter(|c| c.is_ascii_alphanumeric() || "_.:+/-".contains(*c)).take(80).collect();
    let place = if place.is_empty() { "unknown".to_owned() } else { place };
    {
        // After a panic elsewhere the list is still good. Waiting for it here could be forever.
        let mut told = match TOLD.try_lock() {
            Ok(told) => told,
            Err(std::sync::TryLockError::Poisoned(told)) => told.into_inner(),
            Err(_) => return false,
        };
        let count = told.get_or_insert_default().entry((kind, place.clone())).or_default();
        *count += 1;
        if *count > SAME {
            return false;
        }
    }
    let folder = folder(root);
    if std::fs::create_dir_all(&folder).is_err() || std::fs::read_dir(&folder).is_ok_and(|f| f.count() >= MOST) {
        return false;
    }
    let report = Report {
        kind, place, ms: ms.min(600_000), version: update::NOW.into(), engine: ENGINE.get().map(|e| e.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect()).unwrap_or_default(),
        windows: windows_build().to_string(), memory: memory(), channel: update::load(root).channel,
    };
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis());
    let file = folder.join(format!("{at}-{}-{}.json", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed)));
    serde_json::to_vec(&report).is_ok_and(|text| std::fs::write(file, text).is_ok())
}

pub fn tell(kind: What, place: &str, ms: u64) {
    if note(kind, place, ms) {
        send(Duration::ZERO);
    }
}

/// What a page of Dust's own noticed about itself.
pub fn from_page(place: &str, ms: Option<u32>) {
    tell(if ms.is_some() { What::SlowScreen } else { What::Script }, place, ms.unwrap_or_default().into());
}

fn windows_build() -> u32 {
    use windows::{Wdk::System::SystemServices::RtlGetVersion, Win32::System::SystemInformation::OSVERSIONINFOW};
    let mut version = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    unsafe {
        let _ = RtlGetVersion(&mut version);
    }
    version.dwBuildNumber
}

fn memory() -> u32 {
    let mut size = 0;
    let gigabytes = if unsafe { GetPhysicallyInstalledSystemMemory(&mut size) }.is_ok() { size / 1024 / 1024 } else { 0 };
    [2, 4, 8, 16, 32].into_iter().find(|step| gigabytes <= u64::from(*step)).unwrap_or(64)
}

/// Sends what waits, beside the program. What cannot be sent now stays for the next start.
pub fn send(after: Duration) {
    let Some(root) = ROOT.get().filter(|_| ALLOWED.load(Ordering::Relaxed)) else { return };
    let window = crate::events::dispatcher().0 as isize;
    std::thread::spawn(move || {
        std::thread::sleep(after);
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(files) = std::fs::read_dir(folder(root)) else { return };
        let Some(url) = test_store().or_else(|| browser_core::Url::parse(update::SITE).ok()) else { return };
        let Ok(web) = Web::new(15_000) else { return };
        let place = Place { host: url.host_str().unwrap_or_default(), secure: url.scheme() == "https", port: url.port_or_known_default().unwrap_or(443) };
        let mut sent = false;
        for file in files.flatten().map(|f| f.path()) {
            // Another profile may be sending the same: whoever takes the file has it.
            let mine = file.with_extension(format!("sending{}", std::process::id()));
            if !ALLOWED.load(Ordering::Relaxed) {
                return;
            }
            if file.extension().is_none_or(|e| e != "json") {
                // One whose sender ended meanwhile is too old to matter.
                if std::fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|m| m.elapsed().is_ok_and(|e| e > Duration::from_secs(3600))) {
                    let _ = std::fs::remove_file(&file);
                }
                continue;
            }
            if std::fs::rename(&file, &mine).is_err() {
                continue;
            }
            // Read as a report again, so that nothing else in such a file can leave.
            let report = std::fs::read(&mine).ok().and_then(|text| serde_json::from_slice::<Report>(&text).ok()).and_then(|r| serde_json::to_vec(&r).ok());
            let done = report.map(|body| web.post(&place, "/api/v1/problems", "Content-Type: application/json\r\nX-Dust-Problems: 1", &body));
            match done {
                Some(Err(Problem::Offline(_))) => {
                    let _ = std::fs::rename(&mine, &file);
                    break;
                }
                Some(Ok(_)) => sent = true,
                // The site does not want it, or it is no report.
                _ => {}
            }
            let _ = std::fs::remove_file(&mine);
        }
        if sent {
            tell_from_afar(window, Distant::ProblemSent);
        }
    });
}

/// The first word of how something prints itself, which is its name in the code. The rest is never even written.
pub fn name_of(what: &dyn std::fmt::Debug) -> String {
    struct Head(String);
    impl Write for Head {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            let word: String = text.chars().take_while(char::is_ascii_alphanumeric).collect();
            self.0.push_str(&word);
            if word.len() < text.len() || self.0.len() > 40 { Err(std::fmt::Error) } else { Ok(()) }
        }
    }
    let mut head = Head(String::new());
    let _ = write!(head, "{what:?}");
    head.0
}

/// Does one step, and tells if the window could not answer meanwhile.
pub fn timed(name: impl FnOnce() -> String, step: impl FnOnce()) {
    let since = now();
    ASKED.store(false, Ordering::Relaxed);
    step();
    let took = now().saturating_sub(since);
    if took >= crate::window::test_setting("BROWSER_TEST_FREEZE_MS").unwrap_or(FREEZE) && !ASKED.load(Ordering::Relaxed) {
        tell(What::Froze, &name(), took);
    }
}

/// Dust could not start. The report leaves at the next start that works.
pub fn note_start(e: &webview2_com::Error) {
    let place = if let webview2_com::Error::WindowsError(e) = e { format!("start:{:08x}", e.code().0) } else { "start".to_owned() };
    note(What::NoStart, &place, 0);
}

pub fn started(since: u64) {
    // Only tests of debug builds can ask for these.
    match crate::window::test_setting("BROWSER_TEST_END") {
        Some(1) => panic!("wanted by a test"),
        Some(2) => unsafe { std::ptr::null_mut::<u32>().write_volatile(1) },
        _ => {}
    }
    let took = now().saturating_sub(since);
    if took >= crate::window::test_setting("BROWSER_TEST_START_MS").unwrap_or(SLOW_START) {
        tell(What::SlowStart, "window", took);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_never_brings_what_is_inside() {
        #[derive(Debug)]
        #[allow(dead_code)]
        enum Step { Find { text: String }, Close, Pair(String) }
        assert_eq!(name_of(&Step::Find { text: "secret".into() }), "Find");
        assert_eq!(name_of(&Step::Pair("secret".into())), "Pair");
        assert_eq!(name_of(&Step::Close), "Close");
        assert_eq!(short(r"C:\Users\someone\.cargo\registry\x-1.0\src\lib.rs"), "src/lib.rs");
    }
}
