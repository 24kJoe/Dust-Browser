//! Which keys do what. Every profile can have its own.

use browser_core::{json_file, say, words::tr};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{cell::{Cell, RefCell}, collections::BTreeMap, io, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    NewTab, CloseTab, ReopenTab, NextTab, PreviousTab, Tab(usize), LastTab, MoveTabLeft, MoveTabRight,
    NewWindow, PrivateWindow, CloseWindow, FullScreen, FocusMode, SearchTabs, SplitView, Reader, Menu,
    FocusAddress, Search, Home, Reload, HardReload, Stop, Back, Forward,
    Find, FindNext, FindPrevious, Print, SavePage, DevTools,
    Favorite, Favorites, History, Downloads, ClearData, Help, Settings,
    ZoomIn, ZoomOut, ZoomReset, NextProfile, Profile(usize), TaskManager,
}

impl Shortcut {
    /// Whether holding the keys down does it again.
    pub fn repeats(self) -> bool {
        matches!(self, Self::NextTab | Self::PreviousTab | Self::ZoomIn | Self::ZoomOut | Self::FindNext | Self::FindPrevious
            | Self::MoveTabLeft | Self::MoveTabRight)
    }

    /// Websites use these keys themselves, so a page that has the keyboard gets them first.
    pub fn belongs_to_page(self) -> bool {
        matches!(self, Self::Search | Self::Print | Self::DevTools)
    }
}

