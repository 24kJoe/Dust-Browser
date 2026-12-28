//! Media queries, and `@supports`.

use crate::token::{Token, closing, components, split_commas, trim};
use crate::value::Units;

/// What a page can ask about the window it is shown in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Environment {
    /// The viewport in CSS pixels.
    pub width: f32,
    pub height: f32,
    /// Device pixels per CSS pixel.
    pub scale: f32,
    pub dark: bool,
    /// Whoever looks at it wants nothing to move.
    pub still: bool,
}

impl Default for Environment {
    fn default() -> Self {
        Self { width: 1024.0, height: 768.0, scale: 1.0, dark: false, still: false }
    }
}

impl Environment {
    /// Whether a media query list applies. An empty one always does.
    pub fn matches(&self, query: &[Token]) -> bool {
        trim(query).is_empty() || split_commas(query).iter().any(|q| self.condition(q, 0) == Some(true))
    }

    /// Nothing if it can't be understood; such a query never applies, also not after a "not".
    fn condition(&self, query: &[Token], depth: usize) -> Option<bool> {
        if depth > 16 {
            return None;
        }
        let mut query = trim(query);
        if query.first()?.is_ident("not") {
            return self.condition(&query[1..], depth + 1).map(|b| !b);
        }
        if query.first()?.is_ident("only") {
            query = &query[1..];
        }
        let parts = components(query);
        let mut result = self.term(parts.first()?, depth)?;
        for pair in parts[1..].chunks(2) {
            let [[operator], term] = pair else { return None };
            let term = self.term(term, depth)?;
            if operator.is_ident("and") {
                result &= term;
            } else if operator.is_ident("or") {
                result |= term;
            } else {
                return None;
            }
        }
        Some(result)
    }

    fn term(&self, part: &[Token], depth: usize) -> Option<bool> {
        match part {
            [Token::Ident(medium)] => Some(matches!(medium.to_ascii_lowercase().as_str(), "all" | "screen")),
            [Token::Open('('), inner @ .., Token::Close(')')] => {
                let inner = trim(inner);
                let nested = matches!(inner.first(), Some(Token::Open('('))) || inner.first()?.is_ident("not");
                if nested { self.condition(inner, depth + 1) } else { self.feature(inner) }
            }
            _ => None,
        }
    }

    fn feature(&self, tokens: &[Token]) -> Option<bool> {
        let parts = components(tokens);
        match parts.as_slice() {
            [[Token::Ident(name)]] => {
                let name = name.to_ascii_lowercase();
                self.size(&name).map(|v| v > 0.0).or(Some(matches!(name.as_str(), "color" | "hover" | "any-hover" | "pointer" | "any-pointer")))
            }
            [[Token::Ident(name)], [Token::Colon], value @ ..] => {
                let name = name.to_ascii_lowercase();
                let (name, order) = match name.split_once('-') {
                    Some(("min", rest)) => (rest, Some(true)),
                    Some(("max", rest)) => (rest, Some(false)),
                    _ => (name.as_str(), None),
                };
                if let Some(actual) = self.size(name) {
                    let wanted = self.amount(value)?;
                    return Some(match order {
                        Some(true) => actual >= wanted,
                        Some(false) => actual <= wanted,
                        None => (actual - wanted).abs() < 0.01,
                    });
                }
                let [[Token::Ident(value)]] = value else { return Some(false) };
                Some(match name {
                    "orientation" => value == if self.height >= self.width { "portrait" } else { "landscape" },
                    "prefers-color-scheme" => value == if self.dark { "dark" } else { "light" },
                    "prefers-reduced-motion" => value == if self.still { "reduce" } else { "no-preference" },
                    "hover" | "any-hover" => value == "hover",
                    "pointer" | "any-pointer" => value == "fine",
                    "scripting" => value == "none",
                    "display-mode" => value == "browser",
                    "prefers-contrast" | "prefers-reduced-transparency" | "prefers-reduced-data" => value == "no-preference",
                    "forced-colors" | "inverted-colors" => value == "none",
                    _ => false,
                })
            }
            _ => self.range(tokens),
        }
    }

