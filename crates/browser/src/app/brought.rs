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
    /// The browsers that were chosen in the installer.
    named: Vec<String>,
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
    settings: bool,
    #[serde(default)]
    addresses: bool,
    #[serde(default)]
    extensions: bool,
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
        if !self.settings { load.preferences = Default::default(); }
        if !self.addresses { load.addresses.clear(); }
        if !self.extensions { load.extensions.clear(); }
        if !self.addresses { load.warnings.clear(); }
    }
}

/// The places in a profile that things are brought to.
struct Shelves<'a> {
    favorites: &'a mut FavoritesStore,
    history: &'a mut HistoryStore,
    groups: &'a mut SavedGroups,
    settings: &'a mut SettingsStore,
    look: &'a mut Look,
    forms: &'a mut browser_core::form_fill::Forms,
    extensions: &'a mut Vec<crate::extensions::Extension>,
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
        let (mut preferences, mut skipped) = self.settings.bring_preferences(&load.preferences)?;
        if let Some(value) = load.preferences.bookmarks_bar {
            if self.look.bookmarks_bar == Look::default().bookmarks_bar && self.look.bookmarks_bar != value {
                preferences.push(browser_core::migration::Change { key: "look.bookmarks_bar".into(), before: json!(self.look.bookmarks_bar), after: json!(value) });
                self.look.bookmarks_bar = value; self.look.save(dir)?;
            } else { skipped += 1; }
        }
        let mut known: HashSet<String> = self.forms.addresses().iter().filter_map(|a| crate::seal::open(&a.sealed)).collect();
        let mut sealed = Vec::new();
        for address in load.addresses {
            let text = serde_json::to_string(&address)?;
            if !known.insert(text.clone()) { skipped += 1; continue }
            sealed.push(crate::seal::seal(&text).ok_or_else(|| std::io::Error::other("Windows could not protect an imported address."))?);
        }
        let asked_addresses = sealed.len();
        let addresses = self.forms.bring_addresses(sealed)?;
        skipped += asked_addresses - addresses.len();
        let mut extensions = Vec::new();
        let mut warnings = load.warnings;
        for prepared in load.ready_extensions {
            if self.extensions.iter().any(|e| e.source_id == prepared.source_id || prepared.source_id.strip_prefix("chromium:") == Some(e.id.as_str())) { skipped += 1; continue }
            match crate::extensions::import_prepared(dir, &prepared) {
                Ok(extension) => {
                    extensions.push(extension.source_id.clone()); self.extensions.push(extension);
                    json_file::save(&crate::extensions::list_file(dir), &self.extensions)?;
                }
                Err(_) => { skipped += 1; warnings.push("An extension package could not be saved.".into()); }
            }
        }
        let batch = Batch { at, from, already: asked - bookmarks.len(), bookmarks, visits, groups, addresses, extensions, preferences, skipped, warnings };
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

    /// Whether there is still something to offer: nothing was ever brought into this profile.
    pub(super) fn never_brought(&self) -> bool {
        self.can_bring() && Batches::load(&self.data_dir).unwrap_or_default().0.is_empty()
    }

    /// The installer asked for these browsers. Each import can be taken out again on the page that opens.
    pub fn bring_later(&mut self, named: Vec<String>) {
        self.bringing.named = named;
    }

    pub(super) fn bring_as_asked(&mut self, window: WindowId) {
        if !self.bringing.named.is_empty() && self.can_bring() {
            self.settings_at(window, "bring");
            self.bring_look();
        }
    }

    pub(super) fn send_bringing(&mut self) {
        let batches: Vec<_> = Batches::load(&self.data_dir).unwrap_or_default().0.iter().map(describe).collect();
        let message = json!({ "type": "bring", "can": self.can_bring(), "busy": self.bringing.busy, "done": self.bringing.done, "batches": batches,
            "sources": self.bringing.sources.as_ref().map(|list| list.iter().map(|s| json!({ "browser": tr(s.browser), "profile": s.profile, "bookmarks": s.bookmarks, "visits": s.visits, "tabs": s.tabs, "passwords": s.passwords, "settings": s.settings, "addresses": s.addresses, "extensions": s.extensions, "held": s.held })).collect::<Vec<_>>()) });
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
        let named = std::mem::take(&mut self.bringing.named);
        let pick: Vec<usize> = self.bringing.sources.iter().flatten().enumerate().filter(|(_, s)| named.iter().any(|n| n == s.browser)).map(|(i, _)| i).collect();
        if !pick.is_empty() {
            return self.bring_in_from(Wanted { pick, apart: false, bookmarks: true, visits: true, tabs: true, settings: true, addresses: true, extensions: true, leave_out: String::new() });
        }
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
                load.prepare_extensions(&spare);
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
        let batch = Shelves { favorites: &mut self.favorites, history: &mut self.history, groups: &mut self.saved_groups, settings: &mut self.settings, look: &mut self.look, forms: &mut self.forms, extensions: &mut self.extensions }.fill(&dir, from, load, site::now())?;
        self.apply_theme();
        for tab in self.windows.iter().flat_map(|w| &w.tabs) { tab.set_zoom(self.zooms.of(tab.committed.as_ref()).unwrap_or(self.settings.zoom())); }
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
            let (mut settings, mut look, mut forms, mut extensions) = (SettingsStore::open(&dir)?, Look::load(&dir)?, browser_core::form_fill::Forms::open(&dir)?, crate::extensions::load(&dir)?);
            Shelves { favorites: &mut favorites, history: &mut history, groups: &mut groups, settings: &mut settings, look: &mut look, forms: &mut forms, extensions: &mut extensions }.fill(&dir, from, load, site::now()).map(Some)
        })();
        (name, filled)
    }

    /// A password export belongs to the chosen source profile, including when each source gets its own profile.
    pub(super) fn bring_passwords(&mut self, window: WindowId, source: usize, apart: bool, leave_out: &str) {
        if !self.can_bring() || self.bringing.busy { return }
        let Some(source) = self.bringing.sources.as_ref().and_then(|s| s.get(source)).cloned() else { return };
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let Some(file) = window::choose(hwnd, "Choose the file with your passwords", Some(("Passwords (*.csv)", "*.csv"))) else { return };
        // Only the file explicitly chosen by the person is read. No browser vaults or session keys.
        let read = (|| {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(&file)?.take(20 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
            if bytes.len() > 20 * 1024 * 1024 { return Err(std::io::Error::other("The password file is too large.")) }
            String::from_utf8(bytes).map_err(|_| std::io::Error::other("The password file is not UTF-8."))
        })();
        let text = match read { Ok(text) => text, Err(e) => { self.check(Err(e)); return } };
        let out = sites_in(leave_out);
        let found: Vec<_> = browser_core::passwords::read_csv(&text).into_iter().filter(|(site, ..)| !is_left_out(site, &out)).collect();
        if found.is_empty() {
            return self.notice(window, "No passwords were found in that file. It should be the CSV file that your other browser exports.");
        }
        let sealed: std::io::Result<Vec<_>> = found.into_iter().map(|(site, user, secret)| {
            crate::seal::seal(&secret).map(|sealed| (site, user, sealed)).ok_or_else(|| std::io::Error::other("Windows could not protect an imported password."))
        }).collect();
        let sealed = match sealed { Ok(sealed) => sealed, Err(e) => { self.check(Err(e)); return } };
        let (name, dir) = if apart {
            let from = format!("{} \u{b7} {}", tr(source.browser), source.profile);
            let (name, ready) = self.put_apart(&source, from, Load::default());
            match ready {
                Err(e) => { self.check(Err(e)); return }
                Ok(None) => return self.notice(window, "This profile is open. Close its windows, then try again."),
                Ok(Some(_)) => {}
            }
            let made: HashMap<String, String> = json_file::load(&self.root.join("brought-profiles.json")).unwrap_or_default();
            let Some(dir) = made.get(&source.key()).and_then(|id| self.profiles.folder(&self.root, id)) else { return };
            (name, dir)
        } else {
            (self.profiles.get(&self.person).map(|p| p.name.clone()).unwrap_or_default(), self.data_dir.clone())
        };
        let result = if dir == self.data_dir {
            self.passwords.bring_all(sealed, site::now())
        } else {
            browser_core::passwords::Passwords::open(&dir).and_then(|mut passwords| passwords.bring_all(sealed, site::now()))
        };
        match result {
            Ok((added, skipped)) => self.notice(window, &say!("Passwords imported into {0}: {1}. Already saved or skipped: {2}. Delete the CSV file after importing; anyone can read it.", name, added, skipped)),
            Err(e) => self.check(Err(e)),
        }
        self.send_passwords(window);
        self.send_bringing();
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
                    .and_then(|()| batch.groups.iter().try_for_each(|id| self.saved_groups.remove(*id)))
                    .and_then(|()| self.forms.remove_addresses(&batch.addresses))
                    .and_then(|()| self.settings.undo_preferences(&batch.preferences));
                self.check(removed);
                for change in &batch.preferences {
                    if change.key == "look.bookmarks_bar" && json!(self.look.bookmarks_bar) == change.after {
                        if let Some(value) = change.before.as_bool() { self.look.bookmarks_bar = value; self.save_look(); }
                    }
                }
                let remove: Vec<_> = self.extensions.iter().filter(|e| e.pending && batch.extensions.contains(&e.source_id)).map(|e| e.folder.clone()).collect();
                self.extensions.retain(|e| !remove.contains(&e.folder));
                let saved = json_file::save(&crate::extensions::list_file(&self.data_dir), &self.extensions); self.check(saved);
                for folder in remove { crate::extensions::throw_away(&self.data_dir, &folder); }
                self.apply_theme();
                self.bringing.done.clear();
                self.brought_changed();
                self.notice(window, "Taken out again. What was here before is still here.");
            }
            Ok(None) => {}
            Err(e) => self.check(Err(e)),
        }
        self.send_bringing();
    }

    pub(super) fn brought_changed(&mut self) {
        self.send_bookmarks();
        for id in self.windows.iter().filter(|w| w.tabs.iter().any(|t| t.view == View::Start)).map(|w| w.id).collect::<Vec<_>>() {
            self.send_home(id);
        }
        self.refresh();
    }
}

fn describe(batch: &Batch) -> serde_json::Value {
    json!({ "at": batch.at, "from": batch.from, "bookmarks": batch.bookmarks.len(), "visits": batch.visits.len(), "groups": batch.groups.len(), "already": batch.already, "addresses": batch.addresses.len(), "extensions": batch.extensions.len(), "settings": batch.preferences.len(), "skipped": batch.skipped, "warnings": batch.warnings.iter().map(|w| tr(w)).collect::<Vec<_>>() })
}
