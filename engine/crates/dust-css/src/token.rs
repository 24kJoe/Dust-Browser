//! Cuts CSS into tokens.

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Ident(String),
    /// `name(`; the arguments and a `Close(')')` follow.
    Function(String),
    At(String),
    Hash(String),
    Str(String),
    Url(String),
    Number(f32),
    Percent(f32),
    /// A number with its unit in lower case.
    Dimension(f32, String),
    Delim(char),
    /// Characters from one to another, as in `U+0-7F`.
    Range(u32, u32),
    Space,
    Colon,
    Semicolon,
    Comma,
    Open(char),
    Close(char),
}

impl Token {
    pub fn is_ident(&self, name: &str) -> bool {
        matches!(self, Token::Ident(i) if i.eq_ignore_ascii_case(name))
    }
}

pub fn tokenize(css: &str) -> Vec<Token> {
    let mut lexer = Lexer { src: css, pos: 0, ranges: false };
    let mut out = Vec::new();
    while let Some(token) = lexer.token() {
        // Only here is `u+a` not a selector.
        match &token {
            Token::Ident(name) => lexer.ranges |= name.eq_ignore_ascii_case("unicode-range"),
            Token::Semicolon | Token::Open(_) | Token::Close(_) => lexer.ranges = false,
            _ => {}
        }
        // Whitespace only separates; one of it is enough.
        if token != Token::Space || out.last() != Some(&Token::Space) {
            out.push(token);
        }
    }
    out
}

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    /// What follows are ranges of characters.
    ranges: bool,
}

