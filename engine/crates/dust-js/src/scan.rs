//! Cuts source text into words and signs.

use crate::names::{Key, Names, n};
use crate::string::JsStr;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    End,
    /// Keywords too; the parser knows them by their name.
    Name(Key),
    Private(Key),
    Num(f64),
    Big(String),
    Str(JsStr),
    /// A part of a template up to `${` or the end: as it comes out, as written, and whether it is the last.
    Template(Option<JsStr>, JsStr, bool),
    Sign(u32),
}

/// A sign of up to four characters as a number.
pub const fn sign(text: &str) -> u32 {
    let bytes = text.as_bytes();
    let mut n = 0;
    let mut i = 0;
    while i < bytes.len() {
        n = n << 8 | bytes[i] as u32;
        i += 1;
    }
    n
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub start: usize,
    pub end: usize,
    /// It is the first on its line.
    pub first: bool,
    /// Written with `\u`, and so never a keyword.
    pub escaped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxError {
    pub message: String,
    pub at: usize,
}

pub(crate) fn fail<T>(message: impl Into<String>, at: usize) -> Result<T, SyntaxError> {
    Err(SyntaxError { message: message.into(), at })
}

fn starts_name(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '$' || c == '_' || c > '\x7f' && c.is_alphabetic()
}

fn continues_name(c: char) -> bool {
    starts_name(c) || c.is_ascii_digit() || c == '\u{200c}' || c == '\u{200d}' || c > '\x7f' && (c.is_alphanumeric() || is_mark(c))
}

fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x483..=0x487 | 0x591..=0x5BD | 0x610..=0x61A | 0x64B..=0x669 | 0x900..=0x903 | 0x93A..=0x94F | 0x203F..=0x2040 | 0x20D0..=0x20F0 | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F)
}

pub(crate) fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\x0b' | '\x0c' | '\u{a0}' | '\u{feff}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}') || is_line_end(c)
}

pub(crate) fn is_line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

pub struct Scanner<'a> {
    pub text: &'a str,
    pub pos: usize,
}

impl<'a> Scanner<'a> {
    pub fn new(text: &'a str) -> Self {
        let pos = if text.starts_with("#!") { text.find('\n').unwrap_or(text.len()) } else { 0 };
        Self { text, pos }
    }

    fn byte(&self, ahead: usize) -> u8 {
        self.text.as_bytes().get(self.pos + ahead).copied().unwrap_or(0)
    }

