use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    NewTab, CloseTab, ReopenTab, NextTab, PreviousTab, Tab(usize), LastTab, MoveTabLeft, MoveTabRight,
    NewWindow, PrivateWindow, CloseWindow, FullScreen, FocusMode, SearchTabs, Reader, Menu,
    FocusAddress, Search, Home, Reload, HardReload, Stop, Back, Forward,
    Find, FindNext, FindPrevious, Print, SavePage, DevTools,
    Favorite, Favorites, History, Downloads, ClearData, Help, Settings,
    ZoomIn, ZoomOut, ZoomReset,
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

/// Maps a Windows virtual key to one of our shortcuts, following Chrome's list.
/// Anything else stays with the page, including copy, paste, cut, undo, redo and select all.
pub fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Shortcut> {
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
            _ => return None,
        },
        (false, _, false) => match key {
            ESCAPE if !shift => Stop,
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
    use super::{Shortcut::*, shortcut};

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
    }

    #[test]
    fn page_and_address() {
        assert_eq!([ctrl('L'), plain(0x75), shortcut('D'.into(), false, false, true)], [FocusAddress; 3].map(Some));
        assert_eq!([ctrl('R'), plain(0x74), ctrl_shift('R'), ctrl(0x74u32)], [Reload, Reload, HardReload, HardReload].map(Some));
        assert_eq!([ctrl('F'), ctrl('G'), ctrl('P'), ctrl('S')], [Find, FindNext, Print, SavePage].map(Some));
        assert_eq!([ctrl('0'), ctrl(0xBBu32), ctrl(0xBDu32)], [ZoomReset, ZoomIn, ZoomOut].map(Some));
        assert_eq!([shortcut(0x24, false, false, true), plain(0x7A), plain(0x1B)], [Home, FullScreen, Stop].map(Some));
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