fn starts_name(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

fn in_name(c: char) -> bool {
    starts_name(c) || c.is_ascii_digit() || c == '-'
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.src[self.pos..].chars().nth(ahead)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip_space(&mut self) {
        while self.peek(0).is_some_and(|c| c.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    fn at_name(&self) -> bool {
        match self.peek(0) {
            Some('-') => self.peek(1).is_some_and(|c| starts_name(c) || c == '-' || c == '\\'),
            Some('\\') => self.peek(1).is_some_and(|c| c != '\n'),
            Some(c) => starts_name(c),
            None => false,
        }
    }

    fn at_number(&self) -> bool {
        let digit = |n| self.peek(n).is_some_and(|c: char| c.is_ascii_digit());
        match self.peek(0) {
            Some('+' | '-') => digit(1) || (self.peek(1) == Some('.') && digit(2)),
            Some('.') => digit(1),
            _ => digit(0),
        }
    }

    /// What follows a backslash.
    fn escape(&mut self) -> char {
        let hex = self.src[self.pos..].bytes().take(6).take_while(u8::is_ascii_hexdigit).count();
        if hex == 0 {
            return self.bump().unwrap_or('\u{fffd}');
        }
        let code = u32::from_str_radix(&self.src[self.pos..self.pos + hex], 16).unwrap_or(0);
        self.pos += hex;
        if self.peek(0).is_some_and(|c| c.is_ascii_whitespace()) {
            self.pos += 1;
        }
        char::from_u32(code).filter(|&c| c != '\0').unwrap_or('\u{fffd}')
    }

    fn name(&mut self) -> String {
        let mut out = String::new();
        while let Some(c) = self.peek(0) {
            if in_name(c) {
                self.bump();
                out.push(c);
            } else if c == '\\' {
                self.bump();
                out.push(self.escape());
            } else {
                break;
            }
        }
        out
    }

    fn string(&mut self, quote: char) -> String {
        let mut out = String::new();
        while let Some(c) = self.bump() {
            match c {
                _ if c == quote => break,
                '\\' if self.peek(0) == Some('\n') => {
                    self.bump();
                }
                '\\' => out.push(self.escape()),
                '\n' => break,
                _ => out.push(c),
            }
        }
        out
    }

    fn number(&mut self) -> f32 {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        let digits = |mut at: usize| {
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            at
        };
        let mut at = start + matches!(bytes[start], b'+' | b'-') as usize;
        at = digits(at);
        if bytes.get(at) == Some(&b'.') && bytes.get(at + 1).is_some_and(u8::is_ascii_digit) {
            at = digits(at + 1);
        }
        if matches!(bytes.get(at), Some(b'e' | b'E')) {
            let sign = matches!(bytes.get(at + 1), Some(b'+' | b'-')) as usize;
            if bytes.get(at + 1 + sign).is_some_and(u8::is_ascii_digit) {
                at = digits(at + 1 + sign);
            }
        }
        self.pos = at;
        // Sizes beyond this only come from mistakes, and would drown sums in rounding errors.
        self.src[start..at].parse::<f32>().unwrap_or(0.0).clamp(-1e7, 1e7)
    }

    fn url(&mut self) -> Option<String> {
        let before = self.pos;
        self.skip_space();
        if matches!(self.peek(0), Some('"' | '\'')) {
            let quote = self.bump()?;
            let text = self.string(quote);
            self.skip_space();
            if self.peek(0) == Some(')') {
                self.bump();
            }
            return Some(text);
        }
        let rest = &self.src[self.pos..];
        let Some(end) = rest.find(')') else {
            self.pos = before;
            return None;
        };
        self.pos += end + 1;
        Some(rest[..end].trim().to_string())
    }

    /// `U+26`, `U+0-7F` or `U+4??`.
    fn range(&mut self) -> Option<Token> {
        let rest = self.src[self.pos..].strip_prefix(['u', 'U'])?.strip_prefix('+')?;
        let count = |s: &str| s.bytes().take(6).take_while(|b| b.is_ascii_hexdigit() || *b == b'?').count();
        let number = |s: &str, any: &str| u32::from_str_radix(&s.replace('?', any), 16).ok();
        let first = &rest[..count(rest)];
        let (from, mut to) = (number(first, "0")?, number(first, "f")?);
        let mut length = first.len();
        if let Some(last) = rest[length..].strip_prefix('-')
            && let last = &last[..count(last)]
            && let Some(end) = number(last, "f")
        {
            (to, length) = (end, length + 1 + last.len());
        }
        self.pos += 2 + length;
        Some(Token::Range(from, to.min(0x10ffff)))
    }

    fn token(&mut self) -> Option<Token> {
        let c = self.peek(0)?;
        if c.is_ascii_whitespace() {
            self.skip_space();
            return Some(Token::Space);
        }
        if self.ranges
            && let Some(range) = self.range()
        {
            return Some(range);
        }
        let rest = &self.src[self.pos..];
        if let Some(comment) = rest.strip_prefix("/*") {
            self.pos += comment.find("*/").map_or(rest.len(), |at| at + 4);
            return self.token_after_comment();
        }
        for skipped in ["<!--", "-->"] {
            if rest.starts_with(skipped) {
                self.pos += skipped.len();
                return Some(Token::Space);
            }
        }
        if self.at_number() {
            let value = self.number();
            if self.peek(0) == Some('%') {
                self.bump();
                return Some(Token::Percent(value));
            }
            if self.at_name() {
                return Some(Token::Dimension(value, self.name().to_ascii_lowercase()));
            }
            return Some(Token::Number(value));
        }
        if self.at_name() {
            let name = self.name();
            if self.peek(0) == Some('(') {
                self.bump();
                if name.eq_ignore_ascii_case("url")
                    && let Some(url) = self.url()
                {
                    return Some(Token::Url(url));
                }
                return Some(Token::Function(name.to_ascii_lowercase()));
            }
            return Some(Token::Ident(name));
        }
        self.bump();
        Some(match c {
            '"' | '\'' => Token::Str(self.string(c)),
            '#' if self.peek(0).is_some_and(|c| in_name(c) || c == '\\') => Token::Hash(self.name()),
            '@' if self.at_name() => Token::At(self.name().to_ascii_lowercase()),
            ':' => Token::Colon,
            ';' => Token::Semicolon,
            ',' => Token::Comma,
            '(' | '[' | '{' => Token::Open(c),
            ')' | ']' | '}' => Token::Close(c),
            _ => Token::Delim(c),
        })
    }

    /// Many comments in a row must not become many calls inside each other.
    fn token_after_comment(&mut self) -> Option<Token> {
        while let Some(comment) = self.src[self.pos..].strip_prefix("/*") {
            self.pos += comment.find("*/").map_or(comment.len() + 2, |at| at + 4);
        }
        self.token()
    }
}

/// Where the bracket or function opened at `at` is closed; the end if it never is.
pub(crate) fn closing(tokens: &[Token], at: usize) -> usize {
    let mut depth = 0;
    for (i, token) in tokens.iter().enumerate().skip(at) {
        match token {
            Token::Open(_) | Token::Function(_) => depth += 1,
            Token::Close(_) => {
                depth -= 1;
                if depth <= 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

pub(crate) fn trim(mut tokens: &[Token]) -> &[Token] {
    while let [Token::Space, rest @ ..] = tokens {
        tokens = rest;
    }
    while let [rest @ .., Token::Space] = tokens {
        tokens = rest;
    }
    tokens
}

/// Splits at the commas that are not inside brackets.
pub(crate) fn split_commas(tokens: &[Token]) -> Vec<&[Token]> {
    let mut out = Vec::new();
    let (mut start, mut at) = (0, 0);
    while at < tokens.len() {
        match tokens[at] {
            Token::Open(_) | Token::Function(_) => at = closing(tokens, at),
            Token::Comma => {
                out.push(trim(&tokens[start..at]));
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    out.push(trim(&tokens[start.min(tokens.len())..]));
    out
}

/// Splits at whitespace; a function or bracket with its content is one part, and so is a "/".
pub(crate) fn components(tokens: &[Token]) -> Vec<&[Token]> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        let start = at;
        match tokens[at] {
            Token::Space => {
                at += 1;
                continue;
            }
            Token::Open(_) | Token::Function(_) => at = closing(tokens, at),
            _ => {}
        }
        at = (at + 1).min(tokens.len());
        out.push(&tokens[start..at]);
    }
    out
}

/// The name and the arguments, when `part` is one function.
pub(crate) fn function(part: &[Token]) -> Option<(&str, &[Token])> {
    let Token::Function(name) = part.first()? else { return None };
    let end = closing(part, 0);
    Some((name, trim(&part[1..end])))
}
