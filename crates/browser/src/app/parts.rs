//! Several tabs beside each other. Every part keeps its living page; the one that is worked in is the active tab.

use super::*;
use browser_core::split::{MOST, Split};
use crate::events::PartsCommand;

/// The room for the line above each part and for the gap between them, before scaling.
const LINE: i32 = 30;
const GAP: i32 = 6;
/// No tab ever has this number, so it stands for the one that is held over the window.
const HELD: TabId = 0;

/// Where a carried tab would go when it is let go now.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Edge {
    pub beside: TabId,
    pub before: bool,
    pub stacked: bool,
}

/// One part on the screen, with the line above its page.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Part {
    pub tab: TabId,
    pub place: RECT,
    pub page: RECT,
}

impl Window {
    /// The tabs that are beside each other right now.
    pub(super) fn split(&self) -> Option<&Split> {
        self.splits.iter().find(|s| s.has(self.active)).filter(|_| self.only.is_none())
    }

    /// The tab next to this one, which stays when this one goes.
    pub(super) fn partner(&self, tab: TabId) -> Option<TabId> {
        let split = self.splits.iter().find(|s| s.has(tab))?;
        let at = split.tabs.iter().position(|t| *t == tab)?;
        split.tabs.get(at + 1).or_else(|| split.tabs.get(at.checked_sub(1)?)).copied()
    }

    pub(super) fn settle_splits(&mut self) {
        let there: Vec<TabId> = self.tabs.iter().filter(|t| !self.is_away(t)).map(|t| t.id).collect();
        self.splits.retain_mut(|s| s.settle(|t| there.contains(&t)));
    }

    /// Divides the room of the page, also for a tab that is held at its edge.
    pub(super) fn divide(&self, room: RECT, from_right: bool) -> Vec<Part> {
        let held = self.edge.map(|edge| with(self.split(), edge, HELD));
        let Some(split) = held.as_ref().or(self.split()) else { return Vec::new() };
        let line = window::scaled(self.hwnd, LINE);
        split.places([room.left, room.top, room.right, room.bottom], window::scaled(self.hwnd, GAP), from_right).into_iter().map(|(tab, [left, top, right, bottom])| Part {
            tab, place: RECT { left, top, right, bottom }, page: RECT { left, top: (top + line).min(bottom), right, bottom },
        }).collect()
    }
}

/// What the parts are with one more tab at this edge.
fn with(split: Option<&Split>, edge: Edge, tab: TabId) -> Split {
    match split {
        Some(split) => {
            let mut split = split.clone();
            split.add(tab, edge.beside, edge.before);
            split
        }
        None => {
            let (first, second) = if edge.before { (tab, edge.beside) } else { (edge.beside, tab) };
            Split { stacked: edge.stacked, ..Split::new(first, second) }
        }
    }
}

impl App {
    /// Puts a tab beside another one of its window, and goes on in it.
    pub(super) fn join(&mut self, window: WindowId, tab: TabId, edge: Edge) {
        let Some(w) = self.window(window).filter(|w| w.only.is_none()) else { return };
        if tab == edge.beside || ![tab, edge.beside].iter().all(|id| w.tabs.iter().any(|t| t.id == *id)) {
            return;
        }
        let at = w.splits.iter().position(|s| s.has(edge.beside));
        if at.is_some_and(|at| w.splits[at].tabs.len() >= MOST && !w.splits[at].has(tab)) {
            return self.notice(window, "Four tabs beside each other are the most. Take one out first.");
        }
        w.splits.iter_mut().for_each(|s| s.tabs.retain(|t| *t != tab));
        let joined = with(at.map(|at| &w.splits[at]), edge, tab);
        match at {
            Some(at) => w.splits[at] = joined,
            None => w.splits.push(joined),
        }
        w.settle_splits();
        self.select(window, tab);
    }

    /// Opens a page, or the homepage, beside the tab that shows.
    pub(super) fn split_open(&mut self, window: WindowId, url: Option<Url>) {
        let Some(w) = self.window(window) else { return };
        let beside = w.active;
        if w.split().is_some_and(|s| s.tabs.len() >= MOST) {
            return self.notice(window, "Four tabs beside each other are the most. Take one out first.");
        }
        self.new_tab(window, url);
        if let Some(tab) = self.window(window).map(|w| w.active).filter(|t| *t != beside) {
            self.join(window, tab, Edge { beside, before: false, stacked: false });
        }
    }

    /// The keys for it: a second part, or back to one page.
    pub(super) fn split_or_not(&mut self, window: WindowId) {
        if self.window(window).is_some_and(|w| w.split().is_some()) {
            self.unsplit(window);
        } else {
            self.split_open(window, None);
        }
    }

