//! Regular expressions: patterns are compiled to steps, which try one way after the other.

use std::rc::Rc;

use crate::heap::*;
use crate::names::n;
use crate::string::JsStr;
use crate::vm::{Args, Res, Vm};

#[derive(Clone)]
pub struct Regex {
    pub program: Rc<Program>,
    pub source: JsStr,
    pub flags: JsStr,
}

#[derive(Clone, Debug)]
enum Item {
    Range(u32, u32),
    Digit(bool),
    Word(bool),
    Space(bool),
    Property(fn(char) -> bool, bool),
    Nested(Box<Set>),
}

/// The part of a pattern in brackets.
#[derive(Clone, Debug, Default)]
struct Set {
    negated: bool,
    items: Vec<Item>,
    /// `[a&&b]` and `[a--b]`
    and: Vec<Set>,
    minus: Vec<Set>,
}

#[derive(Clone, Debug)]
enum Node {
    Char(u32),
    Any,
    Set(Rc<Set>),
    Seq(Vec<Node>),
    Or(Vec<Node>),
    Group(Box<Node>, usize),
    Repeat { node: Box<Node>, min: u32, max: u32, greedy: bool, groups: (usize, usize) },
    Look { node: Box<Node>, behind: bool, negated: bool },
    Back(usize),
    NamedBack(String),
    Start,
    End,
    Border(bool),
}

#[derive(Clone, Debug)]
enum Step {
    Char(u32),
    Any,
    Set(Rc<Set>),
    /// Goes on at the first, and later perhaps at the second.
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    Forget(usize, usize),
    SetCounter(usize),
    /// Counts a round: back to the start if there must be more, or perhaps are.
    /// Those beyond what must be count only if they take something.
    Loop { counter: usize, mark: usize, min: u32, max: u32, greedy: bool, body: usize },
    /// Remembers where a round began.
    Mark(usize),
    /// Fails if the round took nothing.
    Moved(usize),
    /// As many as possible of something that is one unit long.
    Run { what: Rc<Step>, min: u32, max: u32 },
    Look { negated: bool, end: usize },
    Back(Vec<usize>),
    Start,
    End,
    Border(bool),
    /// From here on reading backwards, or forwards again.
    Direction(bool),
    Done,
}

#[derive(Debug)]
pub struct Program {
    steps: Vec<Step>,
    pub groups: usize,
    pub names: Vec<(String, usize)>,
    counters: usize,
    pub global: bool,
    ignore_case: bool,
    multiline: bool,
    dot_all: bool,
    pub unicode: bool,
    pub sticky: bool,
    pub indices: bool,
}

const MAX_STEPS: usize = 200_000;
const MAX_WAITING: usize = 4_000_000;

fn is_word(c: u32) -> bool {
    c < 128 && (c as u8).is_ascii_alphanumeric() || c == '_' as u32
}

fn is_line_end(c: u32) -> bool {
    matches!(c, 10 | 13 | 0x2028 | 0x2029)
}

fn is_space(c: u32) -> bool {
    char::from_u32(c).is_some_and(crate::scan::is_space) || is_line_end(c)
}

fn fold(c: u32) -> u32 {
    if c < 128 {
        return (c as u8).to_ascii_uppercase() as u32;
    }
    let Some(ch) = char::from_u32(c) else { return c };
    let mut up = ch.to_uppercase();
    match (up.next(), up.next()) {
        // Nothing beyond ASCII is the same as something in it.
        (Some(u), None) if u as u32 >= 128 => u as u32,
        _ => c,
    }
}

impl Set {
    fn has(&self, c: u32) -> bool {
        let one = |item: &Item| match item {
            Item::Range(a, b) => (*a..=*b).contains(&c),
            Item::Digit(yes) => (48..58).contains(&c) == *yes,
            Item::Word(yes) => is_word(c) == *yes,
            Item::Space(yes) => is_space(c) == *yes,
            Item::Property(f, yes) => char::from_u32(c).is_some_and(f) == *yes,
            Item::Nested(set) => set.has(c),
        };
        (self.items.iter().any(one) && self.and.iter().all(|s| s.has(c)) && !self.minus.iter().any(|s| s.has(c))) != self.negated
    }

    fn has_folded(&self, c: u32) -> bool {
        let other = char::from_u32(c).and_then(|c| c.to_lowercase().next()).map_or(c, |c| c as u32);
        let inner = Set { negated: false, ..self.clone() };
        (inner.has(c) || inner.has(fold(c)) || inner.has(other)) != self.negated
    }
}

struct Reader<'a> {
    text: &'a [u16],
    at: usize,
    unicode: bool,
    sets: bool,
    groups: usize,
    names: Vec<(String, usize)>,
    has_names: bool,
    depth: usize,
}

