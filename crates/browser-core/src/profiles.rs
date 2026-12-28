//! Several people, or several sides of one person, each with their own bookmarks, history, passwords and look.
//! The first profile lives where Dust always kept its data; every other one has a folder in "Profiles".

use crate::words;
use crate::{groups::GROUP_COLORS, json_file, look::short};
use serde::{Deserialize, Serialize};
use std::{collections::hash_map::RandomState, fs, hash::BuildHasher, io, path::{Path, PathBuf}};

pub const FIRST: &str = "first";
/// Not on the list: a profile that starts empty every time, and is deleted when it closes.
pub const GUEST: &str = "guest";
const GUEST_FOLDER: &str = ".dust-guest";

pub fn guest_folder(root: &Path) -> PathBuf {
    root.join(GUEST_FOLDER)
}

/// Deletes everything a guest left. The engine may need a moment to let go of its files.
pub fn forget_guest(root: &Path, attempts: u32) -> io::Result<()> {
    let folder = guest_folder(root);
    let mut attempt = 1;
    loop {
        match fs::remove_dir_all(&folder) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                if attempt >= attempts {
                    return Err(e);
                }
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            _ => return Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub color: String,
    /// Whether it stands beside the tabs. The person takes it away there by closing it, and it is back when it is opened.
    #[serde(default)]
    pub open: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    pub list: Vec<Person>,
    /// The one that Dust opens with.
    pub start: String,
}

fn is_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn color(name: &str) -> String {
    GROUP_COLORS.iter().find(|c| **c == name).unwrap_or(&"blue").to_string()
}

impl Profiles {
    pub fn load(root: &Path) -> io::Result<Self> {
        let mut p: Self = json_file::load(&root.join("profiles.json"))?;
        p.list.retain(|x| is_id(&x.id) && x.id != GUEST);
        if p.get(FIRST).is_none() {
            p.list.insert(0, Person { id: FIRST.into(), name: "Me".into(), color: "teal".into(), open: false });
        }
        if p.get(&p.start).is_none() {
            p.start = FIRST.into();
        }
        Ok(p)
    }

    /// Reads the list again first: another profile's Dust may have changed it.
    pub fn change<T>(root: &Path, change: impl FnOnce(&mut Self) -> T) -> io::Result<T> {
        let mut p = Self::load(root)?;
        let result = change(&mut p);
        json_file::save(&root.join("profiles.json"), &p)?;
        Ok(result)
    }

    pub fn get(&self, id: &str) -> Option<&Person> {
        self.list.iter().find(|p| p.id == id)
    }

    pub fn add(&mut self, name: &str, wanted: &str) -> String {
        let id = loop {
            let id = format!("p{:x}", RandomState::new().hash_one(self.list.len()));
            if self.get(&id).is_none() {
                break id;
            }
        };
        let name = Some(short(name, 40)).filter(|n| !n.is_empty()).unwrap_or_else(|| crate::say!("Profile {0}", self.list.len() + 1));
        self.list.push(Person { id: id.clone(), name, color: color(wanted), open: false });
        id
    }

    /// Puts a profile at another place in the row.
    pub fn place(&mut self, id: &str, to: usize) {
        if let Some(from) = self.list.iter().position(|p| p.id == id) {
            let moved = self.list.remove(from);
            self.list.insert(to.min(self.list.len()), moved);
        }
    }

    pub fn set_open(&mut self, id: &str, open: bool) {
        if let Some(p) = self.list.iter_mut().find(|p| p.id == id) {
            p.open = open;
        }
    }

    pub fn edit(&mut self, id: &str, name: &str, wanted: &str) {
        if let Some(p) = self.list.iter_mut().find(|p| p.id == id) {
            let name = short(name, 40);
            if !name.is_empty() {
                p.name = name;
            }
            p.color = color(wanted);
        }
    }

    /// The first profile is called "Me" in the chosen language, until the person gives it a name.
    pub fn named_in_this_language(&self) -> Option<String> {
        let (name, me) = (&self.get(FIRST)?.name, words::tr("Me"));
        (words::means("Me", name) && *name != me).then_some(me)
    }

    pub fn folder(&self, root: &Path, id: &str) -> Option<PathBuf> {
        let known = self.get(id)?;
        Some(if known.id == FIRST { root.to_owned() } else { root.join("Profiles").join(&known.id) })
    }
}

/// Takes a profile off the list and deletes its folder. Only for one that is not open.
pub fn delete(root: &Path, id: &str) -> io::Result<()> {
    let p = Profiles::load(root)?;
    let folder = p.folder(root, id).filter(|_| id != FIRST).ok_or_else(|| io::Error::other("This profile can't be deleted."))?;
    // The data goes first: a list without the profile would leave its passwords behind unseen.
    // The engine lets go of its files a little after its Dust has ended, on a slow computer some seconds after.
    let mut tries = 0;
    while let Err(e) = fs::remove_dir_all(&folder) {
        if e.kind() == io::ErrorKind::NotFound {
            break;
        }
        tries += 1;
        if tries == 40 {
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Profiles::change(root, |p| {
        p.list.retain(|x| x.id != id);
        if p.start == id {
            p.start = FIRST.into();
        }
    })
}
