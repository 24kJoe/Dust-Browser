//! The browser was first called "Browser". Its data moves to the new name once.

use std::{fs, io, path::Path};

/// Only a folder that looks like ours is moved, and never over newer data.
pub fn adopt_old_data(old: &Path, new: &Path) -> io::Result<()> {
    let ours = ["history.json", "session.json", "Engine"].iter().any(|name| old.join(name).exists());
    if new.exists() || !ours { Ok(()) } else { fs::rename(old, new) }
}