type Read<T> = Result<T, String>;

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).and_then(|&u| char::from_u32(u as u32))
    }

    fn eat(&mut self, c: char) -> bool {
        let yes = self.peek() == Some(c);
        self.at += yes as usize;
        yes
    }

    fn eat_all(&mut self, s: &str) -> bool {
        let yes = s.bytes().enumerate().all(|(i, b)| self.text.get(self.at + i) == Some(&(b as u16)));
        if yes {
            self.at += s.len();
        }
        yes
    }

    /// The next character, which takes two units if whole characters are asked for.
    fn char(&mut self) -> Option<u32> {
        let first = *self.text.get(self.at)? as u32;
        self.at += 1;
        if self.unicode && (0xd800..0xdc00).contains(&first) {
            if let Some(&second @ 0xdc00..=0xdfff) = self.text.get(self.at) {
                self.at += 1;
                return Some(0x10000 + ((first - 0xd800) << 10) + (second as u32 - 0xdc00));
            }
        }
        Some(first)
    }

    fn either(&mut self) -> Read<Node> {
        self.depth += 1;
        if self.depth > 200 {
            return Err("nested too deeply".into());
        }
        let mut all = vec![self.sequence()?];
        while self.eat('|') {
            all.push(self.sequence()?);
        }
        self.depth -= 1;
        Ok(if all.len() == 1 { all.pop().unwrap() } else { Node::Or(all) })
    }

    fn sequence(&mut self) -> Read<Node> {
        let mut all = Vec::new();
        while let Some(&u) = self.text.get(self.at) {
            if u == b'|' as u16 || u == b')' as u16 {
                break;
            }
            let before = self.groups;
            let node = self.term()?;
            all.push(self.repeat(node, before)?);
        }
        Ok(if all.len() == 1 { all.pop().unwrap() } else { Node::Seq(all) })
    }

    fn number(&mut self) -> Option<u32> {
        let mut n = None;
        while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
            n = Some(n.unwrap_or(0u32).saturating_mul(10).saturating_add(d));
            self.at += 1;
        }
        n
    }

    /// `{2,3}`
    fn braces(&mut self) -> Option<(u32, u32)> {
        let start = self.at;
        let found = (|| {
            if !self.eat('{') {
                return None;
            }
            let min = self.number()?;
            let max = if self.eat(',') { self.number().unwrap_or(u32::MAX) } else { min };
            self.eat('}').then_some((min, max))
        })();
        if found.is_none() {
            self.at = start;
        }
        found
    }

    fn repeat(&mut self, node: Node, before: usize) -> Read<Node> {
        let (min, max) = match self.peek() {
            Some('*') => (0, u32::MAX),
            Some('+') => (1, u32::MAX),
            Some('?') => (0, 1),
            Some('{') => match self.braces() {
                Some((min, max)) if min > max => return Err("numbers out of order in {} quantifier".into()),
                Some(found) => {
                    self.at -= 1;
                    found
                }
                None if self.unicode => return Err("Incomplete quantifier".into()),
                None => return Ok(node),
            },
            _ => return Ok(node),
        };
        self.at += 1;
        if matches!(node, Node::Start | Node::End | Node::Border(_) | Node::Look { behind: true, .. }) || self.unicode && matches!(node, Node::Look { .. }) {
            return Err("Nothing to repeat".into());
        }
        let greedy = !self.eat('?');
        Ok(Node::Repeat { node: Box::new(node), min, max, greedy, groups: (before + 1, self.groups + 1) })
    }

    fn group_name(&mut self) -> Read<String> {
        let mut out = String::new();
        loop {
            match self.char() {
                Some(62) if !out.is_empty() => return Ok(out),
                Some(c) => match char::from_u32(c) {
                    Some('\\') => {
                        if !self.eat('u') {
                            return Err("Invalid capture group name".into());
                        }
                        out.extend(self.unicode_escape(true).and_then(char::from_u32));
                    }
                    Some(c) if c.is_alphanumeric() || c == '_' || c == '$' => out.push(c),
                    _ => return Err("Invalid capture group name".into()),
                },
                None => return Err("Invalid capture group name".into()),
            }
        }
    }

    fn look(&mut self, behind: bool, negated: bool) -> Read<Node> {
        let node = Box::new(self.either()?);
        self.close()?;
        Ok(Node::Look { node, behind, negated })
    }

    fn close(&mut self) -> Read<()> {
        if self.eat(')') { Ok(()) } else { Err("Unterminated group".into()) }
    }

    fn term(&mut self) -> Read<Node> {
        let c = self.char().unwrap();
        Ok(match char::from_u32(c) {
            Some('^') => Node::Start,
            Some('$') => Node::End,
            Some('.') => Node::Any,
            Some('(') => {
                if self.eat_all("?:") {
                    let node = self.either()?;
                    self.close()?;
                    return Ok(if matches!(node, Node::Start | Node::End | Node::Border(_)) { Node::Seq(vec![node]) } else { node });
                }
                for (start, behind, negated) in [("?=", false, false), ("?!", false, true), ("?<=", true, false), ("?<!", true, true)] {
                    if self.eat_all(start) {
                        return self.look(behind, negated);
                    }
                }
                self.groups += 1;
                let group = self.groups;
                if self.eat_all("?<") {
                    let name = self.group_name()?;
                    self.names.push((name, group));
                } else if self.peek() == Some('?') {
                    return Err("Invalid group".into());
                }
                let node = Box::new(self.either()?);
                self.close()?;
                Node::Group(node, group)
            }
            Some('[') => Node::Set(Rc::new(self.set()?)),
            Some('\\') => self.escape()?,
            Some('*' | '+' | '?') => return Err("Nothing to repeat".into()),
            Some('{') => {
                self.at -= 1;
                if self.unicode || self.braces().is_some() {
                    return Err("Nothing to repeat".into());
                }
                self.at += 1;
                Node::Char(c)
            }
            Some(']' | '}') if self.unicode => return Err("Lone quantifier brackets".into()),
            _ => Node::Char(c),
        })
    }

    fn hex(&mut self, count: usize) -> Option<u32> {
        let mut n = 0;
        for i in 0..count {
            n = n * 16 + char::from_u32(*self.text.get(self.at + i)? as u32)?.to_digit(16)?;
        }
        self.at += count;
        Some(n)
    }

    /// After `\u`.
    fn unicode_escape(&mut self, whole: bool) -> Option<u32> {
        if whole && self.eat('{') {
            let mut n = 0u32;
            while !self.eat('}') {
                n = n * 16 + self.peek()?.to_digit(16)?;
                if n > 0x10ffff {
                    return None;
                }
                self.at += 1;
            }
            return Some(n);
        }
        let first = self.hex(4)?;
        if whole && (0xd800..0xdc00).contains(&first) {
            let start = self.at;
            if self.eat_all("\\u") {
                if let Some(second @ 0xdc00..=0xdfff) = self.hex(4) {
                    return Some(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00));
                }
            }
            self.at = start;
        }
        Some(first)
    }

    /// A class such as `\d`, if this is one.
    fn class_escape(&mut self) -> Read<Option<Item>> {
        let item = match self.peek() {
            Some('d') => Item::Digit(true),
            Some('D') => Item::Digit(false),
            Some('w') => Item::Word(true),
            Some('W') => Item::Word(false),
            Some('s') => Item::Space(true),
            Some('S') => Item::Space(false),
            Some(c @ ('p' | 'P')) if self.unicode => {
                self.at += 1;
                let mut name = String::new();
                if self.eat('{') {
                    while let Some(c) = self.peek().filter(|&c| c != '}') {
                        name.push(c);
                        self.at += 1;
                    }
                }
                if !self.eat('}') {
                    return Err("Invalid property name".into());
                }
                return match property(&name) {
                    Some(f) => Ok(Some(Item::Property(f, c == 'p'))),
                    None => Err("Invalid property name".into()),
                };
            }
            _ => return Ok(None),
        };
        self.at += 1;
        Ok(Some(item))
    }

    /// The character an escape stands for, inside and outside of brackets.
    fn char_escape(&mut self) -> Read<u32> {
        let start = self.at;
        let Some(c) = self.char() else { return Err("\\ at end of pattern".into()) };
        Ok(match char::from_u32(c) {
            Some('n') => 10,
            Some('r') => 13,
            Some('t') => 9,
            Some('v') => 11,
            Some('f') => 12,
            Some('0') if !self.peek().is_some_and(|c| c.is_ascii_digit()) => 0,
            Some('c') => match self.peek() {
                Some(l) if l.is_ascii_alphabetic() => {
                    self.at += 1;
                    l as u32 % 32
                }
                _ => {
                    self.at = start;
                    92
                }
            },
            Some('x') => match self.hex(2) {
                Some(n) => n,
                None if self.unicode => return Err("Invalid escape".into()),
                None => c,
            },
            Some('u') => match self.unicode_escape(self.unicode) {
                Some(n) => n,
                None if self.unicode => return Err("Invalid Unicode escape".into()),
                None => c,
            },
            Some(d @ '0'..='7') if !self.unicode => {
                let mut n = d.to_digit(8).unwrap();
                while let Some(d) = self.peek().and_then(|c| c.to_digit(8)).filter(|d| n * 8 + d < 256) {
                    n = n * 8 + d;
                    self.at += 1;
                }
                n
            }
            Some(l) if self.unicode && l.is_ascii_alphanumeric() => return Err("Invalid escape".into()),
            _ => c,
        })
    }

    fn escape(&mut self) -> Read<Node> {
        if let Some(item) = self.class_escape()? {
            return Ok(Node::Set(Rc::new(Set { items: vec![item], ..Set::default() })));
        }
        match self.peek() {
            Some('b') => {
                self.at += 1;
                return Ok(Node::Border(true));
            }
            Some('B') => {
                self.at += 1;
                return Ok(Node::Border(false));
            }
            Some('k') if self.has_names || self.unicode => {
                self.at += 1;
                if !self.eat('<') {
                    return Err("Invalid named reference".into());
                }
                return Ok(Node::NamedBack(self.group_name()?));
            }
            Some('1'..='9') => {
                let start = self.at;
                let n = self.number().unwrap() as usize;
                if n <= self.total_groups() {
                    return Ok(Node::Back(n));
                }
                if self.unicode {
                    return Err("Invalid escape".into());
                }
                self.at = start;
            }
            _ => {}
        }
        self.char_escape().map(Node::Char)
    }

    /// Also those that come later.
    fn total_groups(&self) -> usize {
        let (mut count, mut i, mut inside) = (0, 0, false);
        let at = |i: usize| self.text.get(i).map_or(0, |&u| u);
        while i < self.text.len() {
            match at(i) {
                92 => i += 1,
                91 => inside = true,
                93 => inside = false,
                40 if !inside && (at(i + 1) != 63 || at(i + 2) == 60 && !matches!(at(i + 3), 61 | 33)) => count += 1,
                _ => {}
            }
            i += 1;
        }
        count
    }

    fn set(&mut self) -> Read<Set> {
        self.depth += 1;
        if self.depth > 200 {
            return Err("nested too deeply".into());
        }
        let mut set = Set { negated: self.eat('^'), ..Set::default() };
        loop {
            if self.eat(']') {
                self.depth -= 1;
                return Ok(set);
            }
            if self.sets && (self.eat_all("&&") || self.eat_all("--")) {
                let minus = self.text[self.at - 1] == b'-' as u16;
                let item = self.set_item()?;
                let other = Set { items: vec![item], ..Set::default() };
                if minus { set.minus.push(other) } else { set.and.push(other) }
                continue;
            }
            let from = self.set_item()?;
            // A range, unless the hyphen is the last or next to a class.
            if self.peek() == Some('-') && !matches!(self.text.get(self.at + 1), None | Some(93)) && !(self.sets && self.text.get(self.at + 1) == Some(&45)) {
                let start = self.at;
                self.at += 1;
                let to = self.set_item()?;
                match (&from, &to) {
                    (Item::Range(a, _), Item::Range(b, _)) if a <= b => {
                        set.items.push(Item::Range(*a, *b));
                        continue;
                    }
                    (Item::Range(..), Item::Range(..)) => return Err("Range out of order in character class".into()),
                    _ if self.unicode => return Err("Invalid character class".into()),
                    _ => self.at = start,
                }
                set.items.push(from);
                set.items.push(Item::Range(45, 45));
                self.at += 1;
                continue;
            }
            set.items.push(from);
        }
    }

    fn set_item(&mut self) -> Read<Item> {
        if self.sets && self.eat('[') {
            return Ok(Item::Nested(Box::new(self.set()?)));
        }
        let Some(c) = self.char() else { return Err("Unterminated character class".into()) };
        if c != 92 {
            return Ok(Item::Range(c, c));
        }
        if let Some(item) = self.class_escape()? {
            return Ok(item);
        }
        let c = match self.peek() {
            Some('b') => {
                self.at += 1;
                8
            }
            Some('-') => {
                self.at += 1;
                45
            }
            _ => self.char_escape()?,
        };
        Ok(Item::Range(c, c))
    }
}

