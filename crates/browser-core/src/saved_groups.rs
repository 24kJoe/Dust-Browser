//! Groups of tabs that are kept, whether they are open or not.

use crate::{groups::Group, json_file};
use serde::{Deserialize, Serialize};
use std::{io, path::{Path, PathBuf}};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedGroup {
    /// Never used again for another group.
    pub id: usize,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub tabs: Vec<SavedTab>,
}

pub struct SavedGroups {
    path: PathBuf,
    list: Vec<SavedGroup>,
    next: usize,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    next: usize,
    list: Vec<SavedGroup>,
}

impl SavedGroups {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("groups.json");
        let mut file: File = json_file::load(&path)?;
        let mut seen = std::collections::HashSet::new();
        file.list.retain(|g| seen.insert(g.id));
        for g in &mut file.list {
            // The file may have been changed by hand.
            let clean = Group::new(&g.name, &g.color);
            (g.name, g.color) = (clean.name, clean.color);
            g.tabs.retain(|t| crate::Url::parse(&t.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") || u.as_str() == crate::stores::HOME || u.scheme() == "dust" && crate::address::own_page(u.as_str()).is_some()));
        }
        let next = file.list.iter().map(|g| g.id + 1).max().unwrap_or(1).max(file.next).max(1);
        Ok(Self { path, list: file.list, next })
    }

    pub fn all(&self) -> &[SavedGroup] {
        &self.list
    }

    pub fn get(&self, id: usize) -> Option<&SavedGroup> {
        self.list.iter().find(|g| g.id == id)
    }

    fn save(&self) -> io::Result<()> {
        json_file::save(&self.path, &File { next: self.next, list: self.list.clone() })
    }

    /// Takes over how an open group looks now, and gives back its number. One that is not known yet is added.
    /// A group whose tabs show no page keeps the pages it had. New titles alone wait for the next change: some pages change theirs every second.
    pub fn keep(&mut self, id: Option<usize>, name: &str, color: &str, mut tabs: Vec<SavedTab>) -> io::Result<usize> {
        let Some(g) = id.and_then(|id| self.list.iter_mut().find(|g| g.id == id)) else {
            let id = self.next;
            self.next += 1;
            self.list.push(SavedGroup { id, name: name.into(), color: color.into(), tabs });
            return self.save().map(|()| id);
        };
        // Tabs that were not loaded yet have no title.
        for t in tabs.iter_mut().filter(|t| t.title.is_empty()) {
            if let Some(old) = g.tabs.iter().find(|o| o.url == t.url) {
                t.title.clone_from(&old.title);
            }
        }
        if tabs.is_empty() {
            tabs.clone_from(&g.tabs);
        }
        let same = g.name == name && g.color == color && g.tabs.len() == tabs.len() && g.tabs.iter().zip(&tabs).all(|(a, b)| a.url == b.url && a.title.is_empty() == b.title.is_empty());
        let id = g.id;
        *g = SavedGroup { id, name: name.into(), color: color.into(), tabs };
        if same { Ok(id) } else { self.save().map(|()| id) }
    }

    pub fn edit(&mut self, id: usize, name: &str, color: &str) -> io::Result<()> {
        let Some(g) = self.list.iter_mut().find(|g| g.id == id) else { return Ok(()) };
        let new = Group::new(name, color);
        (g.name, g.color) = (new.name, new.color);
        self.save()
    }

    pub fn add_tab(&mut self, id: usize, tab: SavedTab) -> io::Result<()> {
        let Some(g) = self.list.iter_mut().find(|g| g.id == id) else { return Ok(()) };
        g.tabs.push(tab);
        self.save()
    }

    pub fn remove(&mut self, id: usize) -> io::Result<()> {
        let before = self.list.len();
        self.list.retain(|g| g.id != id);
        if self.list.len() == before { Ok(()) } else { self.save() }
    }

    /// Moves a group along the bar.
    pub fn place(&mut self, id: usize, to: usize) -> io::Result<()> {
        let Some(at) = self.list.iter().position(|g| g.id == id) else { return Ok(()) };
        let g = self.list.remove(at);
        self.list.insert(to.min(self.list.len()), g);
        self.save()
    }
}
