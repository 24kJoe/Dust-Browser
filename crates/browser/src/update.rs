//! Fetches newer releases of Dust. A release counts only with a signature made with the key whose other half is built in,
//! so neither the web nor whoever keeps the files can put another program in its place.
//! Nothing is sent but the addresses: no name, no number of this computer.

use crate::{events::{Distant, tell_from_afar}, store::{sha256, test_store}, web::{Place, Problem, Web}};
use base64::{Engine, engine::general_purpose::STANDARD};
use browser_core::{Url, json_file, update::{Channel, How, MANIFEST, Manifest, Part, SIGNATURE, Updates, Version, choose}};
use std::{fs, path::{Path, PathBuf}, sync::Mutex};
use windows::Win32::Security::Cryptography::*;
use windows::core::Owned;

/// Whose releases on GitHub these are. Another one can be given while building.
const SOURCE: &str = match option_env!("DUST_RELEASES") { Some(source) => source, None => "24kJoe/Dust-Browser" };
/// Dust's own website. It carries the newest installer, and the page that tells what is new.
pub const SITE: &str = match option_env!("DUST_SITE") { Some(site) => site, None => "https://dust-browser.vercel.app" };
/// Made by `node shipping/new-key.mjs`. Empty until then, and Dust says so instead of trusting anything.
const KEY: &str = include_str!("../update-key.txt");
const LARGEST: usize = 300_000_000;

pub const NOW: &str = env!("CARGO_PKG_VERSION");
pub const ARCH: &str = if cfg!(target_arch = "aarch64") { "arm64" } else if cfg!(target_arch = "x86") { "x86" } else { "x64" };

/// What looking for a release led to.
#[derive(Debug)]
pub enum News {
    /// None is newer. The second says whether there are any releases at all.
    Newest(bool),
    /// There is one, not loaded yet.
    There { version: String, notes: String },
    /// Loaded and checked.
    Ready { version: String, notes: String },
    /// The files are not what their maker signed.
    Wrong,
    Unreachable,
}

fn key() -> Option<Vec<u8>> {
    let test = test_store().and_then(|_| std::env::var("BROWSER_TEST_UPDATE_KEY").ok());
    STANDARD.decode(test.as_deref().unwrap_or(KEY).trim()).ok().filter(|k| k.len() == 64)
}

pub fn has_key() -> bool {
    key().is_some()
}

pub fn folder(root: &Path) -> PathBuf {
    root.join("Update")
}

fn notes_file(root: &Path) -> PathBuf {
    folder(root).join("update.json")
}

pub fn load(root: &Path) -> Updates {
    json_file::load(&notes_file(root)).unwrap_or_default()
}

/// Reads it again first: another profile may have changed it meanwhile.
pub fn change(root: &Path, change: impl FnOnce(&mut Updates)) -> std::io::Result<Updates> {
    let mut now = load(root);
    change(&mut now);
    json_file::save(&notes_file(root), &now)?;
    Ok(now)
}

/// ECDSA with P-256 over the SHA-256 of the file: 32 bytes and 32 bytes.
fn is_signed(key: &[u8], file: &[u8], signature: &[u8]) -> bool {
    let Some(hash) = sha256(file).filter(|_| key.len() == 64 && signature.len() == 64) else { return false };
    let blob = [&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()[..], &32u32.to_le_bytes(), key].concat();
    unsafe {
        let mut handle = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut handle, &blob, 0).is_err() {
            return false;
        }
        let handle = Owned::new(handle);
        BCryptVerifySignature(*handle, None, &hash, signature, BCRYPT_FLAGS(0)).is_ok()
    }
}

fn is_whole(part: &Part, file: &[u8]) -> bool {
    let hex = || sha256(file).map(|h| h.iter().map(|b| format!("{b:02x}")).collect::<String>());
    file.len() as u64 == part.size && hex().is_some_and(|h| h.eq_ignore_ascii_case(&part.sha256))
}