    /// `width >= 600px` and `400px <= width < 800px`.
    fn range(&self, tokens: &[Token]) -> Option<bool> {
        let mut sides = vec![Vec::new()];
        let mut operators = Vec::new();
        for token in tokens {
            match token {
                Token::Delim(c @ ('<' | '>' | '=')) => {
                    if *c == '=' && sides.last()?.is_empty() {
                        *operators.last_mut()? = match operators.last()? {
                            '<' => '≤',
                            _ => '≥',
                        };
                    } else {
                        operators.push(*c);
                        sides.push(Vec::new());
                    }
                }
                Token::Space => {}
                other => sides.last_mut()?.push(other.clone()),
            }
        }
        if operators.is_empty() {
            return None;
        }
        let value = |side: &Vec<Token>| match side.as_slice() {
            [Token::Ident(name)] => self.size(&name.to_ascii_lowercase()),
            _ => self.amount(&[side]),
        };
        let mut all = true;
        for (i, operator) in operators.iter().enumerate() {
            let (a, b) = (value(&sides[i])?, value(&sides[i + 1])?);
            all &= match operator {
                '<' => a < b,
                '≤' => a <= b,
                '>' => a > b,
                '≥' => a >= b,
                _ => (a - b).abs() < 0.01,
            };
        }
        Some(all)
    }

    fn size(&self, name: &str) -> Option<f32> {
        Some(match name {
            "width" | "inline-size" | "device-width" => self.width,
            "height" | "block-size" | "device-height" => self.height,
            "aspect-ratio" | "device-aspect-ratio" => self.width / self.height.max(1.0),
            "resolution" | "device-pixel-ratio" | "-webkit-device-pixel-ratio" => self.scale,
            _ => return None,
        })
    }

    fn amount(&self, parts: &[&[Token]]) -> Option<f32> {
        match parts {
            [[Token::Number(a)], [Token::Delim('/')], [Token::Number(b)]] => Some(a / b),
            [[Token::Number(n)]] => Some(*n),
            [[Token::Dimension(n, unit)]] if unit == "dppx" || unit == "x" => Some(*n),
            [[Token::Dimension(n, unit)]] if unit == "dpi" => Some(n / 96.0),
            [part] => Units { em: 16.0, rem: 16.0, width: self.width, height: self.height }.absolute(part),
            _ => None,
        }
    }
}

/// A box that can be asked for its size, as it was when it was last laid out.
#[derive(Clone, Debug, PartialEq)]
pub struct Container {
    pub width: f32,
    /// Only if this can be asked for too.
    pub height: Option<f32>,
    pub names: Vec<String>,
}

impl Container {
    /// Whether this is the one that is meant.
    pub(crate) fn answers(&self, name: Option<&str>, query: &[Token]) -> bool {
        let tall = |t: &Token| {
            matches!(t, Token::Ident(i) if { let i = i.to_ascii_lowercase(); i.ends_with("height") || i.ends_with("block-size") || i.ends_with("aspect-ratio") || i == "orientation" })
        };
        name.is_none_or(|n| self.names.iter().any(|own| own == n)) && (self.height.is_some() || !query.iter().any(tall))
    }

    pub(crate) fn matches(&self, query: &[Token], env: &Environment) -> bool {
        Environment { width: self.width, height: self.height.unwrap_or(0.0), ..*env }.matches(query)
    }
}

/// Whether an `@supports` condition holds. It tries the declaration out.
pub(crate) fn supports(condition: &[Token]) -> bool {
    fn test(tokens: &[Token], depth: usize) -> Option<bool> {
        if depth > 16 {
            return None;
        }
        let tokens = trim(tokens);
        if tokens.first()?.is_ident("not") {
            return test(&tokens[1..], depth + 1).map(|b| !b);
        }
        let mut result: Option<bool> = None;
        let mut any = false;
        let mut at = 0;
        while at < tokens.len() {
            match &tokens[at] {
                Token::Space => {}
                Token::Open('(') => {
                    let end = closing(tokens, at);
                    let inner = trim(&tokens[at + 1..end]);
                    let nested = matches!(inner.first()?, Token::Open('(')) || inner.first()?.is_ident("not");
                    let value = if nested { test(inner, depth + 1)? } else { crate::properties::is_supported(inner) };
                    result = Some(match result {
                        None => value,
                        Some(before) if any => before || value,
                        Some(before) => before && value,
                    });
                    at = end;
                }
                // selector(), font-tech() and so on.
                Token::Function(_) => {
                    result = Some(any && result.unwrap_or(false));
                    at = closing(tokens, at);
                }
                other if other.is_ident("or") => any = true,
                other if other.is_ident("and") => any = false,
                _ => return None,
            }
            at += 1;
        }
        result
    }
    test(condition, 0).unwrap_or(false)
}