    pub(super) fn unsplit(&mut self, window: WindowId) {
        if let Some(w) = self.window(window) {
            let active = w.active;
            w.splits.retain(|s| !s.has(active));
        }
    }

    /// Takes one tab out of its parts. It stays in the row.
    pub(super) fn split_leave(&mut self, tab: TabId) {
        let Some(w) = self.window_of(tab) else { return };
        let (window, partner, was_active) = (w.id, w.partner(tab), w.active == tab);
        w.splits.iter_mut().for_each(|s| if let Some(at) = s.tabs.iter().position(|t| *t == tab) {
            s.tabs.remove(at);
            s.shares.remove(at);
        });
        w.settle_splits();
        if let Some(partner) = partner.filter(|_| was_active) {
            self.select(window, partner);
        }
    }

    pub(super) fn split_turn(&mut self, tab: TabId) {
        if let Some(w) = self.window_of(tab) {
            w.splits.iter_mut().filter(|s| s.has(tab)).for_each(|s| s.stacked = !s.stacked);
        }
    }

    pub(super) fn parts_command(&mut self, id: WindowId, command: PartsCommand) {
        match command {
            PartsCommand::Open => self.split_open(id, None),
            PartsCommand::Shares { shares } => if let Some(w) = self.window(id) {
                let active = w.active;
                w.splits.iter_mut().filter(|s| s.has(active)).for_each(|s| s.share(shares.clone()));
            },
            PartsCommand::Swap { tab, to } => if let Some(w) = self.window(id) {
                w.splits.iter_mut().filter(|s| s.has(tab)).for_each(|s| s.swap(tab, to));
            },
            PartsCommand::Turn => if let Some(tab) = self.window(id).map(|w| w.active) {
                self.split_turn(tab);
            },
            PartsCommand::Leave { tab } => self.split_leave(tab),
            PartsCommand::End => self.unsplit(id),
        }
    }

    /// The keyboard or the mouse went into a part, so that is the one the toolbar is about.
    pub(super) fn part_entered(&mut self, tab: TabId) {
        if let Some(w) = self.window_of(tab).filter(|w| w.active != tab && w.split().is_some_and(|s| s.has(tab))) {
            Self::close_find(w);
            w.active = tab;
        }
    }

    /// The edge of a page that a carried window with one tab is held at.
    pub(super) fn edge_under(&self, id: WindowId, mouse: POINT) -> Option<(WindowId, Edge)> {
        // A group is no page that could stand beside another.
        let carried = self.windows.iter().find(|w| w.id == id && w.in_row() == 1 && self.whole.is_none())?;
        let (behind, at) = window::behind(carried.hwnd, mouse)?;
        let w = self.windows.iter().find(|w| w.hwnd == behind && w.private == carried.private && w.ready && w.fullscreen.is_none() && w.only.is_none())?;
        let room = w.room.filter(|r| (r.left..r.right).contains(&at.x) && (r.top..r.bottom).contains(&at.y))?;
        let rtl = from_right();
        let Some(split) = w.split() else {
            let (x, y) = (f64::from(at.x - room.left) / f64::from(room.right - room.left), f64::from(at.y - room.top) / f64::from(room.bottom - room.top));
            let edge = |before, stacked| Some((w.id, Edge { beside: w.active, before, stacked }));
            return match (x, y) {
                (..0.16, _) => edge(!rtl, false),
                (0.84.., _) => edge(rtl, false),
                (_, 0.84..) => edge(false, true),
                _ => None,
            };
        };
        if split.tabs.len() >= MOST {
            return None;
        }
        // Between and around the parts that are there already.
        split.places([room.left, room.top, room.right, room.bottom], 0, rtl).into_iter().find_map(|(beside, [left, top, right, bottom])| {
            if !(left..right).contains(&at.x) || !(top..bottom).contains(&at.y) {
                return None;
            }
            let far = if split.stacked { f64::from(at.y - top) / f64::from(bottom - top) } else { f64::from(at.x - left) / f64::from(right - left) };
            let before = if far < 0.28 { true } else if far > 0.72 { false } else { return None };
            Some((w.id, Edge { beside, before: before != (rtl && !split.stacked), stacked: split.stacked }))
        })
    }

    /// Makes room at the edge where the carried tab would go, and closes it when it moves on.
    pub(super) fn offer_edge(&mut self, id: WindowId, target: Option<(WindowId, Edge)>) {
        let before = self.edging;
        if before == target {
            return;
        }
        self.edging = target;
        for w in &mut self.windows {
            w.edge = target.filter(|(to, _)| *to == w.id).map(|(_, edge)| edge);
        }
        if before.is_some() != target.is_some() && let Some(w) = self.window(id) {
            window::see_through(w.hwnd, target.is_some());
        }
    }
}