fn get(web: &Web, address: &str, largest: usize) -> Result<Vec<u8>, Problem> {
    let url = Url::parse(address).map_err(|_| Problem::Refused)?;
    let path = url.query().map_or(url.path().to_owned(), |q| format!("{}?{q}", url.path()));
    match test_store() {
        Some(own) => web.get(&Place { host: "127.0.0.1", port: own.port().unwrap_or(80), secure: false }, &path, largest),
        None if url.scheme() == "https" => web.get(&Place { host: url.host_str().unwrap_or_default(), port: 443, secure: true }, &path, largest),
        None => Err(Problem::Refused),
    }
}

/// Looks for a newer release beside the program, and loads it when `whole` says so.
pub fn look(root: &Path, window: isize, channel: Channel, refused: Vec<String>, whole: bool) {
    let folder = folder(root);
    std::thread::spawn(move || {
        let news = find(&folder, channel, &refused, whole).unwrap_or(News::Unreachable);
        tell_from_afar(window, Distant::Update(news));
    });
}

/// A page of the website, in the language Dust speaks.
pub fn on_the_site(path: &str) -> Option<Url> {
    let base = test_store().map_or_else(|| SITE.to_owned(), |t| t.as_str().trim_end_matches('/').to_owned());
    let mut url = Url::parse(&format!("{base}{path}")).ok()?;
    url.query_pairs_mut().append_pair("lang", crate::words::now().code());
    Some(url)
}

/// Adds one to the number of finished updates on the website. Nothing but these words is sent.
pub fn count_one(channel: Channel) {
    std::thread::spawn(move || {
        let (Ok(web), Some(url)) = (Web::new(15_000), Url::parse(SITE).ok()) else { return };
        let (host, secure, port) = match test_store() { Some(t) => ("127.0.0.1".to_owned(), false, t.port().unwrap_or(80)), None => (url.host_str().unwrap_or_default().to_owned(), true, 443) };
        let body = serde_json::json!({ "event": "update_completed", "platform": "windows", "channel": channel }).to_string();
        let _ = web.post(&Place { host: &host, port, secure }, "/api/v1/metrics/report", "Content-Type: application/json\r\nX-Dust-Metrics: 1", body.as_bytes());
    });
}

/// Asks the website first and then GitHub. Neither is trusted: only what carries the maker's signature counts.
fn find(folder: &Path, channel: Channel, refused: &[String], whole: bool) -> Result<News, Problem> {
    let mut said = News::Unreachable;
    for list in [format!("{SITE}/api/v1/updates/feed"), format!("https://api.github.com/repos/{SOURCE}/releases?per_page=30")] {
        match (find_in(&list, folder, channel, refused, whole), &said) {
            (Ok(news @ (News::There { .. } | News::Ready { .. })), _) => return Ok(news),
            (Ok(News::Wrong), _) => said = News::Wrong,
            (Ok(News::Newest(any)), News::Unreachable | News::Newest(false)) => said = News::Newest(any),
            _ => {}
        }
    }
    Ok(said)
}