    fn char(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    /// Goes past spaces and comments. Says whether a line ended.
    fn skip(&mut self) -> Result<bool, SyntaxError> {
        let mut first = self.pos == 0;
        loop {
            match self.byte(0) {
                b' ' | b'\t' => self.pos += 1,
                b'\n' | b'\r' => {
                    first = true;
                    self.pos += 1;
                }
                b'/' if self.byte(1) == b'/' => self.skip_line(),
                b'<' if self.text[self.pos..].starts_with("<!--") => self.skip_line(),
                b'-' if first && self.text[self.pos..].starts_with("-->") => self.skip_line(),
                b'/' if self.byte(1) == b'*' => {
                    let Some(len) = self.text[self.pos + 2..].find("*/") else { return fail("a comment does not end", self.pos) };
                    first |= self.text[self.pos..self.pos + 2 + len].contains(is_line_end);
                    self.pos += len + 4;
                }
                0..=0x7f => match self.char() {
                    Some('\x0b' | '\x0c') => self.pos += 1,
                    _ => return Ok(first),
                },
                _ => match self.char() {
                    Some(c) if is_space(c) => {
                        first |= is_line_end(c);
                        self.pos += c.len_utf8();
                    }
                    _ => return Ok(first),
                },
            }
        }
    }

    fn skip_line(&mut self) {
        self.pos += self.text[self.pos..].find(is_line_end).unwrap_or(self.text.len() - self.pos);
    }

    pub fn next(&mut self, names: &mut Names) -> Result<Token, SyntaxError> {
        let first = self.skip()?;
        let start = self.pos;
        let mut escaped = false;
        let tok = match self.char() {
            None => Tok::End,
            Some(c) if starts_name(c) || c == '\\' => {
                let (key, e) = self.name(names)?;
                escaped = e;
                Tok::Name(key)
            }
            Some('0'..='9') => self.number()?,
            Some('.') if self.byte(1).is_ascii_digit() => self.number()?,
            Some(q @ ('"' | '\'')) => self.string(q as u8)?,
            Some('`') => {
                self.pos += 1;
                self.template()?
            }
            Some('#') => {
                self.pos += 1;
                let from = self.pos;
                let _ = self.name(names)?;
                Tok::Private(names.of(&format!("#{}", &self.text[from..self.pos])))
            }
            Some(_) => self.sign()?,
        };
        Ok(Token { tok, start, end: self.pos, first, escaped })
    }

    fn name(&mut self, names: &mut Names) -> Result<(Key, bool), SyntaxError> {
        let start = self.pos;
        let bytes = self.text.as_bytes();
        while bytes.get(self.pos).is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$') {
            self.pos += 1;
        }
        if !matches!(self.byte(0), b'\\' | 0x80..) {
            if self.pos == start {
                return fail("a name was expected", start);
            }
            return Ok((names.of(&self.text[start..self.pos]), false));
        }
        let mut out = self.text[start..self.pos].to_string();
        let mut escaped = false;
        while let Some(c) = self.char() {
            if c == '\\' {
                escaped = true;
                self.pos += 1;
                if self.byte(0) != b'u' {
                    return fail("this escape can't be in a name", self.pos);
                }
                self.pos += 1;
                match self.unicode_escape().and_then(char::from_u32) {
                    Some(c) if continues_name(c) => out.push(c),
                    _ => return fail("this escape can't be in a name", self.pos),
                }
            } else if continues_name(c) {
                out.push(c);
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        if out.is_empty() {
            return fail("this character has no meaning here", self.pos);
        }
        Ok((names.of(&out), escaped))
    }

    /// After `\u`: four digits, or any number of them in braces.
    fn unicode_escape(&mut self) -> Option<u32> {
        let rest = &self.text[self.pos..];
        let (digits, len) = match rest.strip_prefix('{') {
            Some(after) => {
                let end = after.find('}')?;
                (&after[..end], end + 2)
            }
            None => (rest.get(..4)?, 4),
        };
        let fine = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_hexdigit());
        let code = u32::from_str_radix(digits, 16).ok().filter(|&c| fine && c <= 0x10ffff)?;
        self.pos += len;
        Some(code)
    }

    fn number(&mut self) -> Result<Tok, SyntaxError> {
        let start = self.pos;
        let radix = match (self.byte(0), self.byte(1) | 0x20) {
            (b'0', b'x') => 16,
            (b'0', b'o') => 8,
            (b'0', b'b') => 2,
            _ => 10,
        };
        let digits = |s: &mut Self, radix: u32| {
            let from = s.pos;
            while (s.byte(0) as char).is_digit(radix) || s.byte(0) == b'_' {
                s.pos += 1;
            }
            s.text[from..s.pos].replace('_', "")
        };
        if radix != 10 {
            self.pos += 2;
            let text = digits(self, radix);
            if text.is_empty() {
                return fail("a number was expected", start);
            }
            if self.byte(0) == b'n' {
                self.pos += 1;
                return Ok(Tok::Big(self.text[start..self.pos - 1].replace('_', "")));
            }
            return Ok(Tok::Num(from_digits(&text, radix)));
        }
        let mut text = digits(self, 10);
        if self.byte(0) == b'n' {
            self.pos += 1;
            return Ok(Tok::Big(text));
        }
        // The old way to write octal numbers.
        if text.len() > 1 && text.starts_with('0') && text.bytes().all(|b| (b'0'..b'8').contains(&b)) {
            return Ok(Tok::Num(from_digits(&text, 8)));
        }
        if self.byte(0) == b'.' {
            self.pos += 1;
            text.push('.');
            text += &digits(self, 10);
        }
        if self.byte(0) | 0x20 == b'e' {
            let sign = matches!(self.byte(1), b'+' | b'-') as usize;
            if self.byte(1 + sign).is_ascii_digit() {
                text.push_str(&self.text[self.pos..self.pos + 1 + sign]);
                self.pos += 1 + sign;
                text += &digits(self, 10);
            }
        }
        if self.char().is_some_and(starts_name) {
            return fail("a name can't follow a number directly", self.pos);
        }
        Ok(Tok::Num(text.parse().unwrap_or(f64::NAN)))
    }

    /// What follows a backslash. None if it makes no sense.
    fn escape(&mut self, out: &mut Vec<u16>, template: bool) -> Option<()> {
        let c = self.char()?;
        self.pos += c.len_utf8();
        let unit = match c {
            'n' => 10,
            't' => 9,
            'r' => 13,
            'b' => 8,
            'v' => 11,
            'f' => 12,
            '\r' => {
                if self.byte(0) == b'\n' {
                    self.pos += 1;
                }
                return Some(());
            }
            '\n' | '\u{2028}' | '\u{2029}' => return Some(()),
            'x' => {
                let digits = self.text.get(self.pos..self.pos + 2).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
                self.pos += 2;
                u16::from_str_radix(digits, 16).ok()?
            }
            'u' => {
                push_code(out, self.unicode_escape()?);
                return Some(());
            }
            '0' if !self.byte(0).is_ascii_digit() => 0,
            '0'..='7' if !template => {
                let mut n = c as u16 - 48;
                while (b'0'..b'8').contains(&self.byte(0)) && n * 8 + (self.byte(0) as u16 - 48) < 256 {
                    n = n * 8 + (self.byte(0) as u16 - 48);
                    self.pos += 1;
                }
                n
            }
            '0'..='9' if template => return None,
            c => {
                push_code(out, c as u32);
                return Some(());
            }
        };
        out.push(unit);
        Some(())
    }

    fn string(&mut self, quote: u8) -> Result<Tok, SyntaxError> {
        let start = self.pos;
        self.pos += 1;
        let mut out: Vec<u16> = Vec::new();
        loop {
            let from = self.pos;
            let bytes = self.text.as_bytes();
            while bytes.get(self.pos).is_some_and(|&b| b != quote && b != b'\\' && b != b'\n' && b != b'\r') {
                self.pos += 1;
            }
            out.extend(self.text[from..self.pos].encode_utf16());
            match self.byte(0) {
                b if b == quote => {
                    self.pos += 1;
                    return Ok(Tok::Str(JsStr::new(out)));
                }
                b'\\' => {
                    self.pos += 1;
                    if self.escape(&mut out, false).is_none() {
                        return fail("this escape has no meaning", self.pos);
                    }
                }
                _ => return fail("a string does not end", start),
            }
        }
    }

    /// From behind a "`", or behind the `}` of an inserted value.
    pub fn template(&mut self) -> Result<Tok, SyntaxError> {
        let start = self.pos;
        let mut out: Vec<u16> = Vec::new();
        let mut fine = true;
        loop {
            let from = self.pos;
            let bytes = self.text.as_bytes();
            while bytes.get(self.pos).is_some_and(|&b| b != b'`' && b != b'\\' && b != b'$' && b != b'\r') {
                self.pos += 1;
            }
            out.extend(self.text[from..self.pos].encode_utf16());
            let raw = |s: &Self| JsStr::from(s.text[start..s.pos].replace("\r\n", "\n").replace('\r', "\n"));
            if self.pos >= self.text.len() {
                return fail("a template does not end", start);
            }
            match self.byte(0) {
                b'`' => {
                    let raw = raw(self);
                    self.pos += 1;
                    return Ok(Tok::Template(fine.then(|| JsStr::new(out)), raw, true));
                }
                b'$' if self.byte(1) == b'{' => {
                    let raw = raw(self);
                    self.pos += 2;
                    return Ok(Tok::Template(fine.then(|| JsStr::new(out)), raw, false));
                }
                b'$' => {
                    out.push(b'$' as u16);
                    self.pos += 1;
                }
                b'\r' => {
                    out.push(10);
                    self.pos += if self.byte(1) == b'\n' { 2 } else { 1 };
                }
                _ => {
                    self.pos += 1;
                    fine &= self.escape(&mut out, true).is_some();
                }
            }
        }
    }

    /// A regular expression whose first `/` is at `start`: its pattern and flags.
    pub fn regex(&mut self, start: usize) -> Result<(JsStr, JsStr), SyntaxError> {
        self.pos = start + 1;
        let mut in_class = false;
        loop {
            let Some(c) = self.char().filter(|c| !is_line_end(*c)) else { return fail("a regular expression does not end", start) };
            self.pos += c.len_utf8();
            match c {
                '\\' => self.pos += self.char().map_or(0, char::len_utf8),
                '[' => in_class = true,
                ']' => in_class = false,
                '/' if !in_class => break,
                _ => {}
            }
        }
        let pattern = self.text[start + 1..self.pos - 1].into();
        let from = self.pos;
        while self.char().is_some_and(continues_name) {
            self.pos += 1;
        }
        Ok((pattern, self.text[from..self.pos].into()))
    }

    fn sign(&mut self) -> Result<Tok, SyntaxError> {
        const SIGNS: [&[&str]; 4] = [
            &[">>>="],
            &["===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "..."],
            &["=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "**"],
            &["{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "!", "~", "?", ":", "=", ".", "@"],
        ];
        let rest = &self.text.as_bytes()[self.pos..];
        for (i, signs) in SIGNS.iter().enumerate() {
            let len = 4 - i;
            let Some(found) = signs.iter().find(|s| rest.starts_with(s.as_bytes())) else { continue };
            // `a?.5:1` is a condition.
            if *found == "?." && rest.get(2).is_some_and(u8::is_ascii_digit) {
                continue;
            }
            self.pos += len;
            return Ok(Tok::Sign(sign(found)));
        }
        fail(format!("{:?} has no meaning here", self.char().unwrap_or(' ')), self.pos)
    }

    /// Where the bracket that belongs to the one at `open` is, and all those of the pairs
    /// between. Only roughly right about regular expressions, which is enough to tell whether
    /// something is the start of an arrow function.
    pub fn pairs(&self, open: usize, found: &mut crate::names::QuickMap<u32, u32>) {
        let bytes = self.text.as_bytes();
        let mut waiting: Vec<(u8, usize)> = Vec::new();
        let mut i = open;
        let mut last = b' ';
        let mut word = 0;
        while i < bytes.len() {
            let b = bytes[i];
            match b {
                b'(' | b'[' | b'{' => waiting.push((b, i)),
                b')' | b']' | b'}' => {
                    // A template goes on after what was inserted.
                    match waiting.pop() {
                        Some((b'(', at)) => drop(found.insert(at as u32, i as u32)),
                        Some((b'`', _)) => {
                            let mut s = Scanner { text: self.text, pos: i + 1 };
                            match s.template() {
                                Ok(Tok::Template(_, _, done)) => {
                                    if !done {
                                        waiting.push((b'`', i));
                                    }
                                    i = s.pos - 1;
                                }
                                _ => return,
                            }
                            last = b'`';
                            i += 1;
                            if waiting.is_empty() {
                                return;
                            }
                            continue;
                        }
                        _ => {}
                    }
                    if waiting.is_empty() {
                        return;
                    }
                }
                b'"' | b'\'' => {
                    i += 1;
                    while i < bytes.len() && bytes[i] != b {
                        i += 1 + (bytes[i] == b'\\') as usize;
                    }
                }
                b'`' => {
                    let mut s = Scanner { text: self.text, pos: i + 1 };
                    match s.template() {
                        Ok(Tok::Template(_, _, done)) => {
                            if !done {
                                waiting.push((b'`', i));
                            }
                            i = s.pos - 1;
                        }
                        _ => return,
                    }
                }
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    i += self.text[i..].find(is_line_end).unwrap_or(bytes.len() - i);
                    continue;
                }
                b'/' if bytes.get(i + 1) == Some(&b'*') => {
                    i += self.text[i + 2..].find("*/").map_or(bytes.len() - i, |n| n + 4);
                    continue;
                }
                b'/' => {
                    let value = last.is_ascii_alphanumeric() || last >= 0x80 || matches!(last, b'_' | b'$' | b')' | b']' | b'}' | b'"' | b'\'' | b'`');
                    let keyword = matches!(&self.text[word..].split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or(""), &"return" | &"typeof" | &"case" | &"in" | &"of" | &"delete" | &"void" | &"throw" | &"new" | &"else" | &"do")
                        && last.is_ascii_lowercase();
                    if !value || keyword {
                        let mut s = Scanner { text: self.text, pos: i };
                        if s.regex(i).is_ok() {
                            i = s.pos - 1;
                        }
                        last = b')';
                        i += 1;
                        continue;
                    }
                }
                _ => {}
            }
            let part = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
            if part(b) && !(i > 0 && part(bytes[i - 1])) {
                word = i;
            }
            if !b.is_ascii_whitespace() {
                last = b;
            }
            i += 1;
        }
    }
}

pub(crate) fn from_digits(text: &str, radix: u32) -> f64 {
    text.chars().fold(0.0, |n, c| n * radix as f64 + c.to_digit(radix).unwrap_or(0) as f64)
}

pub(crate) fn push_code(out: &mut Vec<u16>, code: u32) {
    if code > 0xffff {
        out.push((0xd800 + ((code - 0x10000) >> 10)) as u16);
        out.push((0xdc00 + ((code - 0x10000) & 0x3ff)) as u16);
    } else {
        out.push(code as u16);
    }
}

/// Words that can never be the name of a variable.
pub(crate) fn is_reserved(key: Key) -> bool {
    [
        n::break_, n::case, n::catch, n::class, n::const_, n::continue_, n::debugger, n::default, n::delete, n::do_, n::else_, n::enum_, n::export,
        n::extends, n::false_, n::finally, n::for_, n::function, n::if_, n::import, n::in_, n::instanceof, n::new, n::null, n::return_, n::super_,
        n::switch, n::this_, n::throw_, n::true_, n::try_, n::type_of, n::var, n::void, n::while_, n::with,
    ]
    .contains(&key)
}
