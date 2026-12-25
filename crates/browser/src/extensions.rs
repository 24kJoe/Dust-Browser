//! Brings an extension's files into Dust's own folder, and remembers which ones there are.

use browser_core::{extension::{Manifest, find_root, zip_part}, json_file};
use serde::{Deserialize, Serialize};
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, time::{SystemTime, UNIX_EPOCH}};

const LARGEST: u64 = 300_000_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub about: String,
    pub powers: Vec<String>,
    pub options: Option<String>,
    pub popup: Option<String>,
    pub on: bool,
    /// Its folder inside "Extensions".
    pub folder: String,
}

/// Unpacked and read, but not running yet.
pub struct Candidate {
    pub manifest: Manifest,
    pub root: PathBuf,
    pub folder: String,
}

pub fn list_file(data: &Path) -> PathBuf {
    data.join("extensions.json")
}

pub fn load(data: &Path) -> std::io::Result<Vec<Extension>> {
    json_file::load(&list_file(data))
}

/// Copies or unpacks what was chosen into a new folder of its own.
pub fn bring_in(data: &Path, from: &Path) -> Result<Candidate, String> {
    let folder = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis()));
    let to = data.join("Extensions").join(&folder);
    fs::create_dir_all(&to).map_err(|e| format!("The extension couldn't be copied: {e}"))?;
    let found = unpack(from, &to).and_then(|()| find_root(&to).ok_or_else(|| "There is no extension here: it has no manifest.json file.".into()))
        .and_then(|root| Ok(Candidate { manifest: Manifest::read(&root)?, root, folder: folder.clone() }));
    if found.is_err() {
        throw_away(data, &folder);
    }
    found
}

/// Where its manifest is.
pub fn root_of(data: &Path, folder: &str) -> Option<PathBuf> {
    find_root(&data.join("Extensions").join(folder))
}

pub fn throw_away(data: &Path, folder: &str) {
    // Only ever a name that bring_in made.
    if !folder.is_empty() && folder.bytes().all(|b| b.is_ascii_hexdigit()) {
        let _ = fs::remove_dir_all(data.join("Extensions").join(folder));
    }
}

fn unpack(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("The extension couldn't be copied: {e}");
    if from.is_dir() {
        if !from.join("manifest.json").is_file() {
            return Err("There is no extension in this folder: it has no manifest.json file.".into());
        }
        return copy(from, to, &mut 0).map_err(failed);
    }
    if fs::metadata(from).map_err(failed)?.len() > LARGEST {
        return Err("This file is too large to be an extension.".into());
    }
    let file = fs::read(from).map_err(failed)?;
    let zip = zip_part(&file).ok_or("This file isn't an extension. Choose a .zip or .crx file.")?;
    let archive = to.join("archive.zip");
    fs::write(&archive, zip).map_err(failed)?;
    let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("System32");
    // Windows' own tool. It refuses files that would land outside the folder.
    const NO_WINDOW: u32 = 0x0800_0000;
    let done = Command::new(system.join("tar.exe")).arg("-xf").arg(&archive).arg("-C").arg(to).creation_flags(NO_WINDOW).status();
    let _ = fs::remove_file(&archive);
    match done {
        Ok(status) if status.success() => Ok(()),
        _ => Err("The file couldn't be unpacked. It may be damaged.".into()),
    }
}

fn copy(from: &Path, to: &Path, total: &mut u64) -> std::io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, target) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            fs::create_dir(&target)?;
            copy(&entry.path(), &target, total)?;
        } else if kind.is_file() {
            *total += entry.metadata()?.len();
            if *total > LARGEST {
                return Err(std::io::Error::other("the folder is too large to be an extension"));
            }
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
