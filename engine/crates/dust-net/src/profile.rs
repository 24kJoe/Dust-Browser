//! What is kept over a restart, if the program asks for it.
//!
//! Whoever has someone's cookies is signed in as them. So the files are encrypted by Windows for
//! the account that made them; copies are of no use elsewhere.

use std::fs::{self, File};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use windows::core::PCWSTR;

use crate::cookies::jar;

/// A folder that belongs to this program alone for as long as it runs.
pub struct Profile {
    folder: PathBuf,
    _lock: File,
}

const START: &[u8] = b"Dust View 1\n";
const COOKIES: &str = "cookies";

static PROFILE: Mutex<Option<Profile>> = Mutex::new(None);
/// How the cookies were when they were last written.
static WRITTEN: Mutex<u64> = Mutex::new(0);

fn profile() -> MutexGuard<'static, Option<Profile>> {
    PROFILE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn protect(data: &[u8], open: bool) -> Option<Vec<u8>> {
    let given = CRYPT_INTEGER_BLOB { cbData: data.len().try_into().ok()?, pbData: data.as_ptr().cast_mut() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if open {
            CryptUnprotectData(&given, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        } else {
            CryptProtectData(&given, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Some(result)
    }
}

/// Texts one after the other, each with its length in front.
pub fn join<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    let mut out = START.to_vec();
    for text in texts {
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(text.as_bytes());
    }
    out
}

/// None if it is not what [`join`] made.
pub fn split(data: &[u8]) -> Option<Vec<String>> {
    let mut rest = data.strip_prefix(START)?;
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let (text, after) = after.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        out.push(String::from_utf8(text.to_vec()).ok()?);
        rest = after;
    }
    Some(out)
}

/// Keeps cookies in a folder from now on, and takes in those that are there. An error if another
/// program uses the folder already.
pub fn open_profile(folder: PathBuf) -> io::Result<()> {
    let mut profile = profile();
    if profile.is_some() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "a profile is open already"));
    }
    fs::create_dir_all(&folder)?;
    let lock = fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(folder.join("lock"))?;
    *profile = Some(Profile { folder, _lock: lock });
    drop(profile);
    if let Some(texts) = read_kept(COOKIES) {
        jar().restore(&texts);
    }
    *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = jar().version();
    Ok(())
}

pub(crate) fn folder() -> Option<PathBuf> {
    profile().as_ref().map(|p| p.folder.clone())
}

pub fn has_profile() -> bool {
    profile().is_some()
}

/// Something that was kept under a name.
pub fn read_kept(name: &str) -> Option<Vec<String>> {
    let path = profile().as_ref()?.folder.join(name);
    split(&protect(&fs::read(path).ok()?, true)?)
}

/// Keeps something under a name, which has to be fit for a file. Either all of it or nothing is
/// written, even if the program ends in the middle.
pub fn keep(name: &str, data: &[u8]) -> io::Result<()> {
    let profile = profile();
    let Some(profile) = profile.as_ref() else { return Ok(()) };
    let data = protect(data, false).ok_or_else(|| io::Error::other("Windows could not encrypt it"))?;
    let (path, new) = (profile.folder.join(name), profile.folder.join("new"));
    fs::write(&new, data)?;
    fs::rename(new, path)
}

/// Removes what is kept under a name.
pub fn forget(name: &str) {
    if let Some(profile) = profile().as_ref() {
        let _ = fs::remove_file(profile.folder.join(name));
    }
}

/// The names under which something is kept.
pub fn kept() -> Vec<String> {
    let Some(entries) = profile().as_ref().and_then(|p| fs::read_dir(&p.folder).ok()) else { return Vec::new() };
    entries.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n != "lock" && n != "new").collect()
}

/// Writes the cookies down if there are other ones than last time.
pub fn keep_cookies() -> io::Result<()> {
    if !has_profile() {
        return Ok(());
    }
    let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    let (version, data) = {
        let jar = jar();
        if jar.version() == *written {
            return Ok(());
        }
        (jar.version(), join(jar.lasting().iter().map(|s| s.as_str())))
    };
    keep(COOKIES, &data)?;
    *written = version;
    Ok(())
}

pub fn clear_cookies() {
    jar().clear();
}
