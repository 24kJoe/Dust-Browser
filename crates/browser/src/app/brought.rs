//! Brings bookmarks, history and open tabs in from other browsers, into this profile or each into one of its own, and takes them back.

use super::*;
use crate::bring::{self, Load, Source};
use browser_core::bring::{Batch, Batches, Mark, is_left_out, sites_in};

/// What the settings show about it.
#[derive(Default)]
pub(super) struct Bringing {
    sources: Option<Vec<Source>>,
    busy: bool,
    done: Vec<serde_json::Value>,
}

/// What somebody chose to bring in.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Wanted {
    /// Places in the list of what was found.
    pick: Vec<usize>,
    /// Whether each gets a profile of its own.
    apart: bool,
    bookmarks: bool,
    visits: bool,
    tabs: bool,
    #[serde(default)]
    leave_out: String,
}

impl Wanted {
    fn trim(&self, load: &mut Load) {
        let out = sites_in(&self.leave_out);
        load.bookmarks.retain(|m| self.bookmarks && !is_left_out(&m.page.url, &out));
        load.visits.retain(|p| self.visits && !is_left_out(&p.url, &out));
        // A tab keeps the number of its group, so the groups stay as they are.
        load.open.tabs.retain(|t| self.tabs && !is_left_out(&t.url, &out));
    }
}

/// The places in a profile that things are brought to.
struct Shelves<'a> {
    favorites: &'a mut FavoritesStore,
    history: &'a mut HistoryStore,
    groups: &'a mut SavedGroups,
}

impl Shelves<'_> {
    fn fill(self, dir: &std::path::Path, from: String, load: Load, at: u64) -> std::io::Result<Batch> {
        let asked = load.bookmarks.len();
        let pages = load.bookmarks.into_iter().map(Mark::into_page).collect();
        let bookmarks = self.favorites.bring(pages)?;
        let visits = self.history.bring(load.visits)?;
        let mut groups = Vec::new();
        for (name, color, tabs) in load.open.into_groups(&say!("Tabs from {0}", from)) {
            // The same tabs brought in again would only be a second group like the first.
            if !self.groups.all().iter().any(|g| g.name == name && g.tabs.len() == tabs.len() && g.tabs.iter().zip(&tabs).all(|(a, b)| a.url == b.url)) {
                groups.push(self.groups.keep(None, &name, &color, tabs)?);
            }
        }
        let batch = Batch { at, from, already: asked - bookmarks.len(), bookmarks, visits, groups };
        if !batch.is_empty() {
            Batches::add(dir, batch.clone())?;
        }
        Ok(batch)
    }
}

impl App {
    /// A guest leaves nothing behind, so there is nowhere to bring anything to.
    fn can_bring(&self) -> bool {
        !self.is_guest()
    }

    pub(super) fn send_bringing(&mut self) {
        let batches: Vec<_> = Batches::load(&self.data_dir).unwrap_or_default().0.iter().map(describe).collect();
        let message = json!({ "type": "bring", "can": self.can_bring(), "busy": self.bringing.busy, "done": self.bringing.done, "batches": batches,
            "sources": self.bringing.sources.as_ref().map(|list| list.iter().map(|s| json!({ "browser": tr(s.browser), "profile": s.profile, "bookmarks": s.bookmarks, "visits": s.visits, "tabs": s.tabs, "held": s.held })).collect::<Vec<_>>()) });
        self.windows.iter().for_each(|w| w.send(&message));
    }

    /// Looks for other browsers. That reads every profile, so it happens beside the program.
    pub(super) fn bring_look(&mut self) {
        if !self.bringing.busy && self.can_bring() {
            self.bringing.busy = true;
            let (spare, to) = (self.data_dir.clone(), dispatcher().0 as isize);
            std::thread::spawn(move || {
                bring::tidy(&spare);
                tell_from_afar(to, Distant::Browsers(bring::find(&spare)));
            });
        }
        self.send_bringing();
    }

    pub(super) fn browsers_found(&mut self, found: Vec<Source>) {
        (self.bringing.sources, self.bringing.busy) = (Some(found), false);
        self.send_bringing();
    }

    pub(super) fn bring_in_from(&mut self, wanted: Wanted) {
        let picked: Vec<Source> = self.bringing.sources.iter().flatten().enumerate().filter(|(i, _)| wanted.pick.contains(i)).map(|(_, s)| s.clone()).collect();
        if self.bringing.busy || picked.is_empty() || !self.can_bring() {
            return;
        }
        self.bringing.busy = true;
        self.bringing.done.clear();
        let (spare, to) = (self.data_dir.clone(), dispatcher().0 as isize);
        std::thread::spawn(move || {
            let loads = picked.into_iter().map(|source| {
                let mut load = source.read(&spare);
                wanted.trim(&mut load);
                (source, load)
            }).collect();
            tell_from_afar(to, Distant::Loads { loads, apart: wanted.apart });
        });
        self.send_bringing();
    }

