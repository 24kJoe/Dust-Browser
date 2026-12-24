#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    NewTab, CloseTab, ReopenTab, NextTab, PreviousTab, Tab(usize), LastTab, FocusAddress, Reload, Back, Forward,
    Find, FindNext, FindPrevious, Favorite, History, Downloads, PrivateWindow, ZoomIn, ZoomOut, ZoomReset,
}

/// Maps a Windows virtual key to one of our shortcuts. Anything else stays with the page.
pub fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Shortcut> {
    use Shortcut::*;
    const TAB: u32 = 0x09;
    const LEFT: u32 = 0x25;
    const RIGHT: u32 = 0x27;
    const F3: u32 = 0x72;
    const F5: u32 = 0x74;
    let letter = char::from_u32(key).unwrap_or_default();
    Some(match (ctrl, shift, alt) {
        // Ctrl+Alt is AltGr, which types characters on many keyboards.
        (true, _, true) => return None,
        (true, false, false) => match (key, letter) {
            (TAB, _) => NextTab,
            (0xBB | 0x6B, _) => ZoomIn,
            (0xBD | 0x6D, _) => ZoomOut,
            (0x60, _) | (_, '0') => ZoomReset,
            (_, '1'..='8') => Tab((key - 0x31) as usize),
            (_, '9') => LastTab,
            (_, 'T') => NewTab,
            (_, 'W') => CloseTab,
            (_, 'L') => FocusAddress,
            (_, 'R') => Reload,
            (_, 'F') => Find,
            (_, 'G') => FindNext,
            (_, 'D') => Favorite,
            (_, 'H') => History,
            (_, 'J') => Downloads,
            _ => return None,
        },
        (true, true, false) => match (key, letter) {
            (TAB, _) => PreviousTab,
            (0xBB, _) => ZoomIn,
            (_, 'T') => ReopenTab,
            (_, 'N') => PrivateWindow,
            (_, 'R') => Reload,
            (_, 'G') => FindPrevious,
            _ => return None,
        },
        (false, false, true) => match (key, letter) {
            (LEFT, _) => Back,
            (RIGHT, _) => Forward,
            (_, 'D') => FocusAddress,
            _ => return None,
        },
        (false, _, false) => match key {
            F5 => Reload,
            F3 if shift => FindPrevious,
            F3 => FindNext,
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Shortcut::*, shortcut};

    #[test]
    fn maps_the_shortcuts_in_the_design() {
        let ctrl = |c: char| shortcut(c as u32, true, false, false);
        let ctrl_shift = |c: char| shortcut(c as u32, true, true, false);
        assert_eq!(
            [ctrl('T'), ctrl('W'), ctrl('L'), ctrl('R'), ctrl('F'), ctrl('D'), ctrl('H'), ctrl('J')],
            [NewTab, CloseTab, FocusAddress, Reload, Find, Favorite, History, Downloads].map(Some)
        );
        assert_eq!([ctrl_shift('T'), ctrl_shift('N')], [ReopenTab, PrivateWindow].map(Some));
        assert_eq!([ctrl('\t'), ctrl_shift('\t'), ctrl('0')], [NextTab, PreviousTab, ZoomReset].map(Some));
        assert_eq!([ctrl('1'), ctrl('8'), ctrl('9')], [Tab(0), Tab(7), LastTab].map(Some));
    }

    #[test]
    fn leaves_typing_and_editing_to_the_page() {
        assert_eq!(shortcut('T' as u32, false, false, false), None);
        assert_eq!(shortcut('C' as u32, true, false, false), None);
        assert_eq!(shortcut('L' as u32, true, false, true), None);
    }
}
