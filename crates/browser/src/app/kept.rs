//! The groups in the bookmarks bar. They are kept whether they are open or not; an open one is kept as it is now.

use super::*;
use browser_core::{groups::GROUP_COLORS, saved_groups::SavedTab};

fn title(name: &str) -> String {
    if name.is_empty() { tr("Unnamed group") } else { name.to_owned() }
}

/// The one of these that was seen last. One that is showing now counts as that.
fn latest<'a>(tabs: impl Iterator<Item = &'a Tab>) -> Option<TabId> {
    let mut best: Option<&Tab> = None;
    for t in tabs {
        if best.is_none_or(|b| t.core.is_some() && (b.core.is_none() || t.hidden.is_none() && b.hidden.is_some() || t.hidden.zip(b.hidden).is_some_and(|(t, b)| t > b))) {
            best = Some(t);
        }
    }
    best.map(|t| t.id)
}

impl App {
    /// Writes down how the open groups look now.
    pub(super) fn keep_groups(&mut self) {
        let mut seen = HashSet::new();
        let mut failed = None;
        for w in self.windows.iter_mut().filter(|w| !w.private) {
            let tabs = &w.tabs;
            for (id, g) in &mut w.groups {
                let pages = tabs.iter().filter(|t| t.group == Some(*id)).filter_map(|t| Some(SavedTab { url: kept_as(t)?, title: t.title.clone() })).collect();
                match self.saved_groups.keep(g.saved.filter(|s| !seen.contains(s)), &g.name, &g.color, pages) {
                    Ok(number) => {
                        seen.insert(number);
                        g.saved = Some(number);
                    }
                    Err(e) => failed = Some(e),
                }
            }
        }
        if let Some(e) = failed {
            self.check(Err(e));
        }
    }

    pub(super) fn describe_groups(&self, w: &Window) -> Vec<serde_json::Value> {
        self.saved_groups.all().iter().map(|g| {
            let here = w.groups.iter().find(|(_, open)| open.saved == Some(g.id) && !open.away).map(|(id, _)| *id);
            let showing = here.is_some() && w.tabs.iter().any(|t| t.id == w.active && t.group == here);
            json!({ "id": g.id, "name": g.name, "color": g.color, "count": g.tabs.len(), "open": here.is_some(), "showing": showing })
        }).collect()
    }

    /// The window in which this group is open, and its number there. One that is put away counts too.
    pub(super) fn place_of(&self, kept: usize) -> Option<(WindowId, usize)> {
        self.windows.iter().filter(|w| !w.private).find_map(|w| w.groups.iter().find(|(_, g)| g.saved == Some(kept)).map(|(id, _)| (w.id, *id)))
    }

    pub(super) fn press_group(&mut self, window: WindowId, kept: usize) {
        if self.refuses(window) {
            return;
        }
        self.popup.close();
        let showing = self.place_of(kept).filter(|(at, _)| *at == window).filter(|(_, group)| self.window(window).and_then(Window::tab).is_some_and(|t| t.group == Some(*group)));
        match showing {
            Some((_, group)) => self.put_away(window, group),
            None => self.show_group(window, kept),
        }
    }

    /// Opens a group, or goes to where it is open.
    pub(super) fn show_group(&mut self, window: WindowId, kept: usize) {
        if self.refuses(window) || self.window(window).is_none_or(|w| w.private) {
            return;
        }
        let Some((at, group)) = self.place_of(kept).or_else(|| Some((window, self.open_group(window, kept, false)?))) else { return };
        let Some(tab) = self.window(at).and_then(|w| latest(w.tabs.iter().filter(|t| t.group == Some(group)))) else { return };
        if at == window { self.select(at, tab) } else { self.go_to_tab(tab) }
    }

    /// Gives a kept group its tabs again. Only the one that is looked at gets loaded.
    fn open_group(&mut self, window: WindowId, kept: usize, away: bool) -> Option<usize> {
        let g = self.saved_groups.get(kept)?.clone();
        let group = self.id();
        let mut pages: Vec<(Option<Url>, String)> = g.tabs.into_iter().filter_map(|t| Some((Some(Url::parse(&t.url).ok()?).filter(|u| u.as_str() != HOME), t.title))).collect();
        if pages.is_empty() && !away {
            pages.push((None, String::new()));
        }
        let numbered: Vec<_> = pages.into_iter().map(|p| (self.id(), p)).collect();
        let w = self.window(window)?;
        w.groups.push((group, Group { away, saved: Some(kept), ..Group::new(&g.name, &g.color) }));
        for (id, (url, title)) in numbered {
            let mut tab = match url { Some(url) => Tab::restore(id, url, w.policy.for_another_tab()), None => Tab::new(id,None,w.policy.for_another_tab()) };
            (tab.group, tab.title) = (Some(group), title);
            w.tabs.push(tab);
        }
        Some(group)
    }

