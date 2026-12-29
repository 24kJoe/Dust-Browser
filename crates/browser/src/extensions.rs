//! Brings an extension's files into Dust's own folder, and remembers which ones there are.

use crate::store;
use base64::{Engine, engine::general_purpose::STANDARD};
use browser_core::{extension::{Manifest, find_root, prepare, zip_part}, json_file, say};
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
    /// It came from Chrome's store, so a newer one can be fetched there.
    #[serde(default)]
    pub store: bool,
    /// The only sites it may reach. All it asked for when empty.
    #[serde(default)]
    pub sites: Vec<String>,
    /// Imported packages are not registered with the engine until their permissions are accepted.
    #[serde(default)]
    pub pending: bool,
    #[serde(default)]
    pub source_id: String,
}

/// Unpacked and read, but not running yet.
#[derive(Debug)]
pub struct Candidate {
    pub manifest: Manifest,
    pub root: PathBuf,
    pub folder: String,
    pub store: bool,
}

#[derive(Debug)]
pub struct PreparedImport { pub candidate: Candidate, pub source_id: String, stage: PathBuf }

impl Drop for PreparedImport {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.stage); }
}

pub fn prepare_import(spare: &Path, source_id: &str, from: &Path) -> Result<PreparedImport, String> {
    let stage = spare.join(format!("bring-ext-{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos())));
    let result = (|| {
        let candidate = bring_in(&stage, from)?;
        let data: serde_json::Value = serde_json::from_slice(&fs::read(candidate.root.join("manifest.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        // Copy only modern WebExtensions. Native helpers and obsolete plugin/app packages do not move.
        if data["manifest_version"] != 3 || data.get("app").is_some() || data.get("theme").is_some() || data["permissions"].as_array().is_some_and(|p| p.iter().any(|p| p == "nativeMessaging")) {
            return Err("This extension needs features that cannot be migrated automatically.".into());
        }
        Ok(PreparedImport { candidate, source_id: source_id.into(), stage: stage.clone() })
    })();
    if result.is_err() { let _ = fs::remove_dir_all(stage); }
    result
}

pub fn import_prepared(data: &Path, prepared: &PreparedImport) -> std::io::Result<Extension> {
    let c = &prepared.candidate;
    fs::create_dir_all(data.join("Extensions"))?;
    fs::rename(&c.root, data.join("Extensions").join(&c.folder))?;
    let m = &c.manifest;
    Ok(Extension { id: format!("imported-{}", c.folder), name: m.name.clone(), version: m.version.clone(), about: m.about.clone(), powers: m.powers.clone(), options: m.options.clone(), popup: m.popup.clone(), on: false, folder: c.folder.clone(), store: false, sites: Vec::new(), pending: true, source_id: prepared.source_id.clone() })
}

/// Fetches one from Chrome's store, and lets it in only if the signature is right.
pub fn from_store(data: &Path, id: &str, engine_version: &str) -> Result<Candidate, String> {
    let file = store::fetch(id, engine_version)?;
    let key = store::check(&file, id)?;
    let folder = new_folder(data)?;
    let to = data.join("Extensions").join(&folder);
    let found = unzip(&file, &to).and_then(|()| prepare(&to, &key)).and_then(|()| Ok(Candidate { manifest: Manifest::read(&to)?, root: to, folder: folder.clone(), store: true }));
    if found.is_err() {
        throw_away(data, &folder);
    }
    found
}

/// Its picture for the toolbar, small enough to pass on.
pub fn picture(root: &Path) -> Option<String> {
    let path = Manifest::read(root).ok()?.icon?;
    let kind = match path.rsplit('.').next()?.to_ascii_lowercase().as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "webp" => "webp",
        _ => return None,
    };
    let file = root.join(path);
    if fs::metadata(&file).ok()?.len() > 200_000 {
        return None;
    }
    Some(format!("data:image/{kind};base64,{}", STANDARD.encode(fs::read(file).ok()?)))
}

fn new_folder(data: &Path) -> Result<String, String> {
    let folder = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    fs::create_dir_all(data.join("Extensions").join(&folder)).map_err(|e| say!("The extension couldn't be copied: {0}", e))?;
    Ok(folder)
}

pub fn list_file(data: &Path) -> PathBuf {
    data.join("extensions.json")
}

pub fn load(data: &Path) -> std::io::Result<Vec<Extension>> {
    json_file::load(&list_file(data))
}

/// Copies or unpacks what was chosen into a new folder of its own.
pub fn bring_in(data: &Path, from: &Path) -> Result<Candidate, String> {
    let folder = new_folder(data)?;
    let to = data.join("Extensions").join(&folder);
    let found = unpack(from, &to).and_then(|()| find_root(&to).ok_or_else(|| "There is no extension here: it has no manifest.json file.".into()))
        .and_then(|root| Ok(Candidate { manifest: Manifest::read(&root)?, root, folder: folder.clone(), store: false }));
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
    let failed = |e: std::io::Error| say!("The extension couldn't be copied: {0}", e);
    if from.is_dir() {
        if !from.join("manifest.json").is_file() {
            return Err("There is no extension in this folder: it has no manifest.json file.".into());
        }
        return copy(from, to, &mut 0).map_err(failed);
    }
    if fs::metadata(from).map_err(failed)?.len() > LARGEST {
        return Err("This file is too large to be an extension.".into());
    }
    unzip(&fs::read(from).map_err(failed)?, to)
}

fn unzip(file: &[u8], to: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| say!("The extension couldn't be copied: {0}", e);
    let zip = zip_part(file).ok_or("This file isn't an extension. Choose a .zip or .crx file.")?;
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