/// What `\p{…}` means, as far as it is known here.
fn property(name: &str) -> Option<fn(char) -> bool> {
    fn within(c: char, ranges: &[(u32, u32)]) -> bool {
        ranges.iter().any(|&(a, b)| (a..=b).contains(&(c as u32)))
    }
    fn is_mark(c: char) -> bool {
        within(c, &[(0x300, 0x36f), (0x483, 0x489), (0x591, 0x5bd), (0x610, 0x61a), (0x64b, 0x65f), (0x900, 0x903), (0x93a, 0x94f), (0x1ab0, 0x1aff), (0x1dc0, 0x1dff), (0x20d0, 0x20ff), (0xfe00, 0xfe0f), (0xfe20, 0xfe2f), (0xe0100, 0xe01ef)])
    }
    fn is_symbol(c: char) -> bool {
        "$+<=>^`|~¢£¤¥¦¨©¬®¯°±´¸×÷".contains(c) || within(c, &[(0x2044, 0x2044), (0x20a0, 0x20cf), (0x2100, 0x214f), (0x2190, 0x23ff), (0x2500, 0x2767), (0x2794, 0x27bf), (0x2900, 0x2bff), (0x1f000, 0x1faff)])
    }
    fn is_punctuation(c: char) -> bool {
        "!\"#%&'()*,-./:;?@[\\]_{}¡§«¶·»¿".contains(c) || within(c, &[(0x2010, 0x2027), (0x2030, 0x205e), (0x2308, 0x230b), (0x2768, 0x2775), (0x3001, 0x3003), (0x3008, 0x3011), (0xff01, 0xff0f)])
    }
    fn is_emoji(c: char) -> bool {
        within(c, &[(0x203c, 0x203c), (0x2049, 0x2049), (0x2122, 0x2122), (0x2139, 0x2139), (0x2194, 0x21aa), (0x231a, 0x23ff), (0x25aa, 0x27bf), (0x2934, 0x2935), (0x2b05, 0x2b55), (0x3030, 0x303d), (0x3297, 0x3299), (0x1f000, 0x1faff)])
    }
    let name = name.strip_prefix("General_Category=").or(name.strip_prefix("gc=")).unwrap_or(name);
    let script = name.strip_prefix("Script=").or(name.strip_prefix("sc=")).or(name.strip_prefix("Script_Extensions=")).or(name.strip_prefix("scx="));
    if let Some(script) = script {
        return Some(match script {
            "Latin" | "Latn" => |c| c.is_alphabetic() && within(c, &[(0x41, 0x24f), (0x250, 0x2af), (0x1e00, 0x1eff), (0x2c60, 0x2c7f), (0xa720, 0xa7ff), (0xfb00, 0xfb06), (0xff21, 0xff5a)]) && c != 'µ',
            "Greek" | "Grek" => |c| within(c, &[(0x370, 0x373), (0x375, 0x377), (0x37a, 0x3ff), (0x1f00, 0x1ffe)]),
            "Cyrillic" | "Cyrl" => |c| within(c, &[(0x400, 0x52f), (0x1c80, 0x1c88), (0x2de0, 0x2dff), (0xa640, 0xa69f)]),
            "Han" | "Hani" => |c| within(c, &[(0x2e80, 0x2fd5), (0x3005, 0x3007), (0x3021, 0x3029), (0x3400, 0x4dbf), (0x4e00, 0x9fff), (0xf900, 0xfaff), (0x20000, 0x3134f)]),
            "Hiragana" | "Hira" => |c| within(c, &[(0x3041, 0x309f)]),
            "Katakana" | "Kana" => |c| within(c, &[(0x30a1, 0x30ff), (0x31f0, 0x31ff), (0xff66, 0xff9d)]),
            "Hangul" | "Hang" => |c| within(c, &[(0x1100, 0x11ff), (0x3131, 0x318e), (0xac00, 0xd7a3)]),
            "Arabic" | "Arab" => |c| within(c, &[(0x600, 0x6ff), (0x750, 0x77f), (0x8a0, 0x8ff), (0xfb50, 0xfdff), (0xfe70, 0xfeff)]),
            "Hebrew" | "Hebr" => |c| within(c, &[(0x591, 0x5f4), (0xfb1d, 0xfb4f)]),
            "Syriac" | "Syrc" => |c| within(c, &[(0x700, 0x74f), (0x860, 0x86a)]),
            "Thaana" | "Thaa" => |c| within(c, &[(0x780, 0x7b1)]),
            "Nko" | "Nkoo" => |c| within(c, &[(0x7c0, 0x7ff)]),
            "Samaritan" | "Samr" => |c| within(c, &[(0x800, 0x83e)]),
            "Mandaic" | "Mand" => |c| within(c, &[(0x840, 0x85e)]),
            "Armenian" | "Armn" => |c| within(c, &[(0x531, 0x58f), (0xfb13, 0xfb17)]),
            "Bengali" | "Beng" => |c| within(c, &[(0x980, 0x9fe)]),
            "Gurmukhi" | "Guru" => |c| within(c, &[(0xa01, 0xa76)]),
            "Gujarati" | "Gujr" => |c| within(c, &[(0xa81, 0xaff)]),
            "Oriya" | "Orya" => |c| within(c, &[(0xb01, 0xb77)]),
            "Tamil" | "Taml" => |c| within(c, &[(0xb82, 0xbfa)]),
            "Telugu" | "Telu" => |c| within(c, &[(0xc00, 0xc7f)]),
            "Kannada" | "Knda" => |c| within(c, &[(0xc80, 0xcf3)]),
            "Malayalam" | "Mlym" => |c| within(c, &[(0xd00, 0xd7f)]),
            "Sinhala" | "Sinh" => |c| within(c, &[(0xd81, 0xdf4)]),
            "Lao" | "Laoo" => |c| within(c, &[(0xe81, 0xedf)]),
            "Tibetan" | "Tibt" => |c| within(c, &[(0xf00, 0xfda)]),
            "Myanmar" | "Mymr" => |c| within(c, &[(0x1000, 0x109f), (0xa9e0, 0xa9fe), (0xaa60, 0xaa7f)]),
            "Georgian" | "Geor" => |c| within(c, &[(0x10a0, 0x10ff), (0x1c90, 0x1cbf), (0x2d00, 0x2d2d)]),
            "Ethiopic" | "Ethi" => |c| within(c, &[(0x1200, 0x139f), (0x2d80, 0x2dde), (0xab01, 0xab2e)]),
            "Khmer" | "Khmr" => |c| within(c, &[(0x1780, 0x17f9), (0x19e0, 0x19ff)]),
            "Mongolian" | "Mong" => |c| within(c, &[(0x1800, 0x1801), (0x1804, 0x1804), (0x1806, 0x18aa)]),
            "Bopomofo" | "Bopo" => |c| within(c, &[(0x2ea, 0x2eb), (0x3105, 0x312f), (0x31a0, 0x31bf)]),
            "Thai" => |c| within(c, &[(0xe01, 0xe5b)]),
            "Devanagari" | "Deva" => |c| within(c, &[(0x900, 0x97f), (0xa8e0, 0xa8ff)]),
            _ => return None,
        });
    }
    Some(match name {
        "L" | "Letter" | "Alphabetic" | "Alpha" => char::is_alphabetic,
        "Lu" | "Uppercase_Letter" | "Uppercase" => char::is_uppercase,
        "Ll" | "Lowercase_Letter" | "Lowercase" => char::is_lowercase,
        "Lt" | "Lm" | "Lo" | "Other_Letter" | "Modifier_Letter" => |c| c.is_alphabetic() && !c.is_uppercase() && !c.is_lowercase(),
        "N" | "Number" => char::is_numeric,
        "Nd" | "Decimal_Number" => |c| c.is_numeric() && !c.is_alphabetic() && !within(c, &[(0xb2, 0xb3), (0xb9, 0xb9), (0xbc, 0xbe), (0x2070, 0x218b), (0x2460, 0x2793), (0x3192, 0x33ff)]),
        "M" | "Mark" | "Mn" | "Mc" | "Me" | "Enclosing_Mark" | "Spacing_Mark" | "Combining_Mark" | "Nonspacing_Mark" => is_mark,
        "P" | "Punctuation" | "punct" | "Po" | "Ps" | "Pe" | "Pd" => is_punctuation,
        "S" | "Symbol" | "So" | "Sm" => is_symbol,
        "Sc" | "Currency_Symbol" => |c| "$¢£¤¥".contains(c) || within(c, &[(0x20a0, 0x20cf)]),
        "Z" | "Separator" | "Zs" | "Space_Separator" => |c| c.is_whitespace() && !c.is_control(),
        "White_Space" | "space" => char::is_whitespace,
        "Cc" | "Control" | "C" | "Other" => char::is_control,
        "ID_Start" | "IDS" | "XID_Start" => |c| c.is_alphabetic(),
        "ID_Continue" | "IDC" | "XID_Continue" => |c| c.is_alphanumeric() || c == '_' || is_mark(c),
        "Emoji" => |c| is_emoji(c) || "#*0123456789©®".contains(c),
        "Emoji_Presentation" | "Extended_Pictographic" | "RGI_Emoji" => is_emoji,
        "Emoji_Modifier" => |c| within(c, &[(0x1f3fb, 0x1f3ff)]),
        "Emoji_Component" => |c| within(c, &[(0x1f3fb, 0x1f3ff), (0x200d, 0x200d), (0xfe0f, 0xfe0f), (0x1f1e6, 0x1f1ff)]),
        "Regional_Indicator" => |c| within(c, &[(0x1f1e6, 0x1f1ff)]),
        "ASCII" => |c| c.is_ascii(),
        "ASCII_Hex_Digit" | "Hex_Digit" | "AHex" => |c| c.is_ascii_hexdigit(),
        "Any" => |_| true,
        _ => return None,
    })
}