fn find_in(list: &str, folder: &Path, channel: Channel, refused: &[String], whole: bool) -> Result<News, Problem> {
    let (Some(key), Some(now)) = (key(), Version::read(NOW)) else { return Ok(News::Wrong) };
    let web = Web::new(30_000)?;
    let list = match get(&web, list, 8_000_000) {
        // GitHub says so when the project is private or not there, so there is nothing to fetch.
        Err(Problem::Refused) => return Ok(News::Unreachable),
        list => list?,
    };
    let Some((found, any)) = choose(&list, channel, &now, refused) else { return Ok(News::Unreachable) };
    let Some(found) = found else { return Ok(News::Newest(any)) };
    let file = |name: &str, largest| get(&web, found.address(name).unwrap_or_default(), largest);
    let (about, signature) = (file(MANIFEST, 1_000_000)?, file(SIGNATURE, 1000)?);
    let signed = STANDARD.decode(signature.trim_ascii()).is_ok_and(|s| is_signed(&key, &about, &s));
    let Some((manifest, version)) = Manifest::read(&about, &now, channel).filter(|(_, v)| signed && *v == found.version) else { return Ok(News::Wrong) };
    let Some(part) = manifest.part(ARCH) else { return Ok(News::Newest(true)) };
    let (version, notes) = (version.to_string(), manifest.notes.clone());
    if !whole {
        return Ok(News::There { version, notes });
    }
    if waiting(folder, &key).is_some_and(|(m, _)| m.version == version) {
        return Ok(News::Ready { version, notes });
    }
    let program = file(&part.name, LARGEST)?;
    if !is_whole(part, &program) {
        return Ok(News::Wrong);
    }
    // The signed page goes last: without it nothing in the folder counts.
    let put = || -> std::io::Result<()> {
        fs::create_dir_all(folder)?;
        forget_files(folder);
        for (name, bytes) in [(part.name.as_str(), &program), (SIGNATURE, &signature), (MANIFEST, &about)] {
            let part = folder.join(format!("{}.tmp", std::process::id()));
            fs::write(&part, bytes)?;
            fs::rename(&part, folder.join(name))?;
        }
        Ok(())
    };
    Ok(if put().is_ok() { News::Ready { version, notes } } else { News::Unreachable })
}

fn forget_files(folder: &Path) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()) {
        let ours = file.file_name().is_some_and(|n| n == MANIFEST || n == SIGNATURE || n.to_string_lossy().starts_with("DustSetup"));
        if ours {
            let _ = fs::remove_file(file);
        }
    }
}

/// What waits in the folder, checked from the start: somebody may have changed it since.
fn waiting(folder: &Path, key: &[u8]) -> Option<(Manifest, PathBuf)> {
    let about = fs::read(folder.join(MANIFEST)).ok()?;
    let signature = STANDARD.decode(fs::read(folder.join(SIGNATURE)).ok()?.trim_ascii()).ok()?;
    if !is_signed(key, &about, &signature) {
        return None;
    }
    let (manifest, _) = Manifest::read(&about, &Version::read(NOW)?, Channel::Nightly)?;
    let part = manifest.part(ARCH)?;
    let file = folder.join(&part.name);
    is_whole(part, &fs::read(&file).ok()?).then_some((manifest.clone(), file))
}

/// The version that waits, with what it says about itself.
pub fn ready(root: &Path) -> Option<(String, String)> {
    waiting(&folder(root), &key()?).map(|(m, _)| (m.version, m.notes))
}

/// Dust's own folder, if an installer made it. Any other copy is somebody's own, and nothing changes it.
pub fn home() -> Option<PathBuf> {
    if let Some(folder) = test_store().and_then(|_| std::env::var_os("BROWSER_TEST_HOME")) {
        return Some(folder.into());
    }
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    folder.join("uninstall.exe").exists().then_some(folder)
}

pub fn before() -> Option<String> {
    home().filter(|h| h.join("dust-before.exe").exists()).and_then(|h| fs::read_to_string(h.join("dust-before.txt")).ok()).map(|v| v.trim().to_owned()).filter(|v| Version::read(v).is_some())
}

/// What the installer said about the last change, once.
pub fn last_change(root: &Path) -> Option<serde_json::Value> {
    let file = folder(root).join("report.json");
    let told = serde_json::from_slice(&fs::read(&file).ok()?).ok();
    let _ = fs::remove_file(file);
    told
}

fn begin(program: &Path, args: Vec<std::ffi::OsString>, root: &Path) -> bool {
    if crate::window::in_background() {
        // Tests only look at what would have been started.
        let line: Vec<String> = [program.as_os_str().to_owned()].into_iter().chain(args).map(|a| a.to_string_lossy().into_owned()).collect();
        return json_file::save(&folder(root).join("begun.json"), &line).is_ok();
    }
    std::process::Command::new(program).args(args).current_dir(std::env::temp_dir()).spawn().is_ok()
}

