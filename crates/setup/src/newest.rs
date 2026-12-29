//! Asks for the newest Dust before anything is installed, so that an installer that lay about for months doesn't bring an old one.
//! The computer may have no network and the website may be slow: then the Dust in this installer goes in, and nobody has to wait for that.

use crate::{window::in_background, work::Place as Home};
use base64::{Engine, engine::general_purpose::STANDARD};
use browser_core::{Url, update::{Channel, MANIFEST, Manifest, Part, SIGNATURE, Version, choose}};
use fetch::{signed::{KEY, is_signed, is_whole}, web::{Place, Problem, Web}};
use std::{fs, path::{Path, PathBuf}, sync::{Condvar, Mutex, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

const SITE: &str = match option_env!("DUST_SITE") { Some(site) => site, None => "https://dust-browser.vercel.app" };
const SOURCE: &str = match option_env!("DUST_RELEASES") { Some(source) => source, None => "24kJoe/Dust-Browser" };
const ARCH: &str = if cfg!(target_arch = "aarch64") { "arm64" } else if cfg!(target_arch = "x86") { "x86" } else { "x64" };
/// One step of the network.
const STEP_MS: i32 = 8000;
/// The question is asked as soon as the window opens. Whoever is quicker than the answer waits this long for it.
const PATIENCE: Duration = Duration::from_secs(5);
/// The whole file.
const LOADING: Duration = Duration::from_secs(180);
const LARGEST: usize = 300_000_000;

#[derive(Clone)]
struct There {
    version: String,
    address: String,
    part: Part,
}

/// A newer installer, loaded and checked.
pub struct Newer(PathBuf);

/// The question, and its answer once there is one.
#[derive(Default)]
pub struct Asked {
    answer: Mutex<Option<Option<There>>>,
    heard: Condvar,
    skipped: AtomicBool,
}

fn test_port() -> Option<u16> {
    std::env::var("BROWSER_TEST_STORE").ok().filter(|_| in_background()).and_then(|s| Url::parse(&s).ok()).and_then(|u| u.port())
}

fn key() -> Option<Vec<u8>> {
    let test = std::env::var("BROWSER_TEST_UPDATE_KEY").ok().filter(|_| in_background());
    STANDARD.decode(test.as_deref().unwrap_or(KEY).trim()).ok().filter(|k| k.len() == 64)
}

/// From `address`, or from the test's own server. Never without a certificate.
fn get(web: &Web, address: &str, largest: usize, hears: impl FnMut(usize) -> bool) -> Result<Vec<u8>, Problem> {
    let url = Url::parse(address).map_err(|_| Problem::Refused)?;
    let path = url.query().map_or(url.path().to_owned(), |q| format!("{}?{q}", url.path()));
    match test_port() {
        Some(port) => web.load(&Place { host: "127.0.0.1", port, secure: false }, &path, largest, hears),
        None if url.scheme() == "https" => web.load(&Place { host: url.host_str().unwrap_or_default(), port: 443, secure: true }, &path, largest, hears),
        None => Err(Problem::Refused),
    }
}

fn find_in(web: &Web, key: &[u8], list: &str) -> Option<There> {
    let now = Version::read(env!("CARGO_PKG_VERSION"))?;
    let found = choose(&get(web, list, 8_000_000, |_| true).ok()?, Channel::Stable, &now, &[])?.0?;
    let file = |name, largest| get(web, found.address(name)?, largest, |_| true).ok();
    let (about, signature) = (file(MANIFEST, 1_000_000)?, STANDARD.decode(file(SIGNATURE, 1000)?.trim_ascii()).ok()?);
    let (manifest, version) = Manifest::read(&about, &now, Channel::Stable).filter(|(_, v)| *v == found.version && is_signed(key, &about, &signature))?;
    let part = manifest.part(ARCH)?.clone();
    Some(There { version: version.to_string(), address: found.address(&part.name)?.to_owned(), part })
}

impl Asked {
    /// Asks the website and then GitHub. Only what carries the maker's signature counts.
    pub fn ask(&self) {
        let find = || {
            // Tests that don't ask for it stay away from the real website.
            let (web, key) = (Web::new(STEP_MS).ok().filter(|_| !in_background() || test_port().is_some())?, key()?);
            find_in(&web, &key, &format!("{SITE}/api/v1/updates/feed")).or_else(|| find_in(&web, &key, &format!("https://api.github.com/repos/{SOURCE}/releases?per_page=30")))
        };
        let found = find();
        *self.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
        self.heard.notify_all();
    }

    pub fn version(&self) -> Option<String> {
        self.answer.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.as_ref().map(|t| t.version.clone())
    }

    pub fn skip(&self) {
        self.skipped.store(true, Ordering::Relaxed);
    }

    /// The newer installer, if there is one and it comes in time. `far` hears its version and how much of it is there.
    pub fn load(&self, far: impl Fn(&str, f64)) -> Option<Newer> {
        self.skipped.store(false, Ordering::Relaxed);
        let answer = self.answer.lock().unwrap_or_else(|e| e.into_inner());
        let there = self.heard.wait_timeout_while(answer, PATIENCE, |a| a.is_none()).unwrap_or_else(|e| e.into_inner()).0.clone()??;
        far(&there.version, 0.0);
        let (began, all) = (Instant::now(), there.part.size as f64);
        let program = get(&Web::new(STEP_MS).ok()?, &there.address, LARGEST, |here| {
            far(&there.version, (here as f64 / all).clamp(0.001, 1.0));
            began.elapsed() < LOADING && !self.skipped.load(Ordering::Relaxed)
        }).ok()?;
        if !is_whole(&there.part, &program) {
            return None;
        }
        let newer = Newer(std::env::temp_dir().join(format!("dust-newer-{}.exe", std::process::id())));
        fs::write(&newer.0, &program).ok()?;
        Some(newer)
    }
}

impl Newer {
    /// Lets it do the work without a window of its own. Says whether Dust is there afterwards.
    pub fn install(&self, home: &Home, desktop: bool, trial: Option<&Path>) -> bool {
        let mut program = std::process::Command::new(&self.0);
        program.args(["--quiet", if desktop { "--desktop" } else { "--no-desktop" }, "--at"]).arg(&home.app).current_dir(std::env::temp_dir());
        if let Some(trial) = trial {
            program.arg("--trial").arg(trial);
        }
        program.status().is_ok_and(|s| s.success()) && home.exe().exists()
    }
}

impl Drop for Newer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
