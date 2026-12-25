use serde::{Serialize, de::DeserializeOwned};
use std::{ffi::OsString, fs, io, path::{Path, PathBuf}, thread::sleep, time::Duration};

/// Reads a file, or returns defaults if there is none. A damaged file is set aside as ".bad".
/// A file that exists but cannot be read is an error, so it is never overwritten with defaults.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    let bytes = match read_patiently(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(io::Error::new(e.kind(), format!("{} couldn't be read: {e}", path.display()))),
    };
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(value),
        Err(_) => {
            fs::rename(path, beside(path, ".bad"))?;
            Ok(T::default())
        }
    }
}

/// Other programs, such as antivirus, may hold a file for a moment.
fn read_patiently(path: &Path) -> io::Result<Vec<u8>> {
    let mut result = fs::read(path);
    for _ in 0..5 {
        match &result {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                sleep(Duration::from_millis(60));
                result = fs::read(path);
            }
            _ => break,
        }
    }
    result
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