struct Writer {
    steps: Vec<Step>,
    counters: usize,
    names: Vec<(String, usize)>,
    unicode: bool,
}

impl Writer {
    fn push(&mut self, step: Step) -> Read<usize> {
        if self.steps.len() > MAX_STEPS {
            return Err("Regular expression too large".into());
        }
        self.steps.push(step);
        Ok(self.steps.len() - 1)
    }

    fn write(&mut self, node: &Node, back: bool) -> Read<()> {
        match node {
            Node::Char(c) => drop(self.push(Step::Char(*c))?),
            Node::Any => drop(self.push(Step::Any)?),
            Node::Set(set) => drop(self.push(Step::Set(set.clone()))?),
            Node::Start => drop(self.push(Step::Start)?),
            Node::End => drop(self.push(Step::End)?),
            Node::Border(yes) => drop(self.push(Step::Border(*yes))?),
            Node::Back(n) => drop(self.push(Step::Back(vec![*n]))?),
            Node::NamedBack(name) => {
                let groups: Vec<usize> = self.names.iter().filter(|(k, _)| k == name).map(|n| n.1).collect();
                if groups.is_empty() {
                    return Err("Invalid named capture referenced".into());
                }
                self.push(Step::Back(groups))?;
            }
            Node::Seq(all) => {
                if back {
                    all.iter().rev().try_for_each(|n| self.write(n, back))?;
                } else {
                    all.iter().try_for_each(|n| self.write(n, back))?;
                }
            }
            Node::Or(all) => {
                let mut ends = Vec::new();
                for (i, n) in all.iter().enumerate() {
                    if i + 1 == all.len() {
                        self.write(n, back)?;
                        break;
                    }
                    let split = self.push(Step::Split(0, 0))?;
                    self.write(n, back)?;
                    ends.push(self.push(Step::Jump(0))?);
                    self.steps[split] = Step::Split(split + 1, self.steps.len());
                }
                for e in ends {
                    self.steps[e] = Step::Jump(self.steps.len());
                }
            }
            Node::Group(inner, i) => {
                self.push(Step::Save(i * 2 + back as usize))?;
                self.write(inner, back)?;
                self.push(Step::Save(i * 2 + !back as usize))?;
            }
            Node::Look { node, behind, negated } => {
                let look = self.push(Step::Look { negated: *negated, end: 0 })?;
                self.push(Step::Direction(*behind))?;
                self.write(node, *behind)?;
                self.push(Step::Done)?;
                self.steps[look] = Step::Look { negated: *negated, end: self.steps.len() };
            }
            Node::Repeat { max: 0, .. } => {}
            Node::Repeat { node, min, max, greedy, groups } => {
                if *greedy && !self.unicode && !back {
                    let one = match &**node {
                        Node::Char(c) => Some(Step::Char(*c)),
                        Node::Any => Some(Step::Any),
                        Node::Set(set) => Some(Step::Set(set.clone())),
                        _ => None,
                    };
                    if let Some(one) = one {
                        self.push(Step::Run { what: Rc::new(one), min: *min, max: *max })?;
                        return Ok(());
                    }
                }
                let forget = groups.0 < groups.1;
                if (*min, *max) == (0, 1) {
                    let split = self.push(Step::Split(0, 0))?;
                    let mark = self.counters;
                    self.counters += 1;
                    self.push(Step::Mark(mark))?;
                    self.write(node, back)?;
                    self.push(Step::Moved(mark))?;
                    let end = self.steps.len();
                    self.steps[split] = if *greedy { Step::Split(split + 1, end) } else { Step::Split(end, split + 1) };
                    return Ok(());
                }
                let (counter, mark) = (self.counters, self.counters + 1);
                self.counters += 2;
                self.push(Step::SetCounter(counter))?;
                let enter = self.push(Step::Jump(0))?;
                let body = self.push(Step::Mark(mark))?;
                if forget {
                    self.push(Step::Forget(groups.0, groups.1))?;
                }
                self.write(node, back)?;
                let end = self.push(Step::Loop { counter, mark, min: *min, max: *max, greedy: *greedy, body })?;
                self.steps[enter] = Step::Jump(end);
            }
        }
        Ok(())
    }
}

