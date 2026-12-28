//! How large the person made each website.

use crate::json_file;
use std::{collections::BTreeMap, io, path::{Path, PathBuf}};
use url::Url;

pub const SMALLEST: u32 = 25;
pub const LARGEST: u32 = 500;

/// The size of each site, in percent. A site that has the usual size is not in it.
pub struct Zooms {
    path: PathBuf,
    sites: BTreeMap<String, u32>,
}

/// The name under which the size of a page is kept. It is the same with and without encryption, and with and without "www".
pub fn zoomed_as(url: &Url) -> Option<&str> {
    let host = url.host_str().filter(|_| matches!(url.scheme(), "http" | "https"))?;
    Some(host.strip_prefix("www.").unwrap_or(host))
}

/// The size after one step, or none for the usual one.
pub fn step(now: f64, factor: f64, usual: u32) -> Option<u32> {
    let next = ((now * factor * 100.0).round() as u32).clamp(SMALLEST, LARGEST);
    (factor != 0.0 && next != usual).then_some(next)
}

impl Zooms {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("zoom.json");
        let mut sites: BTreeMap<String, u32> = json_file::load(&path)?;
        sites.retain(|_, size| (SMALLEST..=LARGEST).contains(size));
        Ok(Self { path, sites })
    }

    pub fn of(&self, page: Option<&Url>) -> Option<u32> {
        self.sites.get(zoomed_as(page?)?).copied()
    }

    /// Without a size the site goes back to the usual one.
    pub fn set(&mut self, page: &Url, size: Option<u32>) -> io::Result<()> {
        let Some(site) = zoomed_as(page) else { return Ok(()) };
        let before = match size {
            Some(size) => self.sites.insert(site.to_owned(), size.clamp(SMALLEST, LARGEST)),
            None => self.sites.remove(site),
        };
        if before == size { Ok(()) } else { json_file::save(&self.path, &self.sites) }
    }
}