/// What the person can give other keys: its name in the file, what it does, and the keys it has at first.
type Action = (&'static str, &'static str, &'static str, Shortcut, &'static [&'static str]);
const ACTIONS: [Action; 40] = {
    use Shortcut::*;
    const TABS: &str = "Tabs and windows";
    const PAGE: &str = "Pages";
    const DUST: &str = "Dust";
    [
        ("new_tab", "New tab", TABS, NewTab, &["Ctrl+T"]),
        ("close_tab", "Close tab", TABS, CloseTab, &["Ctrl+W", "Ctrl+F4"]),
        ("reopen_tab", "Reopen closed tab", TABS, ReopenTab, &["Ctrl+Shift+T"]),
        ("next_tab", "Next tab", TABS, NextTab, &["Ctrl+Tab", "Ctrl+PageDown"]),
        ("previous_tab", "Previous tab", TABS, PreviousTab, &["Ctrl+Shift+Tab", "Ctrl+PageUp"]),
        ("move_tab_left", "Move tab to the left", TABS, MoveTabLeft, &["Ctrl+Shift+PageUp"]),
        ("move_tab_right", "Move tab to the right", TABS, MoveTabRight, &["Ctrl+Shift+PageDown"]),
        ("search_tabs", "Search tabs", TABS, SearchTabs, &["Ctrl+Shift+A"]),
        ("split_view", "Split view, or back to one page", TABS, SplitView, &["Alt+Shift+N"]),
        ("new_window", "New window", TABS, NewWindow, &["Ctrl+N"]),
        ("private_window", "New private window", TABS, PrivateWindow, &["Ctrl+Shift+N"]),
        ("close_window", "Close window", TABS, CloseWindow, &["Ctrl+Shift+W"]),
        ("next_profile", "Next profile", TABS, NextProfile, &["Ctrl+Shift+M"]),
        ("full_screen", "Full screen", TABS, FullScreen, &["F11"]),
        ("focus_address", "Go to the address bar", PAGE, FocusAddress, &["Ctrl+L", "Alt+D", "F6"]),
        ("search", "Search the web", PAGE, Search, &["Ctrl+K", "Ctrl+E"]),
        ("back", "Back", PAGE, Back, &["Alt+Left"]),
        ("forward", "Forward", PAGE, Forward, &["Alt+Right"]),
        ("home", "Homepage", PAGE, Home, &["Alt+Home"]),
        ("reload", "Reload", PAGE, Reload, &["Ctrl+R", "F5"]),
        ("hard_reload", "Reload everything again", PAGE, HardReload, &["Ctrl+Shift+R", "Ctrl+F5", "Shift+F5"]),
        ("find", "Find in page", PAGE, Find, &["Ctrl+F"]),
        ("find_next", "Next match", PAGE, FindNext, &["Ctrl+G", "F3"]),
        ("find_previous", "Previous match", PAGE, FindPrevious, &["Ctrl+Shift+G", "Shift+F3"]),
        ("reader", "Reader view", PAGE, Reader, &["F9"]),
        ("zoom_in", "Zoom in", PAGE, ZoomIn, &["Ctrl+Plus", "Ctrl+Shift+Plus"]),
        ("zoom_out", "Zoom out", PAGE, ZoomOut, &["Ctrl+Minus"]),
        ("zoom_reset", "Actual size", PAGE, ZoomReset, &["Ctrl+0"]),
        ("print", "Print", PAGE, Print, &["Ctrl+P"]),
        ("save_page", "Save page", PAGE, SavePage, &["Ctrl+S"]),
        ("dev_tools", "Developer tools", PAGE, DevTools, &["F12", "Ctrl+Shift+I", "Ctrl+Shift+J"]),
        ("focus_mode", "Focus on this tab, or leave focus mode", DUST, FocusMode, &["Ctrl+Shift+F"]),
        ("favorite", "Add or remove bookmark", DUST, Favorite, &["Ctrl+D"]),
        ("favorites", "Bookmarks", DUST, Favorites, &["Ctrl+Shift+O"]),
        ("history", "History", DUST, History, &["Ctrl+H"]),
        ("downloads", "Downloads", DUST, Downloads, &["Ctrl+J"]),
        ("clear_data", "Delete browsing data", DUST, ClearData, &["Ctrl+Shift+Del"]),
        ("menu", "Menu", DUST, Menu, &["Alt+F", "F10"]),
        ("settings", "Settings", DUST, Settings, &["Ctrl+,"]),
        ("help", "Keyboard shortcuts", DUST, Help, &["F1"]),
    ]
};
/// Text boxes need these everywhere.
const EDITING: [&str; 9] = ["Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+Y", "Ctrl+A", "Ctrl+Shift+V", "Ctrl+Shift+Z", "Ctrl+Enter"];
const KEYS: [(u32, &str); 19] = [(0x09, "Tab"), (0x08, "Backspace"), (0x20, "Space"), (0x21, "PageUp"), (0x22, "PageDown"), (0x23, "End"), (0x24, "Home"), (0x25, "Left"), (0x26, "Up"), (0x27, "Right"),
    (0x28, "Down"), (0x2D, "Insert"), (0x2E, "Del"), (0xBB, "Plus"), (0xBD, "Minus"), (0xBC, ","), (0xBE, "."), (0xBF, "/"), (0x0D, "Enter")];

thread_local! {
    /// The actions with keys of the person's own, or with none.
    static OWN: RefCell<BTreeMap<String, Vec<String>>> = const { RefCell::new(BTreeMap::new()) };
    /// While new keys are being pressed for the list, they do nothing else.
    static LISTENING: Cell<bool> = const { Cell::new(false) };
}

pub fn listen(on: bool) {
    LISTENING.set(on);
}

/// The person's own keys, for the copy that an account keeps.
pub fn copy() -> Value {
    OWN.with_borrow(|own| json!(own))
}

pub fn take(theirs: &Value, dir: &std::path::Path) -> std::io::Result<()> {
    if let Ok(theirs) = serde_json::from_value::<BTreeMap<String, Vec<String>>>(theirs.clone()) {
        OWN.set(theirs.into_iter().filter(|(name, _)| ACTIONS.iter().any(|a| a.0 == name)).collect());
    }
    save(dir)
}

/// How the keys are called in menus and in the file.
fn called(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    let name = match key {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key)?.to_string(),
        0x60..=0x69 => (key - 0x60).to_string(),
        0x70..=0x7B => format!("F{}", key - 0x6F),
        0x6B => "Plus".into(),
        0x6D => "Minus".into(),
        _ => KEYS.iter().find(|(k, _)| *k == key)?.1.to_owned(),
    };
    Some(format!("{}{}{}{name}", if ctrl { "Ctrl+" } else { "" }, if alt { "Alt+" } else { "" }, if shift { "Shift+" } else { "" }))
}

fn keys_of(own: &BTreeMap<String, Vec<String>>, action: &Action) -> Vec<String> {
    own.get(action.0).cloned().unwrap_or_else(|| action.4.iter().map(|k| (*k).to_owned()).collect())
}

fn owner<'a>(own: &BTreeMap<String, Vec<String>>, keys: &str) -> Option<&'a Action> {
    ACTIONS.iter().find(|a| keys_of(own, a).iter().any(|k| k == keys))
}

/// What these keys do now, with what the person changed.
pub fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Shortcut> {
    // Ctrl+Alt is AltGr, which types characters on many keyboards.
    if LISTENING.get() || ctrl && alt {
        return None;
    }
    OWN.with_borrow(|own| {
        if own.is_empty() {
            return standard(key, ctrl, shift, alt);
        }
        if let Some(action) = called(key, ctrl, shift, alt).and_then(|keys| owner(own, &keys)) {
            return Some(action.3);
        }
        // A few keys belong to no line of the list, such as Ctrl+1 and Escape.
        standard(key, ctrl, shift, alt).filter(|s| !ACTIONS.iter().any(|a| a.3 == *s))
    })
}

/// What to show where these keys are written, which are the ones it has at first.
pub fn hint(keys: &str) -> String {
    OWN.with_borrow(|own| ACTIONS.iter().find(|a| own.contains_key(a.0) && a.4.contains(&keys)).map_or(keys.to_owned(), |a| own[a.0].first().cloned().unwrap_or_default()))
}

/// Everything the interface shows of it.
pub fn describe() -> Value {
    OWN.with_borrow(|own| {
        let hints: BTreeMap<&str, String> = ACTIONS.iter().filter(|a| own.contains_key(a.0)).flat_map(|a| a.4.iter().map(|k| (*k, own[a.0].first().cloned().unwrap_or_default()))).collect();
        let rows: Vec<_> = ACTIONS.iter().map(|a| json!({ "name": a.0, "label": tr(a.1), "group": tr(a.2), "keys": keys_of(own, a), "own": own.contains_key(a.0) })).collect();
        json!({ "type": "keys", "rows": rows, "hints": hints })
    })
}

pub enum Given {
    Yes,
    /// Another line of the list has these keys.
    Taken { keys: String, by: &'static str },
    No(String),
}

/// Gives an action new keys in place of all it had. `take` also takes them from whatever has them.
pub fn give(name: &str, (key, ctrl, shift, alt): (u32, bool, bool, bool), take: bool) -> Given {
    let Some(action) = ACTIONS.iter().find(|a| a.0 == name) else { return Given::No(String::new()) };
    let Some(keys) = called(key, ctrl, shift, alt) else { return Given::No(tr("Dust can't use this key. Try another one.")) };
    if ctrl && alt {
        return Given::No(tr("Ctrl and Alt together type characters on many keyboards. Use one of them."));
    }
    if !ctrl && !alt && !(0x70..=0x7B).contains(&key) {
        return Given::No(tr("Hold Ctrl or Alt as well, or use a key from F1 to F12."));
    }
    if EDITING.contains(&keys.as_str()) || keys == "Alt+F4" || keys == "Alt+Space" || keys == "Alt+Tab" {
        return Given::No(say!("{0} always keeps its usual meaning.", keys));
    }
    OWN.with_borrow_mut(|own| {
        if let Some(other) = owner(own, &keys).filter(|o| o.0 != name) {
            if !take {
                return Given::Taken { keys, by: other.1 };
            }
            let left = keys_of(own, other).into_iter().filter(|k| *k != keys).collect();
            own.insert(other.0.into(), left);
        } else if standard(key, ctrl, shift, alt).is_some_and(|s| !ACTIONS.iter().any(|a| a.3 == s)) {
            return Given::No(if alt { say!("{0} goes to a profile by its place.", keys) } else { say!("{0} goes to a tab by its place.", keys) });
        }
        own.insert(action.0.into(), vec![keys]);
        Given::Yes
    })
}

/// Takes the keys of an action away.
pub fn clear(name: &str) {
    if ACTIONS.iter().any(|a| a.0 == name) {
        OWN.with_borrow_mut(|own| own.insert(name.into(), Vec::new()));
    }
}

/// Gives an action the keys back that it had at first, or all of them. What others were given in the meantime stays theirs.
pub fn reset(name: Option<&str>) {
    OWN.with_borrow_mut(|own| match name {
        None => own.clear(),
        Some(name) => {
            own.remove(name);
            let Some(action) = ACTIONS.iter().find(|a| a.0 == name) else { return };
            let free: Vec<String> = action.4.iter().filter(|k| !ACTIONS.iter().any(|o| o.0 != name && keys_of(own, o).iter().any(|other| other == *k))).map(|k| (*k).to_owned()).collect();
            if free.len() < action.4.len() {
                own.insert(name.into(), free);
            }
        }
    });
}

const FILE: &str = "shortcuts.json";

pub fn load(dir: &Path) -> io::Result<()> {
    let mut own: BTreeMap<String, Vec<String>> = json_file::load(&dir.join(FILE))?;
    own.retain(|name, _| ACTIONS.iter().any(|a| a.0 == name));
    OWN.set(own);
    Ok(())
}

pub fn save(dir: &Path) -> io::Result<()> {
    OWN.with_borrow(|own| json_file::save(&dir.join(FILE), own))
}

/// Maps a Windows virtual key to one of our shortcuts, as they are at first. They are the ones that people know from other browsers.
/// Anything else stays with the page, including copy, paste, cut, undo, redo and select all.
fn standard(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Shortcut> {
    use Shortcut::*;
    const TAB: u32 = 0x09;
    const ESCAPE: u32 = 0x1B;
    const PAGE_UP: u32 = 0x21;
    const PAGE_DOWN: u32 = 0x22;
    const HOME: u32 = 0x24;
    const LEFT: u32 = 0x25;
    const RIGHT: u32 = 0x27;
    const DELETE: u32 = 0x2E;
    const F1: u32 = 0x70;
    const F3: u32 = 0x72;
    const F4: u32 = 0x73;
    const F5: u32 = 0x74;
    const F6: u32 = 0x75;
    const F9: u32 = 0x78;
    const F10: u32 = 0x79;
    const F11: u32 = 0x7A;
    const F12: u32 = 0x7B;
    // Only digits and letters share their codes with characters.
    let letter = char::from_u32(key).filter(char::is_ascii_alphanumeric).unwrap_or_default();
    Some(match (ctrl, shift, alt) {
        // Ctrl+Alt is AltGr, which types characters on many keyboards.
        (true, _, true) => return None,
        (true, false, false) => match (key, letter) {
            (TAB | PAGE_DOWN, _) => NextTab,
            (PAGE_UP, _) => PreviousTab,
            (F4, _) => CloseTab,
            (F5, _) => HardReload,
            (0xBB | 0x6B, _) => ZoomIn,
            (0xBD | 0x6D, _) => ZoomOut,
            (0xBC, _) => Settings,
            (0x60, _) | (_, '0') => ZoomReset,
            (_, '1'..='8') => Tab((key - 0x31) as usize),
            (_, '9') => LastTab,
            (_, 'T') => NewTab,
            (_, 'N') => NewWindow,
            (_, 'W') => CloseTab,
            (_, 'L') => FocusAddress,
            (_, 'K' | 'E') => Search,
            (_, 'R') => Reload,
            (_, 'F') => Find,
            (_, 'G') => FindNext,
            (_, 'P') => Print,
            (_, 'S') => SavePage,
            (_, 'D') => Favorite,
            (_, 'H') => History,
            (_, 'J') => Downloads,
            _ => return None,
        },
        (true, true, false) => match (key, letter) {
            (TAB, _) => PreviousTab,
            (PAGE_UP, _) => MoveTabLeft,
            (PAGE_DOWN, _) => MoveTabRight,
            (DELETE, _) => ClearData,
            (0xBB, _) => ZoomIn,
            (_, 'T') => ReopenTab,
            (_, 'N') => PrivateWindow,
            (_, 'W') => CloseWindow,
            (_, 'R') => HardReload,
            (_, 'G') => FindPrevious,
            (_, 'F') => FocusMode,
            (_, 'A') => SearchTabs,
            (_, 'M') => NextProfile,
            (_, 'O') => Favorites,
            (_, 'I' | 'J') => DevTools,
            _ => return None,
        },
        (false, false, true) => match (key, letter) {
            (LEFT, _) => Back,
            (RIGHT, _) => Forward,
            (HOME, _) => Home,
            (_, 'D') => FocusAddress,
            (_, 'F') => Menu,
            (_, '1'..='9') => Profile((key - 0x31) as usize),
            _ => return None,
        },
        (false, true, true) if letter == 'N' => SplitView,
        (false, _, false) => match key {
            ESCAPE if !shift => Stop,
            ESCAPE => TaskManager,
            F1 => Help,
            F3 if shift => FindPrevious,
            F3 => FindNext,
            F5 if shift => HardReload,
            F5 => Reload,
            F6 => FocusAddress,
            F9 if !shift => Reader,
            F10 if !shift => Menu,
            F11 => FullScreen,
            F12 => DevTools,
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{ACTIONS, Given, KEYS, Shortcut::*, called, give, hint, reset, shortcut, standard};

    #[test]
    fn the_list_says_what_the_keys_really_do() {
        for (name, _, _, action, keys) in ACTIONS {
            for text in keys {
                let mut parts: Vec<&str> = text.split('+').collect();
                let last = parts.pop().unwrap();
                let key = match last.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
                    Some(n) => 0x6F + n,
                    None => KEYS.iter().find(|(_, k)| *k == last).map_or_else(|| last.chars().next().unwrap().into(), |(k, _)| *k),
                };
                let (ctrl, shift, alt) = (parts.contains(&"Ctrl"), parts.contains(&"Shift"), parts.contains(&"Alt"));
                assert_eq!(standard(key, ctrl, shift, alt), Some(action), "{name}: {text}");
                assert_eq!(called(key, ctrl, shift, alt).as_deref(), Some(*text));
            }
        }
    }

    #[test]
    fn keys_can_be_changed_taken_and_given_back() {
        let j = ('J'.into(), true, false, false);
        assert!(matches!(give("history", j, false), Given::Taken { by: "Downloads", .. }));
        assert_eq!(ctrl('J'), Some(Downloads));
        assert!(matches!(give("history", j, true), Given::Yes));
        assert_eq!([ctrl('J'), ctrl('H'), ctrl('T'), ctrl('1')], [Some(History), None, Some(NewTab), Some(Tab(0))]);
        assert_eq!([hint("Ctrl+H"), hint("Ctrl+J"), hint("Ctrl+T")], ["Ctrl+J", "", "Ctrl+T"]);
        // Its first keys belong to another one now.
        reset(Some("downloads"));
        assert_eq!(ctrl('J'), Some(History));
        for bad in [('C'.into(), true, false, false), ('Q'.into(), false, false, false), ('Q'.into(), true, false, true), ('1'.into(), true, false, false), (0x5B, true, false, false)] {
            assert!(matches!(give("history", bad, true), Given::No(_)), "{bad:?}");
        }
        reset(None);
        assert_eq!([ctrl('J'), ctrl('H')], [Some(Downloads), Some(History)]);
    }

    fn ctrl(key: impl Into<u32>) -> Option<super::Shortcut> { shortcut(key.into(), true, false, false) }
    fn ctrl_shift(key: impl Into<u32>) -> Option<super::Shortcut> { shortcut(key.into(), true, true, false) }
    fn plain(key: u32) -> Option<super::Shortcut> { shortcut(key, false, false, false) }

    #[test]
    fn tabs_and_windows() {
        assert_eq!([ctrl('T'), ctrl('W'), ctrl(0x73u32), ctrl('N')], [NewTab, CloseTab, CloseTab, NewWindow].map(Some));
        assert_eq!([ctrl_shift('T'), ctrl_shift('N'), ctrl_shift('W')], [ReopenTab, PrivateWindow, CloseWindow].map(Some));
        assert_eq!([ctrl('\t'), ctrl(0x22u32), ctrl_shift('\t'), ctrl(0x21u32)], [NextTab, NextTab, PreviousTab, PreviousTab].map(Some));
        assert_eq!([ctrl_shift(0x21u32), ctrl_shift(0x22u32)], [MoveTabLeft, MoveTabRight].map(Some));
        assert_eq!([ctrl('1'), ctrl('8'), ctrl('9')], [Tab(0), Tab(7), LastTab].map(Some));
        assert_eq!([ctrl_shift('M'), shortcut('1'.into(), false, false, true), shortcut('3'.into(), false, false, true)], [NextProfile, Profile(0), Profile(2)].map(Some));
    }

    #[test]
    fn page_and_address() {
        assert_eq!([ctrl('L'), plain(0x75), shortcut('D'.into(), false, false, true)], [FocusAddress; 3].map(Some));
        assert_eq!([ctrl('R'), plain(0x74), ctrl_shift('R'), ctrl(0x74u32)], [Reload, Reload, HardReload, HardReload].map(Some));
        assert_eq!([ctrl('F'), ctrl('G'), ctrl('P'), ctrl('S')], [Find, FindNext, Print, SavePage].map(Some));
        assert_eq!([ctrl('0'), ctrl(0xBBu32), ctrl(0xBDu32)], [ZoomReset, ZoomIn, ZoomOut].map(Some));
        assert_eq!([shortcut(0x24, false, false, true), plain(0x7A), plain(0x1B), shortcut(0x1B, false, true, false)], [Home, FullScreen, Stop, TaskManager].map(Some));
    }

    #[test]
    fn our_own_pages() {
        assert_eq!([ctrl('D'), ctrl('H'), ctrl('J')], [Favorite, History, Downloads].map(Some));
        assert_eq!([ctrl_shift('O'), ctrl_shift(0x2Eu32), plain(0x70)], [Favorites, ClearData, Help].map(Some));
        assert_eq!([ctrl_shift('F'), ctrl_shift('A'), plain(0x78)], [FocusMode, SearchTabs, Reader].map(Some));
        assert_eq!([shortcut('F'.into(), false, false, true), plain(0x79)], [Menu; 2].map(Some));
    }

    #[test]
    fn copy_paste_and_typing_are_never_taken() {
        for key in ['C', 'X', 'V', 'A', 'Z', 'Y', 'B', 'I', 'U'] {
            assert_eq!(ctrl(key), None, "Ctrl+{key}");
        }
        assert_eq!([ctrl_shift('V'), ctrl_shift('Z'), ctrl_shift('C')], [None; 3]);
        assert_eq!([plain('T'.into()), shortcut('T'.into(), false, true, false)], [None; 2]);
        // Arrows, Home, End, Delete, Backspace and Insert move and edit; with Ctrl they do it by word.
        for key in [0x24, 0x23, 0x25, 0x27, 0x26, 0x28, 0x2E, 0x08, 0x2D] {
            assert_eq!([plain(key), ctrl(key)], [None; 2]);
        }
        assert_eq!(shortcut('L'.into(), true, false, true), None, "AltGr types characters");
    }
}
