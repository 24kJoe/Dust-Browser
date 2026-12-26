//! The sites on the homepage: adding what is open with one press, and the menu of each.

use super::*;
use browser_core::look::short;

impl App {
    /// What could be put on the homepage without typing anything: what is open, and what is visited often.
    pub(super) fn home_ideas(&self, window: WindowId) -> Vec<serde_json::Value> {
        if self.windows.iter().any(|w| w.id == window && w.private) {
            return Vec::new();
        }
        let own: Vec<&str> = self.sites.all().iter().map(|s| s.url.as_str()).collect();
        let open = self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs).filter(|t| !t.error_page).filter_map(|t| Some(entry(t.page()?, short(&t.title, 60))));
        let mut ideas: Vec<PageEntry> = Vec::new();
        for page in open.chain(self.history.frequent(12, &[])) {
            if !own.contains(&page.url.as_str()) && !ideas.iter().any(|i| i.url == page.url) {
                ideas.push(page);
            }
        }
        ideas.truncate(14);
        ideas.iter().map(|p| json!({ "entry": p, "icon": self.icon_for(&p.url) })).collect()
    }

    /// Puts the page of a tab on the homepage with its name and picture, or takes it off again.
    pub(super) fn tab_to_home(&mut self, window: WindowId, tab: TabId) {
        let Some(t) = self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs).find(|t| t.id == tab) else { return };
        let Some(url) = t.page().cloned() else { return };
        let (name, icon) = (if t.error_page { String::new() } else { short(&t.title, 60) }, t.icon().map(str::to_owned));
        let had = self.sites.all().iter().find(|s| s.url == url.as_str()).map(|s| s.name.clone());
        let text = if let Some(name) = had {
            let saved = self.sites.remove(url.as_str());
            self.check(saved);
            say!("{0} was taken off your homepage.", name)
        } else {
            match self.sites.put(None, &name, &url) {
                Ok(saved) => {
                    self.check(saved);
                    if let (Some(host), Some(icon)) = (url.host_str(), icon) {
                        let saved = self.icons.set(host, &icon);
                        self.check(saved);
                    }
                    say!("{0} is on your homepage now.", self.sites.all().last().map(|s| s.name.clone()).unwrap_or_default())
                }
                Err(why) => tr(why),
            }
        };
        if let Some(w) = self.window(window) {
            w.notice = text;
        }
        let showing: Vec<WindowId> = self.windows.iter().filter(|w| w.tabs.iter().any(|t| t.id == w.active && t.view == View::Start)).map(|w| w.id).collect();
        showing.into_iter().for_each(|w| self.send_home(w));
    }

    pub(super) fn tile_menu(&mut self, window: WindowId, url: String, x: i32, y: i32) {
        if !self.sites.all().iter().any(|s| s.url == url) {
            return;
        }
        let groups = json!([[line(1, "globe", "Open"), line(2, "tab", "Open in new tab"), line(3, "copyLinkLocation", "Copy link")], [line(4, "edit", "Edit"), line(5, "remove", "Remove from homepage")]]);
        self.open_popup(window, Anchor { x, y, side: Side::Start }, Kind::Tile(url), json!({ "type": "menu", "groups": groups }));
    }

    pub(super) fn tile_chosen(&mut self, window: WindowId, url: String, id: usize) {
        match id {
            1 => self.command(window, Command::Open { url }),
            2 => self.command(window, Command::OpenBehind { url }),
            3 => self.copy_link(window, Some(url)),
            4 => {
                let message = self.sites.all().iter().find(|s| s.url == url).map(|s| json!({ "type": "site_edit", "entry": { "url": s.url, "title": s.name }, "picture": s.picture }));
                if let (Some(message), Some(w)) = (message, self.window(window)) {
                    w.send(&message);
                }
            }
            5 => self.command(window, Command::SiteRemove { url }),
            _ => {}
        }
    }
}