pub fn compile(source: &JsStr, flags: &JsStr) -> Result<Program, String> {
    let bad = || format!("Invalid flags supplied to RegExp constructor '{flags}'");
    let text = flags.to_string();
    let has = |c| text.contains(c);
    if text.chars().enumerate().any(|(i, c)| !"dgimsuvy".contains(c) || text[..i].contains(c)) || has('u') && has('v') {
        return Err(bad());
    }
    let unicode = has('u') || has('v');
    let units = source.units();
    let has_names = units.windows(3).enumerate().any(|(i, w)| w == [40, 63, 60] && !matches!(units.get(i + 3), Some(61 | 33)));
    let mut r = Reader { text: units, at: 0, unicode, sets: has('v'), groups: 0, names: Vec::new(), has_names, depth: 0 };
    let wrap = |e: String| format!("Invalid regular expression: /{source}/{flags}: {e}");
    let node = r.either().map_err(wrap)?;
    if r.at < units.len() {
        return Err(wrap("Unmatched ')'".into()));
    }
    let mut w = Writer { steps: Vec::new(), counters: 0, names: r.names, unicode };
    w.write(&node, false).map_err(wrap)?;
    w.push(Step::Done).map_err(wrap)?;
    Ok(Program {
        steps: w.steps,
        groups: r.groups,
        names: w.names,
        counters: w.counters,
        global: has('g'),
        ignore_case: has('i'),
        multiline: has('m'),
        dot_all: has('s'),
        unicode,
        sticky: has('y'),
        indices: has('d'),
    })
}

const NONE: usize = usize::MAX;

enum Waiting {
    Choice { step: usize, at: usize, back: bool },
    /// Fewer rounds of a [`Step::Run`]: any end from the first to the second.
    Shorter { step: usize, from: usize, to: usize },
    Saved(usize, usize),
    Counter(usize, usize),
    /// Where a look begins.
    Floor,
}

struct Matcher<'a> {
    p: &'a Program,
    text: &'a [u16],
    saved: Vec<usize>,
    counters: Vec<usize>,
    waiting: Vec<Waiting>,
    used: usize,
}

/// Why matching ended without an answer.
enum Trouble {
    Time,
    Memory,
}

impl Matcher<'_> {
    fn next(&self, at: usize) -> Option<(u32, usize)> {
        let first = *self.text.get(at)? as u32;
        if self.p.unicode && (0xd800..0xdc00).contains(&first) {
            if let Some(&second @ 0xdc00..=0xdfff) = self.text.get(at + 1) {
                return Some((0x10000 + ((first - 0xd800) << 10) + (second as u32 - 0xdc00), at + 2));
            }
        }
        Some((first, at + 1))
    }

    fn previous(&self, at: usize) -> Option<(u32, usize)> {
        let last = *self.text.get(at.checked_sub(1)?)? as u32;
        if self.p.unicode && (0xdc00..0xe000).contains(&last) && at > 1 {
            let first = self.text[at - 2] as u32;
            if (0xd800..0xdc00).contains(&first) {
                return Some((0x10000 + ((first - 0xd800) << 10) + (last - 0xdc00), at - 2));
            }
        }
        Some((last, at - 1))
    }

    fn fits(&self, step: &Step, c: u32) -> bool {
        match step {
            Step::Char(want) => c == *want || self.p.ignore_case && fold(c) == fold(*want),
            Step::Any => self.p.dot_all || !is_line_end(c),
            Step::Set(set) => {
                if self.p.ignore_case { set.has_folded(c) } else { set.has(c) }
            }
            _ => false,
        }
    }

    fn save(&mut self, i: usize, value: usize) {
        self.waiting.push(Waiting::Saved(i, self.saved[i]));
        self.saved[i] = value;
    }

    fn count(&mut self, i: usize, value: usize) {
        self.waiting.push(Waiting::Counter(i, self.counters[i]));
        self.counters[i] = value;
    }

    fn is_border(&self, at: usize) -> bool {
        let word = |i: Option<usize>| i.and_then(|i| self.text.get(i)).is_some_and(|&u| is_word(u as u32));
        word(at.checked_sub(1)) != word(Some(at))
    }

    /// Whether the steps from here on lead to an end.
    fn run(&mut self, start: usize, from: usize, time: &mut dyn FnMut() -> bool) -> Result<Option<usize>, Trouble> {
        let (mut step, mut at, mut back) = (start, from, false);
        self.waiting.push(Waiting::Floor);
        loop {
            self.used += 1;
            if self.used % 16384 == 0 && !time() {
                return Err(Trouble::Time);
            }
            if self.waiting.len() > MAX_WAITING {
                return Err(Trouble::Memory);
            }
            let p = self.p;
            let mut fine = true;
            match &p.steps[step] {
                one @ (Step::Char(_) | Step::Any | Step::Set(_)) => {
                    let found = if back { self.previous(at) } else { self.next(at) };
                    match found {
                        Some((c, next)) if self.fits(one, c) => (at, step) = (next, step + 1),
                        _ => fine = false,
                    }
                }
                Step::Run { what, min, max } => {
                    let end = self.text.len().min(at.saturating_add(*max as usize));
                    let mut to = at;
                    while to < end && self.fits(what, self.text[to] as u32) {
                        to += 1;
                    }
                    self.used += (to - at) / 16;
                    let least = at + *min as usize;
                    if to < least {
                        fine = false;
                    } else {
                        if to > least {
                            self.waiting.push(Waiting::Shorter { step: step + 1, from: least, to: to - 1 });
                        }
                        (at, step) = (to, step + 1);
                    }
                }
                Step::Split(a, b) => {
                    self.waiting.push(Waiting::Choice { step: *b, at, back });
                    step = *a;
                }
                Step::Jump(to) => step = *to,
                Step::Save(i) => {
                    self.save(*i, at);
                    step += 1;
                }
                Step::Forget(a, b) => {
                    for i in a * 2..b * 2 {
                        if self.saved[i] != NONE {
                            self.save(i, NONE);
                        }
                    }
                    step += 1;
                }
                Step::SetCounter(i) => {
                    self.count(*i, NONE);
                    step += 1;
                }
                Step::Loop { counter, mark, min, max, greedy, body } => {
                    // It is also reached once before the first round.
                    let done = self.counters[*counter].wrapping_add(1);
                    self.count(*counter, done);
                    if done > *min as usize && self.counters[*mark] == at {
                        fine = false;
                    } else if done < *min as usize {
                        step = *body;
                    } else if done >= *max as usize && *max != u32::MAX {
                        step += 1;
                    } else if *greedy {
                        self.waiting.push(Waiting::Choice { step: step + 1, at, back });
                        step = *body;
                    } else {
                        self.waiting.push(Waiting::Choice { step: *body, at, back });
                        step += 1;
                    }
                }
                Step::Mark(i) => {
                    self.count(*i, at);
                    step += 1;
                }
                Step::Moved(i) => {
                    fine = self.counters[*i] != at;
                    step += 1;
                }
                Step::Look { negated, end } => {
                    let floor = self.waiting.len();
                    let found = self.run(step + 1, at, time)?.is_some();
                    if found && !negated {
                        // What was saved stays, but there is only this one way.
                        let kept = self.waiting.split_off(floor);
                        self.waiting.extend(kept.into_iter().filter(|w| matches!(w, Waiting::Saved(..) | Waiting::Counter(..))));
                    } else {
                        while self.waiting.len() > floor {
                            self.undo();
                        }
                    }
                    fine = found != *negated;
                    step = *end;
                }
                Step::Back(groups) => {
                    let group = groups.iter().find(|&&g| self.saved[g * 2] != NONE && self.saved[g * 2 + 1] != NONE);
                    if let Some(&g) = group {
                        let (a, b) = (self.saved[g * 2], self.saved[g * 2 + 1]);
                        let len = b.saturating_sub(a);
                        let start = if back { at.checked_sub(len) } else { Some(at) };
                        let same = start.and_then(|s| self.text.get(s..s + len)).is_some_and(|other| {
                            let fold = |u: &u16| if p.ignore_case { fold(*u as u32) } else { *u as u32 };
                            self.text[a..a + len].iter().map(fold).eq(other.iter().map(fold))
                        });
                        self.used += len / 16;
                        fine = same;
                        if same {
                            at = if back { at - len } else { at + len };
                        }
                    }
                    step += 1;
                }
                Step::Start => {
                    fine = at == 0 || p.multiline && is_line_end(self.text[at - 1] as u32);
                    step += 1;
                }
                Step::End => {
                    fine = at == self.text.len() || p.multiline && is_line_end(self.text[at] as u32);
                    step += 1;
                }
                Step::Border(yes) => {
                    fine = self.is_border(at) == *yes;
                    step += 1;
                }
                Step::Direction(b) => {
                    back = *b;
                    step += 1;
                }
                Step::Done => return Ok(Some(at)),
            }
            if fine {
                continue;
            }
            // Back to the last place where there was another way.
            loop {
                match self.waiting.pop() {
                    Some(Waiting::Choice { step: s, at: a, back: b }) => {
                        (step, at, back) = (s, a, b);
                        break;
                    }
                    Some(Waiting::Shorter { step: s, from, to }) => {
                        if to > from {
                            self.waiting.push(Waiting::Shorter { step: s, from, to: to - 1 });
                        }
                        (step, at, back) = (s, to, false);
                        break;
                    }
                    Some(Waiting::Saved(i, v)) => self.saved[i] = v,
                    Some(Waiting::Counter(i, v)) => self.counters[i] = v,
                    Some(Waiting::Floor) | None => return Ok(None),
                }
            }
        }
    }

    fn undo(&mut self) {
        match self.waiting.pop() {
            Some(Waiting::Saved(i, v)) => self.saved[i] = v,
            Some(Waiting::Counter(i, v)) => self.counters[i] = v,
            _ => {}
        }
    }
}

