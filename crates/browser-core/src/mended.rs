//! Sites that did not work while advertisements were stopped, and how Dust blocks on them since.

use crate::json_file;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io, path::{Path, PathBuf}};

/// After this the usual way is tried again: sites and lists change.
const KEPT_SECONDS: u64 = 14 * 24 * 60 * 60;
const MOST: usize = 500;

/// How gently Dust blocks on a site.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Ease {
    #[default]
    Usual,
    /// Only advertisements are stopped. Nothing is hidden, no script is changed, and what counts visits may load.
    Gentle,
    /// Everything may load. Unwanted windows and pages are still kept away.
    Loose,
    /// Neither helped, so blocking is not the reason.
    Hopeless,
}

/// What is wrong with a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Broken {
    /// It shows nothing.
    Empty,
    /// Its film cannot be played.
    Film,
    /// It shows nothing but the wish to switch the blocker off.
    Wall,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Entry {
    ease: Ease,
    at: u64,
}

#[derive(Default)]
pub struct Mended {
    path: Option<PathBuf>,
    list: HashMap<String, Entry>,
}

impl Mended {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("mended.json");
        Ok(Self { list: json_file::load(&path)?, path: Some(path) })
    }

    pub fn all(&self, now: u64) -> HashMap<String, Ease> {
        self.list.iter().filter(|(_, e)| now.saturating_sub(e.at) < KEPT_SECONDS).map(|(site, e)| (site.clone(), e.ease)).collect()
    }

    /// Hears that a page of this site is broken. Says how to go on, and nothing when it is no use to load the page again.
    /// A site that only wants its advertisements back never gets them that way.
    pub fn broke(&mut self, site: &str, why: Broken, now: u64) -> Option<Ease> {
        let before = self.list.get(site).filter(|e| now.saturating_sub(e.at) < KEPT_SECONDS).map_or(Ease::Usual, |e| e.ease);
        let next = match (before, why) {
            (Ease::Usual, _) => Ease::Gentle,
            (Ease::Gentle, Broken::Empty | Broken::Film) => Ease::Loose,
            (Ease::Gentle, Broken::Wall) | (Ease::Loose, _) => Ease::Hopeless,
            (Ease::Hopeless, _) => return None,
        };
        if self.list.len() >= MOST {
            self.list.retain(|_, e| now.saturating_sub(e.at) < KEPT_SECONDS / 4);
        }
        self.list.insert(site.to_owned(), Entry { ease: next, at: now });
        (next != Ease::Hopeless).then_some(next)
    }

    /// Clearing the history also forgets on which sites something was wrong.
    pub fn clear(&mut self) -> io::Result<()> {
        self.list.clear();
        self.save()
    }

    pub fn save(&self) -> io::Result<()> {
        self.path.as_ref().map_or(Ok(()), |p| json_file::save(p, &self.list))
    }
}
