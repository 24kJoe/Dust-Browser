use serde::{Serialize, de::DeserializeOwned};
use std::{ffi::OsString, fs, io, path::{Path, PathBuf}};

/// Reads a file, or returns defaults. A damaged file is set aside as ".bad".
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = fs::read(path) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let _ = fs::rename(path, beside(path, ".bad"));
        T::default()
    })
}

/// Writes beside the file and swaps it in, so a crash cannot leave half a file.
pub fn save<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = beside(path, ".tmp");
    fs::write(&temp, serde_json::to_vec(value)?)?;
    fs::rename(&temp, path)
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}