/// Where all groups are, in units; [`usize::MAX`] for those that take no part.
pub fn find(vm: &mut Vm, p: &Program, text: &JsStr, from: usize) -> Res<Option<Vec<usize>>> {
    let units = text.units();
    let mut m = Matcher { p, text: units, saved: vec![NONE; (p.groups + 1) * 2], counters: vec![0; p.counters], waiting: Vec::new(), used: 0 };
    let mut stopped = Ok(());
    let first = match &p.steps[0] {
        Step::Char(c) if !p.ignore_case && *c < 0xd800 => Some(*c as u16),
        _ => None,
    };
    let mut at = from;
    while at <= units.len() {
        if let (Some(first), false) = (first, p.sticky) {
            match units[at..].iter().position(|&u| u == first) {
                Some(skip) => at += skip,
                None => return Ok(None),
            }
        }
        let mut time = || {
            stopped = vm.check_time();
            stopped.is_ok()
        };
        match m.run(0, at, &mut time) {
            Ok(Some(end)) => {
                (m.saved[0], m.saved[1]) = (at, end);
                return Ok(Some(m.saved));
            }
            Ok(None) => {}
            Err(Trouble::Time) => return Err(stopped.err().unwrap_or(Value::Undefined)),
            Err(Trouble::Memory) => return Err(vm.range_error("The regular expression needs too much memory")),
        }
        if p.sticky {
            break;
        }
        m.waiting.clear();
        m.saved.fill(NONE);
        at = m.next(at).map_or(at + 1, |n| n.1);
    }
    Ok(None)
}

pub fn create(vm: &mut Vm, source: &JsStr, flags: &JsStr, proto: Option<Obj>) -> Res {
    let program = match compile(source, flags) {
        Ok(p) => Rc::new(p),
        Err(e) => return Err(vm.error(vm.protos.syntax_error, &e)),
    };
    let proto = proto.unwrap_or(vm.protos.regexp);
    let o = vm.heap.alloc(Some(proto), Kind::Regex(Box::new(Regex { program, source: source.clone(), flags: flags.clone() })));
    vm.put(o, n::last_index, Value::Num(0.0), WRITABLE);
    Ok(o.into())
}

fn regex_of(vm: &Vm, v: &Value) -> Option<(Obj, Regex)> {
    let o = v.as_obj()?;
    if let Kind::Regex(r) = &vm.obj(o).kind { Some((o, (**r).clone())) } else { None }
}

fn this_regex(vm: &mut Vm, a: &Args) -> Res<(Obj, Regex)> {
    match regex_of(vm, &a.this) {
        Some(r) => Ok(r),
        None => Err(vm.type_error("Receiver is not a RegExp")),
    }
}

/// Finds the next match, minding `lastIndex`.
fn step(vm: &mut Vm, o: Obj, r: &Regex, text: &JsStr) -> Res<Option<Vec<usize>>> {
    let moves = r.program.global || r.program.sticky;
    let from = if moves {
        let last = vm.get_obj(o, n::last_index)?;
        vm.to_length(&last)?
    } else {
        0
    };
    let found = if from > text.len() { None } else { find(vm, &r.program, text, from)? };
    if moves {
        let next = found.as_ref().map_or(0, |f| f[1]);
        vm.set_or_fail(&o.into(), n::last_index, Value::Num(next as f64))?;
    }
    Ok(found)
}

fn group(text: &JsStr, found: &[usize], i: usize) -> Value {
    match (found.get(i * 2), found.get(i * 2 + 1)) {
        (Some(&a), Some(&b)) if a != NONE && b != NONE => text.slice(a, b).into(),
        _ => Value::Undefined,
    }
}

fn groups_object(vm: &mut Vm, p: &Program, each: impl Fn(&mut Vm, usize) -> Value) -> Value {
    if p.names.is_empty() {
        return Value::Undefined;
    }
    let o = vm.heap.alloc(None, Kind::Plain);
    for (name, i) in &p.names {
        let key = vm.key(name);
        let v = each(vm, *i);
        // Two groups can have the same name if only one can take part.
        if v.is_undefined() && vm.obj(o).props.get(key).is_some() {
            continue;
        }
        vm.put(o, key, v, ALL);
    }
    o.into()
}