    pub(super) fn loads_came(&mut self, loads: Vec<(Source, Load)>, apart: bool) {
        self.bringing.busy = false;
        for (source, load) in loads {
            let from = format!("{} \u{b7} {}", tr(source.browser), source.profile);
            let (name, result) = if apart { self.put_apart(&source, from.clone(), load) } else { (String::new(), self.put_here(from.clone(), load).map(Some)) };
            let said = match result {
                Ok(Some(batch)) => json!({ "from": from, "to": name, "batch": describe(&batch) }),
                Ok(None) => json!({ "from": from, "to": name, "open": true }),
                Err(e) => { self.check(Err(e)); continue }
            };
            self.bringing.done.push(said);
        }
        self.send_bringing();
    }

    fn put_here(&mut self, from: String, load: Load) -> std::io::Result<Batch> {
        let dir = self.data_dir.clone();
        let batch = Shelves { favorites: &mut self.favorites, history: &mut self.history, groups: &mut self.saved_groups }.fill(&dir, from, load, site::now())?;
        self.brought_changed();
        Ok(batch)
    }

    /// A profile made for the same source before is used again. None if its Dust is open: that would write over what is put there.
    fn put_apart(&mut self, source: &Source, from: String, load: Load) -> (String, std::io::Result<Option<Batch>>) {
        self.reload_profiles();
        let file = self.root.join("brought-profiles.json");
        let mut made: HashMap<String, String> = json_file::load(&file).unwrap_or_default();
        let known = made.get(&source.key()).filter(|id| self.profiles.get(id).is_some()).cloned();
        let id = match known {
            Some(id) => id,
            None => {
                let color = GROUP_COLORS[1 + self.profiles.list.len() % (GROUP_COLORS.len() - 1)];
                let Some(id) = self.change_profiles(|p| p.add(&source.profile, color)) else { return (String::new(), Ok(None)) };
                made.insert(source.key(), id.clone());
                if let Err(e) = json_file::save(&file, &made) {
                    return (String::new(), Err(e));
                }
                id
            }
        };
        let name = self.profiles.get(&id).map(|p| p.name.clone()).unwrap_or_default();
        if id == self.person {
            return (name, self.put_here(from, load).map(Some));
        }
        let Some(dir) = self.profiles.folder(&self.root, &id) else { return (name, Ok(None)) };
        if crate::dispatcher_of(&dir).and_then(window::seen_of).is_some() || !crate::close_fully(&dir) {
            return (name, Ok(None));
        }
        let filled = (|| {
            let (mut favorites, mut history, mut groups) = (FavoritesStore::open(&dir)?, HistoryStore::open(&dir)?, SavedGroups::open(&dir)?);
            Shelves { favorites: &mut favorites, history: &mut history, groups: &mut groups }.fill(&dir, from, load, site::now()).map(Some)
        })();
        (name, filled)
    }

    /// Bookmarks from a file that any browser can write.
    pub(super) fn bring_file(&mut self, window: WindowId) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd).filter(|_| self.can_bring()) else { return };
        let Some(file) = window::choose(hwnd, "Choose the file with your bookmarks", Some(("Bookmarks (*.html)", "*.html;*.htm"))) else { return };
        let text = std::fs::read(&file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
        let bookmarks = browser_core::bring::html_bookmarks(&text);
        if bookmarks.is_empty() {
            return self.notice(window, "No bookmarks were found in that file. It should be the HTML file that your other browser exports.");
        }
        let from = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.bringing.done.clear();
        match self.put_here(from.clone(), Load { bookmarks, ..Load::default() }) {
            Ok(batch) => self.bringing.done.push(json!({ "from": from, "to": "", "batch": describe(&batch) })),
            Err(e) => self.check(Err(e)),
        }
        self.send_bringing();
    }

    /// Takes away what came in with one import, and nothing else.
    pub(super) fn bring_undo(&mut self, window: WindowId, at: u64, from: &str) {
        let taken = Batches::take(&self.data_dir, at, from);
        match taken {
            Ok(Some(batch)) => {
                let removed = self.favorites.take_back(&batch.bookmarks).and_then(|()| self.history.take_back(&batch.visits))
                    .and_then(|()| batch.groups.iter().try_for_each(|id| self.saved_groups.remove(*id)));
                self.check(removed);
                self.bringing.done.clear();
                self.brought_changed();
                self.notice(window, "Taken out again. What was here before is still here.");
            }
            Ok(None) => {}
            Err(e) => self.check(Err(e)),
        }
        self.send_bringing();
    }

    fn brought_changed(&mut self) {
        self.send_bookmarks();
        for id in self.windows.iter().filter(|w| w.tabs.iter().any(|t| t.view == View::Start)).map(|w| w.id).collect::<Vec<_>>() {
            self.send_home(id);
        }
        self.refresh();
    }
}

fn describe(batch: &Batch) -> serde_json::Value {
    json!({ "at": batch.at, "from": batch.from, "bookmarks": batch.bookmarks.len(), "visits": batch.visits.len(), "groups": batch.groups.len(), "already": batch.already })
}
