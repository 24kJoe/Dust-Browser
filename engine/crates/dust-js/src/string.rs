//! Strings as JavaScript has them: numbers of 16 bits, which are not always valid text.

use std::cell::{Cell, OnceCell, RefCell};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// More than that is a mistake, or an attempt to use up the memory.
pub const MAX_LENGTH: usize = 1 << 25;

thread_local! {
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

/// How much memory all strings of this thread take.
pub(crate) fn bytes_in_use() -> usize {
    BYTES.with(Cell::get)
}

/// Most strings are short, and need no memory of their own.
const SHORT: usize = 11;

enum Units {
    Short(u8, [u16; SHORT]),
    Long(Box<[u16]>),
}

impl Units {
    fn of(units: &[u16]) -> Self {
        if units.len() > SHORT {
            return Units::Long(units.into());
        }
        let mut short = [0; SHORT];
        short[..units.len()].copy_from_slice(units);
        Units::Short(units.len() as u8, short)
    }

    fn get(&self) -> &[u16] {
        match self {
            Units::Short(len, units) => &units[..*len as usize],
            Units::Long(units) => units,
        }
    }
}

/// Joining strings only notes the parts; they are put together when someone looks.
struct Inner {
    len: usize,
    flat: OnceCell<Units>,
    parts: RefCell<Option<(JsStr, JsStr)>>,
    /// The number it has as a name, and in which [`Names`](crate::names::Names).
    key: Cell<(u32, u32)>,
}

#[derive(Clone)]
pub struct JsStr(Rc<Inner>);

impl JsStr {
    pub fn new(units: Vec<u16>) -> Self {
        if units.len() <= SHORT { Self::of(&units) } else { Self::make(units.len(), Units::Long(units.into_boxed_slice())) }
    }

    pub fn of(units: &[u16]) -> Self {
        Self::make(units.len(), Units::of(units))
    }

    fn make(len: usize, units: Units) -> Self {
        BYTES.with(|b| b.set(b.get() + len * 2 + 64));
        Self(Rc::new(Inner { len, flat: OnceCell::from(units), parts: RefCell::new(None), key: Cell::default() }))
    }

    /// The key that names with this number gave it before.
    pub(crate) fn key_in(&self, names: u32) -> Option<u32> {
        let (of, key) = self.0.key.get();
        (of == names).then_some(key)
    }

    pub(crate) fn set_key(&self, names: u32, key: u32) {
        self.0.key.set((names, key));
    }

    pub fn len(&self) -> usize {
        self.0.len
    }

    pub fn is_empty(&self) -> bool {
        self.0.len == 0
    }

    /// None when the result is too long.
    pub fn join(a: &JsStr, b: &JsStr) -> Option<JsStr> {
        let len = a.len() + b.len();
        if a.is_empty() {
            return Some(b.clone());
        }
        if b.is_empty() {
            return Some(a.clone());
        }
        if len > MAX_LENGTH {
            return None;
        }
        if len < 32 {
            let mut both = [0; 32];
            both[..a.len()].copy_from_slice(a.units());
            both[a.len()..len].copy_from_slice(b.units());
            return Some(Self::of(&both[..len]));
        }
        BYTES.with(|b| b.set(b.get() + 64));
        Some(Self(Rc::new(Inner { len, flat: OnceCell::new(), parts: RefCell::new(Some((a.clone(), b.clone()))), key: Cell::default() })))
    }

    pub fn units(&self) -> &[u16] {
        let flat = self.0.flat.get_or_init(|| {
            let mut out = vec![0u16; self.0.len];
            let mut end = out.len();
            // From the back, since strings mostly grow there; the left parts wait.
            let (left, right) = self.0.parts.take().expect("a string has parts or is whole");
            let mut waiting = vec![left, right];
            while let Some(s) = waiting.pop() {
                if let Some(flat) = s.0.flat.get().map(Units::get) {
                    end -= flat.len();
                    out[end..end + flat.len()].copy_from_slice(flat);
                } else if let Some((a, b)) = &*s.0.parts.borrow() {
                    waiting.push(a.clone());
                    waiting.push(b.clone());
                }
            }
            BYTES.with(|b| b.set(b.get() + self.0.len * 2));
            Units::Long(out.into_boxed_slice())
        });
        flat.get()
    }

    pub fn slice(&self, from: usize, to: usize) -> JsStr {
        if from == 0 && to == self.len() { self.clone() } else { Self::of(&self.units()[from..to]) }
    }

    /// As an index such as "12", but not "012".
    pub fn as_index(&self) -> Option<u32> {
        if self.len() > 10 {
            return None;
        }
        let units = self.units();
        if units.is_empty() || units.len() > 1 && units[0] == b'0' as u16 {
            return None;
        }
        let mut n = 0u64;
        for &u in units {
            if !(48..58).contains(&u) {
                return None;
            }
            n = n * 10 + (u - 48) as u64;
        }
        u32::try_from(n).ok().filter(|&n| n != u32::MAX)
    }

    pub fn find(&self, part: &[u16], from: usize) -> Option<usize> {
        let units = self.units();
        if part.is_empty() {
            return (from <= units.len()).then_some(from);
        }
        let last = units.len().checked_sub(part.len())?;
        (from..=last).find(|&i| units[i] == part[0] && units[i..i + part.len()] == *part)
    }

    pub fn rfind(&self, part: &[u16], from: usize) -> Option<usize> {
        let units = self.units();
        let last = units.len().checked_sub(part.len())?.min(from);
        (0..=last).rev().find(|&i| units[i..i + part.len()] == *part)
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        BYTES.with(|b| b.set(b.get().saturating_sub(self.flat.get().map_or(0, |_| self.len * 2) + 64)));
        // One after the other, as a string can have very many parts in parts.
        let mut waiting: Vec<JsStr> = self.parts.take().map(|(a, b)| vec![a, b]).unwrap_or_default();
        while let Some(s) = waiting.pop() {
            if Rc::strong_count(&s.0) == 1 {
                if let Some((a, b)) = s.0.parts.take() {
                    waiting.push(a);
                    waiting.push(b);
                }
            }
        }
    }
}

impl From<&str> for JsStr {
    fn from(text: &str) -> Self {
        if text.len() > 64 {
            return Self::new(text.encode_utf16().collect());
        }
        let (mut units, mut len) = ([0; 64], 0);
        for u in text.encode_utf16() {
            units[len] = u;
            len += 1;
        }
        Self::of(&units[..len])
    }
}

impl From<String> for JsStr {
    fn from(text: String) -> Self {
        text.as_str().into()
    }
}

impl std::fmt::Display for JsStr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&String::from_utf16_lossy(self.units()))
    }
}

