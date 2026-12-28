//! What the keys are called on the web.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::page::Key;

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// The keys that are not for characters: their name, and where they are.
fn named(key: VIRTUAL_KEY, right: bool) -> Option<(&'static str, &'static str)> {
    let side = |name, l, r| (name, if right { r } else { l });
    Some(match key {
        VK_RETURN => side("Enter", "Enter", "NumpadEnter"),
        VK_TAB => ("Tab", "Tab"),
        VK_BACK => ("Backspace", "Backspace"),
        VK_ESCAPE => ("Escape", "Escape"),
        VK_DELETE => ("Delete", "Delete"),
        VK_INSERT => ("Insert", "Insert"),
        VK_UP => ("ArrowUp", "ArrowUp"),
        VK_DOWN => ("ArrowDown", "ArrowDown"),
        VK_LEFT => ("ArrowLeft", "ArrowLeft"),
        VK_RIGHT => ("ArrowRight", "ArrowRight"),
        VK_HOME => ("Home", "Home"),
        VK_END => ("End", "End"),
        VK_PRIOR => ("PageUp", "PageUp"),
        VK_NEXT => ("PageDown", "PageDown"),
        VK_SHIFT => side("Shift", "ShiftLeft", "ShiftRight"),
        VK_CONTROL => side("Control", "ControlLeft", "ControlRight"),
        VK_MENU => side("Alt", "AltLeft", "AltRight"),
        VK_LWIN => ("Meta", "MetaLeft"),
        VK_RWIN => ("Meta", "MetaRight"),
        VK_APPS => ("ContextMenu", "ContextMenu"),
        VK_CAPITAL => ("CapsLock", "CapsLock"),
        VK_PAUSE => ("Pause", "Pause"),
        VK_PROCESSKEY => ("Process", ""),
        _ => return None,
    })
}

/// Where a key for a character is, as it is called on an American keyboard.
fn place(key: VIRTUAL_KEY, scan: u32) -> String {
    const ROWS: [(u32, &str); 4] = [(0x02, "1234567890-="), (0x10, "QWERTYUIOP[]"), (0x1e, "ASDFGHJKL;'`"), (0x2b, "\\ZXCVBNM,./")];
    if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&key.0) {
        return format!("Numpad{}", key.0 - VK_NUMPAD0.0);
    }
    if key == VK_SPACE {
        return "Space".into();
    }
    let known = ROWS.iter().find_map(|(first, keys)| keys.chars().nth(scan.checked_sub(*first)? as usize));
    let c = known.or(char::from_u32(key.0 as u32).filter(char::is_ascii_alphanumeric));
    match c {
        Some(c) if c.is_ascii_digit() => format!("Digit{c}"),
        Some(c) if c.is_ascii_alphabetic() => format!("Key{c}"),
        Some('-') => "Minus".into(),
        Some('=') => "Equal".into(),
        Some('[') => "BracketLeft".into(),
        Some(']') => "BracketRight".into(),
        Some(';') => "Semicolon".into(),
        Some('\'') => "Quote".into(),
        Some('`') => "Backquote".into(),
        Some('\\') => "Backslash".into(),
        Some(',') => "Comma".into(),
        Some('.') => "Period".into(),
        Some('/') => "Slash".into(),
        _ => String::new(),
    }
}

/// The key of a `WM_KEYDOWN` or `WM_KEYUP`.
pub fn read(key: VIRTUAL_KEY, about: isize) -> Key {
    let scan = (about >> 16) as u32 & 0xff;
    let extended = about & 1 << 24 != 0;
    let right = if key == VK_SHIFT { scan == 0x36 } else { extended };
    let (name, code) = if let Some((name, code)) = named(key, right) {
        (name.into(), code.into())
    } else if (VK_F1.0..=VK_F24.0).contains(&key.0) {
        let name = format!("F{}", key.0 - VK_F1.0 + 1);
        (name.clone(), name)
    } else {
        (character(key, scan), place(key, scan))
    };
    Key { name, code, number: key.0 as u32, ctrl: is_down(VK_CONTROL), shift: is_down(VK_SHIFT), alt: is_down(VK_MENU), repeat: about & 1 << 30 != 0 }
}

/// What the key would write, without regard to Ctrl.
fn character(key: VIRTUAL_KEY, scan: u32) -> String {
    let mut state = [0u8; 256];
    let mut out = [0u16; 8];
    let length = unsafe {
        let _ = GetKeyboardState(&mut state);
        // Together they are the third level of many keyboards.
        if !(state[VK_CONTROL.0 as usize] & 0x80 != 0 && state[VK_MENU.0 as usize] & 0x80 != 0) {
            for k in [VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU] {
                state[k.0 as usize] = 0;
            }
        }
        // The flag leaves alone what an accent before it is waiting for.
        ToUnicode(key.0 as u32, scan, Some(&state), &mut out, 4)
    };
    match length {
        0 => "Unidentified".into(),
        n if n < 0 => "Dead".into(),
        n => String::from_utf16_lossy(&out[..n as usize]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_keys() {
        let read = |key: VIRTUAL_KEY, scan: isize| { let k = read(key, scan << 16); (k.name, k.code) };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(read(VK_RETURN, 0x1c), pair("Enter", "Enter"));
        assert_eq!(read(VK_RETURN, 0x11c), pair("Enter", "NumpadEnter"));
        assert_eq!(read(VK_F5, 0x3f), pair("F5", "F5"));
        assert_eq!(read(VK_SHIFT, 0x36).1, "ShiftRight");
        assert_eq!(read(VK_A, 0x1e).1, "KeyA");
        assert_eq!(read(VK_A, 0).1, "KeyA");
        assert_eq!(read(VK_1, 0x02).1, "Digit1");
        assert_eq!(read(VK_SPACE, 0x39), pair(" ", "Space"));
        assert_eq!(read(VK_OEM_COMMA, 0x33).1, "Comma");
    }
}