    /// Takes a group out of the row of tabs. Its pages stay as they are, until it is opened again.
    fn put_away(&mut self, window: WindowId, group: usize) {
        let Some(w) = self.window(window) else { return };
        let Some((_, g)) = w.groups.iter_mut().find(|(id, _)| *id == group) else { return };
        g.away = true;
        self.look_elsewhere(window);
    }

    /// If the tab in front was just put away, shows the one that was seen before it.
    fn look_elsewhere(&mut self, window: WindowId) {
        let Some(w) = self.window(window) else { return };
        if !w.tabs.iter().any(|t| t.id == w.active && w.is_away(t)) {
            return;
        }
        let open = |t: &&Tab| !w.is_away(t) && !w.groups.iter().any(|(id, g)| t.group == Some(*id) && g.folded);
        match latest(w.tabs.iter().filter(open)) {
            Some(tab) => self.select(window, tab),
            None => self.new_tab(window, None),
        }
    }

    /// Closes the tabs of a group. It stays in the bookmarks bar with all of them.
    pub(super) fn close_group(&mut self, window: WindowId, group: usize) {
        let Some(w) = self.window(window) else { return };
        let closing: Vec<TabId> = w.tabs.iter().filter(|t| t.group == Some(group)).map(|t| t.id).collect();
        // First, so that no tab is missing from what is kept when one of them can't be closed.
        w.groups.retain(|(id, _)| *id != group);
        w.tabs.iter_mut().filter(|t| t.group == Some(group)).for_each(|t| t.group = None);
        // The window stays, also when it had nothing else.
        let other = latest(w.tabs.iter().filter(|t| !closing.contains(&t.id) && !w.is_away(t)));
        match other {
            None => self.new_tab(window, None),
            Some(other) if closing.contains(&w.active) => self.select(window, other),
            Some(_) => {}
        }
        closing.into_iter().for_each(|tab| self.close_tab(tab));
    }

    /// Puts a tab into a kept group, open or not.
    pub(super) fn take_tab(&mut self, kept: usize, tab: TabId) {
        let Some((window, only_one)) = self.window_of(tab).filter(|w| !w.private && w.only.is_none()).map(|w| (w.id, w.in_row() == 1)) else { return };
        let Some((at, group)) = self.place_of(kept).or_else(|| Some((window, self.open_group(window, kept, true)?))) else { return };
        if at != window {
            if only_one {
                self.new_tab(window, None);
            }
            self.hand_over(tab, at, true);
        }
        self.set_group(tab, Some(group));
        if let Some((_, g)) = self.window(at).and_then(|w| w.groups.iter_mut().find(|(id, _)| *id == group)) && !g.away {
            g.folded = false;
        }
        self.look_elsewhere(at);
        let name = self.saved_groups.get(kept).map(|g| title(&g.name)).unwrap_or_default();
        self.notice(window, &say!("Added to {0}.", name));
    }

    fn rows(&self, kept: usize, picks: &mut Vec<(usize, Option<usize>)>) -> Vec<serde_json::Value> {
        let Some(g) = self.saved_groups.get(kept) else { return Vec::new() };
        g.tabs.iter().enumerate().map(|(i, t)| {
            picks.push((kept, Some(i)));
            let host = Url::parse(&t.url).map(|u| display_host(&u)).unwrap_or_default();
            json!({ "id": picks.len(), "title": if t.title.is_empty() { &host } else { &t.title }, "detail": host, "image": self.icon_for(&t.url) })
        }).collect()
    }

    /// Shows what is in a group while the mouse rests on it.
    pub(super) fn peek_group(&mut self, window: WindowId, kept: usize, anchor: Anchor) {
        if self.popup.open().is_some() && !self.popup.peeks() {
            return;
        }
        let Some((name, color)) = self.saved_groups.get(kept).map(|g| (title(&g.name), g.color.clone())) else { return };
        let mut picks = Vec::new();
        let rows = self.rows(kept, &mut picks);
        self.open_popup(window, anchor, Kind::Peek(picks), json!({ "type": "peek", "name": name, "color": color, "rows": rows }));
    }

