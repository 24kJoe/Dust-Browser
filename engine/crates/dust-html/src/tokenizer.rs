//! Cuts HTML into tags, text and comments.

use crate::entities::decode;

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Doctype(String),
    Start { name: String, attrs: Vec<(String, String)>, self_closing: bool },
    End(String),
    Text(String),
    Comment(String),
}

/// More attributes than any honest element has; the rest are dropped.
const MAX_ATTRS: usize = 256;

pub struct Tokenizer<'a> {
    src: &'a str,
    pos: usize,
    /// Inside an element whose content is text up to its end tag, such as `<script>`.
    raw: Option<String>,
    /// With scripts, nobody sees what is in a `<noscript>`.
    scripting: bool,
}

impl<'a> Tokenizer<'a> {
    pub fn new(src: &'a str) -> Self {
        Self { src: src.strip_prefix('\u{feff}').unwrap_or(src), pos: 0, raw: None, scripting: false }
    }

    pub fn scripting(self, scripting: bool) -> Self {
        Self { scripting, ..self }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn peek(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    /// Takes everything before the first byte that `stop` accepts. `stop` only gets to see
    /// ASCII, so this always ends at a character boundary.
    fn take_until(&mut self, stop: impl Fn(u8) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.bytes().position(|b| b.is_ascii() && stop(b)).unwrap_or(rest.len());
        self.pos += end;
        &rest[..end]
    }

    /// Takes everything before `end`, and drops `end`. Without one, the rest of the page.
    fn take_through(&mut self, end: &str) -> &'a str {
        let rest = self.rest();
        match rest.find(end) {
            Some(at) => {
                self.pos += at + end.len();
                &rest[..at]
            }
            None => {
                self.pos = self.src.len();
                rest
            }
        }
    }

    /// Where `</name` is in the rest, whatever its case.
    fn find_end_tag(&self, name: &str) -> usize {
        let rest = self.rest().as_bytes();
        let mut at = 0;
        while let Some(found) = rest[at..].iter().position(|&b| b == b'<') {
            at += found;
            let after = &rest[at + 1..];
            if after.first() == Some(&b'/')
                && after.len() > name.len()
                && after[1..=name.len()].eq_ignore_ascii_case(name.as_bytes())
                && after.get(name.len() + 1).is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
            {
                return at;
            }
            at += 1;
        }
        rest.len()
    }

    fn text(&mut self) -> Token {
        // The first character always belongs to the text: a "<" gets here when it starts no tag.
        let rest = self.rest();
        let first = rest.chars().next().map_or(0, char::len_utf8);
        let end = rest[first..].find('<').map_or(rest.len(), |at| at + first);
        self.pos += end;
        Token::Text(decode(&rest[..end], false))
    }

    fn markup_declaration(&mut self) -> Token {
        self.pos += 2;
        let rest = self.rest();
        if let Some(comment) = rest.strip_prefix("--") {
            self.pos += 2;
            // "<!-->" and "<!--->" are whole, empty comments.
            for short in [">", "->"] {
                if comment.starts_with(short) {
                    self.pos += short.len();
                    return Token::Comment(String::new());
                }
            }
            return Token::Comment(self.take_through("-->").to_string());
        }
        if rest.get(..7).is_some_and(|w| w.eq_ignore_ascii_case("doctype")) {
            self.pos += 7;
            let text = self.take_through(">");
            return Token::Doctype(text.split_ascii_whitespace().next().unwrap_or("").to_ascii_lowercase());
        }
        if rest.starts_with("[CDATA[") {
            self.pos += 7;
            return Token::Text(self.take_through("]]>").to_string());
        }
        Token::Comment(self.take_through(">").to_string())
    }

    fn attributes(&mut self) -> (Vec<(String, String)>, bool) {
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            self.skip_space();
            match self.peek() {
                None => return (attrs, false),
                Some(b'>') => {
                    self.pos += 1;
                    return (attrs, false);
                }
                Some(b'/') => {
                    self.pos += 1;
                    if self.peek() == Some(b'>') {
                        self.pos += 1;
                        return (attrs, true);
                    }
                    continue;
                }
                Some(_) => {}
            }
            let start = self.pos;
            if self.peek() == Some(b'=') {
                self.pos += 1;
            }
            self.take_until(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'>' | b'/'));
            let name = self.src[start..self.pos].to_ascii_lowercase();
            self.skip_space();
            let mut value = String::new();
            if self.peek() == Some(b'=') {
                self.pos += 1;
                self.skip_space();
                let raw = match self.peek() {
                    Some(quote @ (b'"' | b'\'')) => {
                        self.pos += 1;
                        self.take_through(if quote == b'"' { "\"" } else { "'" })
                    }
                    _ => self.take_until(|b| b.is_ascii_whitespace() || b == b'>'),
                };
                value = decode(raw, true);
            }
            if attrs.len() < MAX_ATTRS && !attrs.iter().any(|(n, _)| *n == name) {
                attrs.push((name, value));
            }
        }
    }

    fn tag_name(&mut self) -> String {
        self.take_until(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/')).to_ascii_lowercase()
    }
}

impl Iterator for Tokenizer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        if self.pos >= self.src.len() {
            return None;
        }
        if let Some(name) = self.raw.take() {
            let end = self.find_end_tag(&name);
            if end > 0 {
                let text = &self.rest()[..end];
                self.pos += end;
                // A line feed right at the start is only there for looks.
                let text = if name == "textarea" { text.strip_prefix("\r\n").or(text.strip_prefix('\n')).unwrap_or(text) } else { text };
                let decoded = matches!(name.as_str(), "title" | "textarea");
                return Some(Token::Text(if decoded { decode(text, false) } else { text.to_string() }));
            }
        }
        let bytes = self.rest().as_bytes();
        if bytes[0] != b'<' {
            return Some(self.text());
        }
        match bytes.get(1) {
            Some(b'!') => Some(self.markup_declaration()),
            Some(b'?') => {
                self.pos += 1;
                Some(Token::Comment(self.take_through(">").to_string()))
            }
            Some(b'/') => match bytes.get(2) {
                Some(b) if b.is_ascii_alphabetic() => {
                    self.pos += 2;
                    let name = self.tag_name();
                    self.attributes();
                    Some(Token::End(name))
                }
                Some(_) => {
                    self.pos += 2;
                    Some(Token::Comment(self.take_through(">").to_string()))
                }
                None => Some(self.text()),
            },
            Some(b) if b.is_ascii_alphabetic() => {
                self.pos += 1;
                let name = self.tag_name();
                let (attrs, self_closing) = self.attributes();
                let is_raw = matches!(
                    name.as_str(),
                    "script" | "style" | "title" | "textarea" | "xmp" | "iframe" | "noembed" | "noframes"
                ) || name == "noscript" && self.scripting;
                if is_raw && !self_closing {
                    self.raw = Some(name.clone());
                }
                Some(Token::Start { name, attrs, self_closing })
            }
            _ => Some(self.text()),
        }
    }
}