fn result(vm: &mut Vm, p: &Program, text: &JsStr, found: &[usize]) -> Value {
    let list = (0..=p.groups).map(|i| group(text, found, i)).collect();
    let o = vm.array(list);
    vm.put(o, n::index, Value::Num(found[0] as f64), ALL);
    vm.put(o, n::input, text.clone().into(), ALL);
    let groups = groups_object(vm, p, |_, i| group(text, found, i));
    vm.put(o, n::groups, groups, ALL);
    if p.indices {
        let place = |vm: &mut Vm, i: usize| {
            if found[i * 2] == NONE {
                return Value::Undefined;
            }
            vm.array(vec![Value::Num(found[i * 2] as f64), Value::Num(found[i * 2 + 1] as f64)]).into()
        };
        let list = (0..=p.groups).map(|i| place(vm, i)).collect();
        let all = vm.array(list);
        let groups = groups_object(vm, p, place);
        vm.put(all, n::groups, groups, ALL);
        vm.put(o, n::indices, all.into(), ALL);
    }
    o.into()
}

fn exec(vm: &mut Vm, a: &Args) -> Res {
    let (o, r) = this_regex(vm, a)?;
    let text = vm.to_str(&a.get(vm, 0))?;
    Ok(match step(vm, o, &r, &text)? {
        Some(found) => result(vm, &r.program, &text, &found),
        None => Value::Null,
    })
}

/// All matches if the expression is global, or else the first.
fn all(vm: &mut Vm, o: Obj, r: &Regex, text: &JsStr) -> Res<Vec<Vec<usize>>> {
    if !r.program.global {
        return Ok(step(vm, o, r, text)?.into_iter().collect());
    }
    let mut out = Vec::new();
    let mut from = 0;
    while from <= text.len() {
        let Some(found) = find(vm, &r.program, text, from)? else { break };
        from = if found[1] == found[0] { after(text, found[1], r.program.unicode) } else { found[1] };
        out.push(found);
        vm.check_room(out.len() * (24 + 16 * (r.program.groups + 1)))?;
    }
    vm.set_or_fail(&o.into(), n::last_index, Value::Num(0.0))?;
    Ok(out)
}

fn after(text: &JsStr, at: usize, unicode: bool) -> usize {
    let units = text.units();
    let pair = unicode && at + 1 < units.len() && (0xd800..0xdc00).contains(&units[at]) && (0xdc00..0xe000).contains(&units[at + 1]);
    at + 1 + pair as usize
}

/// Fills `$1` and the like into the text that comes instead of a match.
pub fn substitute(out: &mut Vec<u16>, with: &[u16], text: &JsStr, found: &[usize], names: &[(String, usize)]) {
    let units = text.units();
    let count = found.len() / 2;
    let put = |out: &mut Vec<u16>, i: usize| {
        if found[i * 2] != NONE && found[i * 2 + 1] != NONE {
            out.extend_from_slice(&units[found[i * 2]..found[i * 2 + 1]]);
        }
    };
    let digit = |u: Option<&u16>| u.filter(|u| (48..58).contains(*u)).map(|u| (*u - 48) as usize);
    let mut i = 0;
    // Whoever calls this refuses what is longer.
    while i < with.len() && out.len() <= crate::string::MAX_LENGTH {
        if with[i] != b'$' as u16 {
            out.push(with[i]);
            i += 1;
            continue;
        }
        let next = with.get(i + 1);
        match next.map(|&u| u as u8 as char).filter(|_| next.is_some_and(|&u| u < 128)) {
            Some('$') => out.push(b'$' as u16),
            Some('&') => put(out, 0),
            Some('`') => out.extend_from_slice(&units[..found[0]]),
            Some('\'') => out.extend_from_slice(&units[found[1]..]),
            Some('0'..='9') => {
                let one = digit(next).unwrap();
                let two = digit(with.get(i + 2)).map(|d| one * 10 + d);
                match two.filter(|t| (1..count).contains(t)) {
                    Some(t) => {
                        put(out, t);
                        i += 1;
                    }
                    None if (1..count).contains(&one) => put(out, one),
                    None => out.extend_from_slice(&with[i..i + 2]),
                }
            }
            Some('<') if !names.is_empty() => {
                let Some(end) = with[i..].iter().position(|&u| u == b'>' as u16) else {
                    out.push(b'$' as u16);
                    i += 1;
                    continue;
                };
                let name = String::from_utf16_lossy(&with[i + 2..i + end]);
                names.iter().filter(|(k, _)| *k == name).for_each(|(_, g)| put(out, *g));
                i += end + 1;
                continue;
            }
            _ => {
                out.push(b'$' as u16);
                i += 1;
                continue;
            }
        }
        i += 2;
    }
}

fn replace(vm: &mut Vm, a: &Args) -> Res {
    let (o, r) = this_regex(vm, a)?;
    let text = vm.to_str(&a.get(vm, 0))?;
    let with = a.get(vm, 1);
    let calls = vm.is_callable(&with);
    let template = if calls { "".into() } else { vm.to_str(&with)? };
    let found = all(vm, o, &r, &text)?;
    if found.is_empty() {
        return Ok(text.into());
    }
    let mut out = Vec::with_capacity(text.len());
    let mut end = 0;
    for f in &found {
        out.extend_from_slice(&text.units()[end..f[0]]);
        if calls {
            let mut args: Vec<Value> = (0..=r.program.groups).map(|i| group(&text, f, i)).collect();
            args.push(Value::Num(f[0] as f64));
            args.push(text.clone().into());
            let groups = groups_object(vm, &r.program, |_, i| group(&text, f, i));
            if !groups.is_undefined() {
                args.push(groups);
            }
            let part = vm.call(&with, &Value::Undefined, &args)?;
            out.extend_from_slice(vm.to_str(&part)?.units());
        } else {
            substitute(&mut out, template.units(), &text, f, &r.program.names);
        }
        if out.len() > crate::string::MAX_LENGTH {
            return Err(vm.range_error("Invalid string length"));
        }
        end = f[1];
    }
    out.extend_from_slice(&text.units()[end..]);
    Ok(JsStr::new(out).into())
}