    pub(super) fn list_groups(&mut self, window: WindowId, anchor: Anchor) {
        let mut picks = Vec::new();
        let kept: Vec<_> = self.saved_groups.all().iter().map(|g| (g.id, title(&g.name), g.color.clone())).collect();
        let groups: Vec<_> = kept.into_iter().map(|(id, name, color)| {
            picks.push((id, None));
            let number = picks.len();
            json!({ "id": number, "name": name, "color": color, "tabs": self.rows(id, &mut picks) })
        }).collect();
        self.open_popup(window, anchor, Kind::Groups(picks), json!({ "type": "groups", "groups": groups }));
    }

    pub(super) fn kept_chosen(&mut self, window: WindowId, picks: &[(usize, Option<usize>)], id: usize) {
        let Some((kept, tab)) = id.checked_sub(1).and_then(|i| picks.get(i)).copied() else { return };
        let Some(tab) = tab else { return self.show_group(window, kept) };
        let Some(url) = self.saved_groups.get(kept).and_then(|g| g.tabs.get(tab)).and_then(|t| Url::parse(&t.url).ok()) else { return };
        // The group is open: that tab. It is not: only this page, without the rest.
        let open = self.place_of(kept).and_then(|(at, group)| {
            let w = self.windows.iter().find(|w| w.id == at)?;
            w.tabs.iter().find(|t| t.group == Some(group) && !w.is_away(t) && t.page() == Some(&url)).map(|t| t.id)
        });
        match open {
            Some(tab) => self.go_to_tab(tab),
            None => self.new_tab(window, Some(url)),
        }
    }

    pub(super) fn kept_menu(&mut self, window: WindowId, kept: usize, anchor: Anchor) {
        self.reload_profiles();
        let all = self.saved_groups.all();
        let Some(at) = all.iter().position(|g| g.id == kept) else { return };
        let (g, last) = (&all[at], at + 1 == all.len());
        let open = self.windows.iter().filter(|w| !w.private).any(|w| w.groups.iter().any(|(_, open)| open.saved == Some(kept) && !open.away));
        let mut first = vec![if open { line(2, "fold", "Put away") } else { line(1, "tab", "Open") }];
        if at > 0 {
            first.push(line(3, "back", "Move left"));
        }
        if !last {
            first.push(line(4, "forward", "Move right"));
        }
        let mut groups = vec![first];
        groups.extend(self.carry_lines(self.windows.iter().any(|w| w.id == window && (w.private || w.only.is_some()))));
        groups.push(vec![line(5, "remove", "Delete group")]);
        let content = json!({ "type": "form", "label": tr("Name of the group"), "name": g.name, "color": g.color, "palette": GROUP_COLORS, "groups": groups });
        self.open_popup(window, anchor, Kind::Kept(kept), content);
    }

    pub(super) fn kept_menu_chosen(&mut self, window: WindowId, kept: usize, id: usize, anchor: Anchor) {
        let at = self.saved_groups.all().iter().position(|g| g.id == kept).unwrap_or(0);
        let saved = match id {
            1 => return self.show_group(window, kept),
            2 => {
                if let Some((at, group)) = self.place_of(kept) {
                    self.put_away(at, group);
                }
                return;
            }
            3 => self.saved_groups.place(kept, at.saturating_sub(1)),
            4 => self.saved_groups.place(kept, at + 1),
            5 => {
                let (Some(hwnd), Some(name)) = (self.window(window).map(|w| w.hwnd), self.saved_groups.get(kept).map(|g| title(&g.name))) else { return };
                if !self.ask(hwnd, &say!("Delete \"{0}\" and close its tabs?", name), "Delete group") {
                    return;
                }
                if let Some((at, group)) = self.place_of(kept) {
                    self.close_group(at, group);
                }
                self.saved_groups.remove(kept)
            }
            20_000.. => return self.carry_chosen(window, Which::Kept(kept), id, anchor),
            _ => return,
        };
        self.check(saved);
    }

    pub(super) fn edit_kept(&mut self, kept: usize, name: &str, color: &str) {
        if let Some((at, group)) = self.place_of(kept) && let Some((_, g)) = self.window(at).and_then(|w| w.groups.iter_mut().find(|(id, _)| *id == group)) {
            *g = Group { folded: g.folded, away: g.away, saved: g.saved, ..Group::new(name, color) };
        }
        let saved = self.saved_groups.edit(kept, name, color);
        self.check(saved);
    }
}
