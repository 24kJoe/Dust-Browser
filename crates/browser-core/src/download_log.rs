//! The files that were downloaded before, so the list is still there after a restart.

use crate::json_file;
use serde::{Deserialize, Serialize};
use std::{io, path::{Path, PathBuf}};

const LIMIT: usize = 200;
/// Far above every other number the browser gives out.
const FIRST_ID: usize = 1 << 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Done,
    Canceled,
    Blocked,
    NoSpace,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logged {
    #[serde(skip)]
    pub id: usize,
    pub path: PathBuf,
    pub from: String,
    pub size: i64,
    /// Seconds since 1970.
    pub at: u64,
    pub end: End,
}

impl Logged {
    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

pub struct DownloadLog {
    path: PathBuf,
    items: Vec<Logged>,
    next: usize,
}

impl DownloadLog {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("downloads.json");
        let mut items: Vec<Logged> = json_file::load(&path)?;
        // The newest has the highest number, also after a restart.
        let count = items.len();
        items.iter_mut().enumerate().for_each(|(i, item)| item.id = FIRST_ID + count - 1 - i);
        Ok(Self { path, items, next: FIRST_ID + count })
    }

    pub fn items(&self) -> &[Logged] {
        &self.items
    }

    pub fn add(&mut self, mut item: Logged) -> io::Result<usize> {
        let id = self.next;
        self.next += 1;
        item.id = id;
        self.items.insert(0, item);
        self.items.truncate(LIMIT);
        json_file::save(&self.path, &self.items).map(|()| id)
    }

    pub fn remove(&mut self, id: usize) -> io::Result<()> {
        self.items.retain(|i| i.id != id);
        json_file::save(&self.path, &self.items)
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.clear_since(0)
    }

    pub fn clear_since(&mut self, since: u64) -> io::Result<()> {
        self.items.retain(|i| i.at < since);
        json_file::save(&self.path, &self.items)
    }
}