pub(crate) fn install(vm: &mut Vm) {
    use crate::builtins::{class, getter, method, methods, species};
    let proto = vm.protos.regexp;
    let c = class(vm, "RegExp", 2, proto, |vm, a| {
        let (pattern, flags) = (a.get(vm, 0), a.get(vm, 1));
        let known = regex_of(vm, &pattern);
        if a.new_target.is_none() && known.is_some() && flags.is_undefined() {
            return Ok(pattern);
        }
        let source = match &known {
            Some((_, r)) => r.source.clone(),
            None if pattern.is_undefined() => "".into(),
            None => vm.to_str(&pattern)?,
        };
        let flags = match (&known, flags.is_undefined()) {
            (Some((_, r)), true) => r.flags.clone(),
            (None, true) => "".into(),
            _ => vm.to_str(&flags)?,
        };
        let proto = match &a.new_target {
            Some(t) => Some(vm.proto_for(t, vm.protos.regexp)?),
            None => None,
        };
        create(vm, &source, &flags, proto)
    });
    species(vm, c);
    methods(vm, proto, &[
        ("exec", 1, exec),
        ("test", 1, |vm, a| {
            let (o, r) = this_regex(vm, a)?;
            let text = vm.to_str(&a.get(vm, 0))?;
            Ok(Value::Bool(step(vm, o, &r, &text)?.is_some()))
        }),
        ("toString", 0, |vm, a| {
            let Value::Obj(o) = a.this else { return Err(vm.type_error("Receiver is not an object")) };
            let (source, flags) = (vm.get_obj(o, n::source)?, vm.get_obj(o, n::flags)?);
            Ok(format!("/{}/{}", vm.to_text(&source)?, vm.to_text(&flags)?).into())
        }),
        ("compile", 2, |_, a| Ok(a.this.clone())),
    ]);
    getter(vm, proto, "source", |vm, a| {
        let Some((_, r)) = regex_of(vm, &a.this) else { return Ok("(?:)".into()) };
        if r.source.is_empty() {
            return Ok("(?:)".into());
        }
        let (mut out, mut inside, mut escaped) = (Vec::new(), false, false);
        for &u in r.source.units() {
            match u {
                10 => out.extend("\\n".encode_utf16()),
                47 if !inside && !escaped => out.extend("\\/".encode_utf16()),
                _ => out.push(u),
            }
            match u {
                91 if !escaped => inside = true,
                93 if !escaped => inside = false,
                _ => {}
            }
            escaped = u == 92 && !escaped;
        }
        Ok(JsStr::new(out).into())
    });
    getter(vm, proto, "flags", |vm, a| {
        let Some((_, r)) = regex_of(vm, &a.this) else { return Ok("".into()) };
        let mut flags: Vec<char> = r.flags.to_string().chars().collect();
        flags.sort();
        Ok(flags.into_iter().collect::<String>().into())
    });
    macro_rules! flags {
        ($($name:literal $flag:literal),*) => {$(
            getter(vm, proto, $name, |vm, a| Ok(regex_of(vm, &a.this).map_or(Value::Undefined, |(_, r)| Value::Bool(r.flags.to_string().contains($flag)))));
        )*};
    }
    flags!("global" 'g', "ignoreCase" 'i', "multiline" 'm', "dotAll" 's', "unicode" 'u', "unicodeSets" 'v', "sticky" 'y', "hasIndices" 'd');
    method(vm, proto, n::sym_replace, 2, replace);
    method(vm, proto, n::sym_match, 1, |vm, a| {
        let (o, r) = this_regex(vm, a)?;
        if !r.program.global {
            return exec(vm, a);
        }
        let text = vm.to_str(&a.get(vm, 0))?;
        let found = all(vm, o, &r, &text)?;
        if found.is_empty() {
            return Ok(Value::Null);
        }
        let list = found.iter().map(|f| group(&text, f, 0)).collect();
        Ok(vm.array(list).into())
    });
    method(vm, proto, n::sym_match_all, 1, |vm, a| {
        let (o, r) = this_regex(vm, a)?;
        let text = vm.to_str(&a.get(vm, 0))?;
        let mut found = Vec::new();
        let last = vm.get_obj(o, n::last_index)?;
        let mut from = vm.to_length(&last)?;
        while from <= text.len() {
            let Some(f) = find(vm, &r.program, &text, from)? else { break };
            from = if f[1] == f[0] { after(&text, f[1], r.program.unicode) } else { f[1] };
            found.push(result(vm, &r.program, &text, &f));
            if !r.program.global {
                break;
            }
        }
        let list = vm.array(found);
        Ok(vm.heap.alloc(Some(vm.protos.array_iterator), Kind::Iter(Box::new(Iter::Array { array: list, at: 0 }))).into())
    });
    method(vm, proto, n::sym_search, 1, |vm, a| {
        let (_, r) = this_regex(vm, a)?;
        let text = vm.to_str(&a.get(vm, 0))?;
        Ok(Value::Num(find(vm, &r.program, &text, 0)?.map_or(-1.0, |f| f[0] as f64)))
    });
    method(vm, proto, n::sym_split, 2, |vm, a| {
        let (_, r) = this_regex(vm, a)?;
        let text = vm.to_str(&a.get(vm, 0))?;
        let limit = a.get(vm, 1);
        let limit = if limit.is_undefined() { usize::MAX } else { crate::number::to_uint32(vm.to_number(&limit)?) as usize };
        let mut out: Vec<Value> = Vec::new();
        if text.is_empty() {
            if find(vm, &r.program, &text, 0)?.is_none() && limit > 0 {
                out.push(text.into());
            }
            return Ok(vm.array(out).into());
        }
        let (mut start, mut from) = (0, 0);
        while from < text.len() && out.len() < limit {
            let Some(f) = find(vm, &r.program, &text, from)? else { break };
            // Nothing at the very place where the last part ended is no cut.
            if f[1] == start || f[0] >= text.len() {
                from = after(&text, from.max(f[0]), r.program.unicode);
                continue;
            }
            vm.check_room(out.len() * 16)?;
            out.push(text.slice(start, f[0]).into());
            out.extend((1..=r.program.groups).map(|i| group(&text, &f, i)));
            start = f[1];
            from = f[1];
        }
        if out.len() < limit {
            out.push(text.slice(start, text.len()).into());
        }
        out.truncate(limit);
        Ok(vm.array(out).into())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(pattern: &str, flags: &str, text: &str) -> Option<Vec<String>> {
        let mut vm = Vm::new(crate::vm::Env::default(), Box::new(()));
        let p = compile(&pattern.into(), &flags.into()).unwrap();
        let text = text.into();
        let f = find(&mut vm, &p, &text, 0).ok().unwrap()?;
        Some((0..=p.groups).map(|i| if let Value::Str(s) = group(&text, &f, i) { s.to_string() } else { "-".into() }).collect())
    }

    #[test]
    fn matching() {
        let cases = [
            ("a+b", "", "xaaab", "aaab"),
            ("(a|ab)(c|bcd)(d*)", "", "abcd", "abcd,a,bcd,"),
            ("(z)((a+)?(b+)?(c))*", "", "zaacbbbcac", "zaacbbbcac,z,ac,a,-,c"),
            ("^(?:(\\d+)px|(\\w+))$", "", "12px", "12px,12,-"),
            ("<(\\w+)>.*?</\\1>", "", "<b>x</b></b>", "<b>x</b>,b"),
            ("(?<=\\$)\\d+(?!\\d|\\.)", "", "$12.5 $42", "42"),
            ("(?<y>\\d{4})-(?<m>\\d\\d)", "", "on 2026-01-02", "2026-01,2026,01"),
            ("STRASSE", "i", "strasse", "strasse"),
            ("[^\\W\\d_]{2,3}?", "", "1abcd", "ab"),
            ("(?:a?)*?b", "", "aab", "aab"),
            ("(?=(a+))a*b\\1", "", "baaabac", "aba,a"),
            ("(?<=(\\d+)(\\d+))$", "", "1053", ",1,053"),
            ("^b", "m", "a\nb", "b"),
            ("\\bfoo\\b", "", "a foo.", "foo"),
            ("(a*)*", "", "b", ",-"),
            ("(?:){3}x", "", "x", "x"),
            ("[\\s\\S]", "", "\n", "\n"),
            ("a{,2}", "", "a{,2}", "a{,2}"),
        ];
        for (pattern, flags, text, want) in cases {
            assert_eq!(found(pattern, flags, text).map(|f| f.join(",")).as_deref(), Some(want), "/{pattern}/{flags}");
        }
        assert_eq!(found("^.$", "u", "😀").unwrap()[0], "😀");
        assert_eq!(found("^.$", "", "😀"), None);
        assert_eq!(found("^\\p{Lu}\\p{L}+$", "u", "Éa"), Some(vec!["Éa".into()]));
        assert_eq!(found("^[\\w--[a-c]]+$", "v", "def"), Some(vec!["def".into()]));
    }

    #[test]
    fn mistakes() {
        for (pattern, flags) in [("(", ""), (")", ""), ("[a", ""), ("*", ""), ("a**", ""), ("a{2,1}", ""), ("[b-a]", ""), ("\\", ""), ("a", "gg"), ("a", "x"), ("\\k<a>(?<b>x)", ""), ("{1}", "")] {
            assert!(compile(&pattern.into(), &flags.into()).is_err(), "/{pattern}/{flags}");
        }
        compile(&"(".repeat(100_000).as_str().into(), &"".into()).unwrap_err();
    }
}