impl std::fmt::Debug for JsStr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.to_string())
    }
}

impl PartialEq for JsStr {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0) || self.len() == other.len() && self.units() == other.units()
    }
}

impl Eq for JsStr {}

impl PartialOrd for JsStr {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for JsStr {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.units().cmp(other.units())
    }
}

impl Hash for JsStr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for part in self.units().chunks(4) {
            state.write_u64(part.iter().fold(0, |all, &u| all << 16 | u as u64));
        }
        state.write_usize(self.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_chains() {
        let mut s = JsStr::from("");
        for i in 0..200_000 {
            s = JsStr::join(&s, &JsStr::from(if i % 2 == 0 { "ab" } else { "c" })).unwrap();
        }
        let copy = JsStr::join(&s, &"!".into()).unwrap();
        assert_eq!(copy.len(), 300_001);
        assert_eq!(copy.units()[299_997..].iter().map(|&u| u as u8 as char).collect::<String>(), "abc!");
        // Never looked at, and still let go of without trouble.
        let mut t = JsStr::from("x");
        for _ in 0..200_000 {
            t = JsStr::join(&t, &JsStr::from("0123456789012345678901234567890123456789")).unwrap();
        }
    }

    #[test]
    fn indices() {
        let index = |s: &str| JsStr::from(s).as_index();
        assert_eq!((index("0"), index("12"), index("012"), index("-1"), index(""), index("4294967295"), index("4294967294")), (Some(0), Some(12), None, None, None, None, Some(4294967294)));
    }
}
