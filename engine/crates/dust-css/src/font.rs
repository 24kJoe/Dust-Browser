//! `@font-face`: fonts that a page brings along.

use crate::parser::{Declaration, Stylesheet};
use crate::token::{Token, components, function, split_commas};
use crate::{Environment, Token::*};

/// Where a font can come from.
#[derive(Clone, PartialEq, Debug)]
pub enum FontSource {
    /// One that is installed.
    Local(String),
    Url(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct FontFace {
    pub family: String,
    /// The first one that works is used.
    pub sources: Vec<FontSource>,
    /// The lightest and the heaviest it can be.
    pub weight: (u16, u16),
    pub italic: bool,
    /// The characters it is for, as first and last.
    pub ranges: Vec<(u32, u32)>,
}

impl FontFace {
    pub(crate) fn new(declarations: &[Declaration]) -> Option<Self> {
        let find = |name: &str| declarations.iter().rev().find(|d| d.name == name).map(|d| &d.value[..]);
        let family = match find("font-family")? {
            [Str(name)] => name.clone(),
            names => {
                let names: Option<Vec<&str>> = components(names).iter().map(|p| if let [Ident(name)] = p { Some(name.as_str()) } else { None }).collect();
                names?.join(" ")
            }
        };
        let sources: Vec<FontSource> = split_commas(find("src")?).into_iter().filter_map(source).collect();
        let weight = |part: &&[Token]| match part {
            [Number(n)] => Some(n.clamp(1.0, 1000.0) as u16),
            [Ident(name)] => Some(if name.eq_ignore_ascii_case("bold") { 700 } else { 400 }),
            _ => None,
        };
        let weights: Vec<u16> = components(find("font-weight").unwrap_or_default()).iter().filter_map(weight).collect();
        let (first, last) = (weights.first().copied().unwrap_or(400), weights.last().copied().unwrap_or(400));
        let ranges: Vec<(u32, u32)> = find("unicode-range").unwrap_or_default().iter().filter_map(|t| if let Range(a, b) = t { Some((*a, *b)) } else { None }).collect();
        Some(Self {
            family,
            weight: (first.min(last), first.max(last)),
            italic: matches!(find("font-style"), Some([Ident(style), ..]) if !style.eq_ignore_ascii_case("normal")),
            ranges: if ranges.is_empty() { vec![(0, 0x10ffff)] } else { ranges },
            sources,
        })
        .filter(|f| !f.sources.is_empty() && !f.family.is_empty())
    }

    pub fn covers(&self, c: char) -> bool {
        self.ranges.iter().any(|r| (r.0..=r.1).contains(&(c as u32)))
    }
}

/// One of the places in `src`, unless it is of a kind that is not known.
fn source(tokens: &[Token]) -> Option<FontSource> {
    let parts = components(tokens);
    if let Some(("local", name)) = function(parts.first()?) {
        let words: Vec<&str> = name.iter().filter_map(|t| if let Str(s) | Ident(s) = t { Some(s.as_str()) } else { None }).collect();
        return Some(FontSource::Local(words.join(" ")));
    }
    let [Url(url)] = parts.first()? else { return None };
    let known = |name: &str| ["woff2", "woff", "truetype", "opentype", "ttf", "otf"].iter().any(|k| name.to_ascii_lowercase().starts_with(k));
    let fits = parts.iter().filter_map(|p| function(p)).filter(|f| f.0 == "format").all(|(_, names)| names.iter().any(|t| matches!(t, Str(n) | Ident(n) if known(n))));
    (fits && !url.is_empty()).then(|| FontSource::Url(url.clone()))
}

impl Stylesheet {
    /// The fonts that count in a window like this one.
    pub fn fonts(&self, env: &Environment) -> impl Iterator<Item = &std::sync::Arc<FontFace>> {
        self.fonts.iter().filter(|(media, _)| media.iter().all(|query| env.matches(query))).map(|(_, font)| font)
    }
}
