//! Taking a group of tabs to another profile, or a copy of it.

use super::*;
use browser_core::json_file;

/// A group that is open in a window, or one that is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Open(usize),
    Kept(usize),
}

/// The file in which a group waits for the profile it goes to.
const FILE: &str = "arriving-group.json";
const MOST_TABS: usize = 500;
/// More profiles than this get a list of their own.
const IN_THE_MENU: usize = 2;

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Carried {
    name: String,
    color: String,
    tabs: Vec<String>,
}

fn goes_along(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

impl Carried {
    pub(super) fn send(&self, folder: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        json_file::save(&folder.join(FILE), self)
    }
}

impl App {
    /// The lines of a group's menu that take it to another profile.
    pub(super) fn carry_lines(&self, private: bool) -> Vec<Vec<serde_json::Value>> {
        let others: Vec<_> = self.profiles.list.iter().enumerate().filter(|(_, p)| p.id != self.person).collect();
        if private || self.is_guest() || others.is_empty() {
            return Vec::new();
        }
        if others.len() > IN_THE_MENU {
            return vec![vec![line(40_000, "people", "Move to another profile"), line(40_001, "copy", "Copy to another profile")]];
        }
        let to = |first: usize, wish: &str| -> Vec<serde_json::Value> { others.iter().map(|(i, p)| json!({ "id": first + i, "face": [p.name, p.color], "label": say!(wish, p.name) })).collect() };
        vec![to(20_000, "Move to {0}"), to(30_000, "Copy to {0}")]
    }

    pub(super) fn carry_chosen(&mut self, window: WindowId, which: Which, id: usize, anchor: Anchor) {
        if let 40_000 | 40_001 = id {
            let copy = id == 40_001;
            let rows: Vec<_> = self.profiles.list.iter().enumerate().filter(|(_, p)| p.id != self.person).map(|(i, p)| json!({ "id": i, "face": [p.name, p.color], "label": p.name })).collect();
            let title = tr(if copy { "Copy to another profile" } else { "Move to another profile" });
            return self.open_popup(window, anchor, Kind::Carry(which, copy), json!({ "type": "menu", "title": title, "groups": [rows] }));
        }
        let (at, copy) = if id >= 30_000 { (id - 30_000, true) } else { (id - 20_000, false) };
        if let Some(person) = self.profiles.list.get(at).map(|p| p.id.clone()) {
            self.switch_with(window, &person, None, Some((which, copy)), None);
        }
    }

    /// Where a kept group is open, or the open one itself.
    fn open_place(&self, which: Which) -> Option<(WindowId, usize)> {
        match which {
            Which::Open(group) => self.windows.iter().find(|w| !w.private && w.groups.iter().any(|(id, _)| *id == group)).map(|w| (w.id, group)),
            Which::Kept(kept) => self.place_of(kept),
        }
    }

    pub(super) fn carried(&self, which: Which) -> Option<Carried> {
        let carried = match (self.open_place(which), which) {
            (Some((window, group)), _) => {
                let w = self.windows.iter().find(|w| w.id == window)?;
                let g = &w.groups.iter().find(|(id, _)| *id == group)?.1;
                let tabs = w.tabs.iter().filter(|t| t.group == Some(group)).filter_map(Tab::page).filter(|u| goes_along(u)).map(Url::to_string).collect();
                Carried { name: g.name.clone(), color: g.color.clone(), tabs }
            }
            (None, Which::Kept(kept)) => {
                let g = self.saved_groups.get(kept)?;
                Carried { name: g.name.clone(), color: g.color.clone(), tabs: g.tabs.iter().filter(|t| Url::parse(&t.url).is_ok_and(|u| goes_along(&u))).map(|t| t.url.clone()).collect() }
            }
            (None, Which::Open(_)) => return None,
        };
        (!carried.tabs.is_empty() && carried.tabs.len() <= MOST_TABS).then_some(carried)
    }

    /// It is there now, so it goes away here. Pages of Dust's own stay, as they did not go along.
    pub(super) fn group_left(&mut self, which: Which) {
        let place = self.open_place(which);
        let mut kept = if let Which::Kept(kept) = which { Some(kept) } else { None };
        if let Some((window, group)) = place {
            if let Some(w) = self.window(window) {
                kept = kept.or(w.groups.iter().find(|(id, _)| *id == group).and_then(|(_, g)| g.saved));
                w.tabs.iter_mut().filter(|t| t.group == Some(group) && t.page().is_some_and(|u| !goes_along(u))).for_each(|t| t.group = None);
            }
            self.close_group(window, group);
        }
        if let Some(kept) = kept {
            let saved = self.saved_groups.remove(kept);
            self.check(saved);
        }
    }

    /// Opens the group that another profile sent. Only the page in front is loaded.
    pub(super) fn group_arrived(&mut self, window: WindowId) {
        let Some(folder) = self.profiles.folder(&self.root, &self.person) else { return };
        let path = folder.join(FILE);
        let carried: Carried = json_file::load(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        let urls: Vec<Url> = carried.tabs.iter().take(MOST_TABS).filter_map(|u| Url::parse(u).ok()).filter(goes_along).collect::<Vec<Url>>();
        if urls.is_empty() {
            return self.notice(window, "The group couldn't be opened.");
        }
        let (group, ids): (usize, Vec<TabId>) = (self.id(), urls.iter().map(|_| self.id()).collect());
        let Some(w) = self.window(window) else { return };
        // A new tab page that was only there because nothing else was.
        let alone = w.tabs.len() == 1;
        let empty = w.tab().filter(|t| t.view == View::Start && t.committed.is_none() && !t.pinned && t.group.is_none() && alone).map(|t| t.id);
        w.groups.push((group, Group::new(&carried.name, &carried.color)));
        for (id, url) in ids.iter().zip(urls) {
            let policy = w.policy.for_another_tab();
            let mut tab = Tab::new(*id, Some(url), policy);
            tab.group = Some(group);
            w.tabs.push(tab);
        }
        Self::settle_groups(w);
        self.select(window, ids[0]);
        if let Some(empty) = empty {
            self.close_tab(empty);
        }
    }
}