fn args(home: &Path, root: &Path, more: &[&str]) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> = ["--quiet", "--from"].map(Into::into).into();
    args.push(home.into());
    args.extend(["--report".into(), folder(root).join("report.json").into(), "--data-dir".into(), root.into()]);
    args.extend(more.iter().map(Into::into));
    args
}

/// Starts the installer, which closes Dust and opens it again. Without a profile it waits until Dust is closed, and opens nothing.
pub fn install(root: &Path, reopen: Option<&str>) -> bool {
    install_with(root, &reopen.map_or(vec!["--update", "--when-closed"], |person| vec!["--update", "--reopen", person]))
}

fn install_with(root: &Path, more: &[&str]) -> bool {
    let (Some(home), Some(key)) = (home(), key()) else { return false };
    let Some((_, file)) = waiting(&folder(root), &key) else { return false };
    begin(&file, args(&home, root, more), root)
}

/// Whoever shuts the computer down without closing Dust would keep the old version for ever, so one that waits also goes in before the first window.
/// Says whether this program should make way. `person` is who opens again, and nobody does when Windows started Dust without a window.
pub fn at_the_start(root: &Path, person: Option<&str>) -> bool {
    if crate::window::in_background() && crate::window::test_setting("BROWSER_TEST_AT_START").is_none() {
        return false;
    }
    let now = load(root);
    let newer = |v: &String| Version::read(v) > Version::read(NOW) && !now.refused.contains(v) && now.begun.as_ref() != Some(v);
    let Some(version) = now.ready.clone().filter(|v| now.how == How::Auto && newer(v)) else { return false };
    change(root, |u| u.begun = Some(version)).is_ok()
        && install_with(root, &person.map_or(vec!["--update", "--when-closed"], |p| vec!["--update", "--reopen", p, "--as-usual"]))
}

/// Lets the version from before the last update take its place again.
pub fn go_back(root: &Path, person: &str) -> bool {
    let Some(home) = home().filter(|_| before().is_some()) else { return false };
    begin(&home.join("uninstall.exe"), args(&home, root, &["--back", "--reopen", person]), root)
}

/// When Dust closes by itself, a version that waits goes in.
pub fn at_the_end(root: &Path) {
    let now = load(root);
    if now.how == How::Auto && now.ready.as_ref().is_some_and(|v| !now.refused.contains(v)) {
        install(root, None);
    }
}

static TABS_BACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn bring_tabs_back() {
    TABS_BACK.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn brings_tabs_back() -> bool {
    TABS_BACK.load(std::sync::atomic::Ordering::Relaxed)
}

/// What the maker said about the version that runs now.
pub fn notes_now(root: &Path) -> String {
    let read = || {
        let about = fs::read(folder(root).join(MANIFEST)).ok()?;
        let signature = STANDARD.decode(fs::read(folder(root).join(SIGNATURE)).ok()?.trim_ascii()).ok()?;
        let own: Manifest = serde_json::from_slice(&about).ok()?;
        (own.version == NOW && is_signed(&key()?, &about, &signature)).then_some(own.notes)
    };
    read().unwrap_or_default()
}

static WAITING_FOR_ME: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The installer watches this file, and brings the earlier version back when it does not come.
pub fn tell_when_started(file: PathBuf) {
    *WAITING_FOR_ME.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
}

pub fn started() {
    if let Some(file) = WAITING_FOR_ME.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = fs::write(file, NOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_makers_signature_counts() {
        // Made with `crypto.sign("sha256", "dust", { key, dsaEncoding: "ieee-p1363" })` in Node.
        let (key, signature) = (STANDARD.decode(include_str!("../tests/key.txt").trim()).unwrap(), STANDARD.decode(include_str!("../tests/signature.txt").trim()).unwrap());
        assert!(is_signed(&key, b"dust", &signature));
        assert!(!is_signed(&key, b"dusk", &signature));
        let mut other = signature.clone();
        other[5] ^= 1;
        assert!(!is_signed(&key, b"dust", &other));
        assert!(!is_signed(&[7; 64], b"dust", &signature));
        assert!(!is_signed(&key, b"dust", b""));
    }
}
