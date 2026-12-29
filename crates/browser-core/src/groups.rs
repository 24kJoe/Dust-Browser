//! Tabs that belong together stay side by side.

use crate::look::short;
use serde::{Deserialize, Serialize};

pub const GROUP_COLORS: [&str; 8] = ["grey", "blue", "red", "yellow", "green", "pink", "purple", "teal"];

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub color: String,
    /// Only its name shows.
    #[serde(default)]
    pub folded: bool,
    /// Put away: not even its name is in the row, only in the bookmarks bar.
    #[serde(default)]
    pub away: bool,
    /// Its number among the kept groups. Private windows keep none.
    #[serde(default)]
    pub saved: Option<usize>,
}

/// One of the names above, or any other color as `#rrggbb`.
pub fn known_color(color: &str) -> Option<String> {
    let own = color.strip_prefix('#').is_some_and(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    (own || GROUP_COLORS.contains(&color)).then(|| color.to_ascii_lowercase())
}

impl Group {
    pub fn new(name: &str, color: &str) -> Self {
        Self { name: short(name, 40), color: known_color(color).unwrap_or_else(|| GROUP_COLORS[0].into()), folded: false, away: false, saved: None }
    }

    /// Whether its tabs are out of sight.
    pub fn hidden(&self) -> bool {
        self.folded || self.away
    }
}

/// The group of a tab that was just moved to this place: the one it was dropped into, or its own if it still touches it.
pub fn after_move<G: Copy + PartialEq>(groups: &[Option<G>], at: usize) -> Option<G> {
    let own = groups.get(at).copied().flatten();
    let left = at.checked_sub(1).and_then(|i| groups[i]);
    let right = groups.get(at + 1).copied().flatten();
    if left.is_some() && left == right {
        return left;
    }
    let alone = groups.iter().filter(|g| **g == own).count() == 1;
    own.filter(|g| alone || left == Some(*g) || right == Some(*g))
}

/// Puts the tabs of each group next to its first one, and leaves everything else in order.
pub fn gather<T, G: Copy + PartialEq>(tabs: &mut Vec<T>, group: impl Fn(&T) -> Option<G>) {
    let mut sorted: Vec<T> = Vec::with_capacity(tabs.len());
    for tab in tabs.drain(..) {
        let last = group(&tab).and_then(|g| sorted.iter().rposition(|t| group(t) == Some(g)));
        sorted.insert(last.map_or(sorted.len(), |i| i + 1), tab);
    }
    *tabs = sorted;
}
