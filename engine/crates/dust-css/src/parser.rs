//! Stylesheets: rules, nested rules, `@media`, `@supports`, `@layer` and `@import`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::font::FontFace;
use crate::selector::{Selector, parse_nested};
use crate::token::{Token, closing, split_commas, tokenize, trim};

#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    /// In lower case, except for custom properties (`--Name`).
    pub name: String,
    pub value: Vec<Token>,
    pub important: bool,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
    /// The `@media` conditions around it; all have to be met.
    pub media: Vec<Vec<Token>>,
    /// The `@container` conditions around it: a name, if one is given, and what is asked.
    pub containers: Vec<(Option<String>, Vec<Token>)>,
    /// The `@layer` it is in, by its place in [`Stylesheet::layers`].
    pub layer: Option<usize>,
    /// No other rule has the same, except for copies.
    pub(crate) number: u64,
}

static NUMBER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub url: String,
    pub media: Vec<Token>,
}

#[derive(Clone, Debug, Default)]
pub struct Stylesheet {
    pub rules: Vec<Arc<Rule>>,
    pub imports: Vec<Import>,
    pub layers: Vec<String>,
    /// With the `@media` conditions around each.
    pub(crate) fonts: Vec<(Vec<Vec<Token>>, Arc<FontFace>)>,
    pub(crate) keyframes: Vec<(Vec<Vec<Token>>, Arc<Keyframes>)>,
    pub(crate) registered: Vec<Registered>,
}

impl Stylesheet {
    /// Adds everything from another one at the end.
    pub fn append(&mut self, mut more: Stylesheet) {
        for rule in &mut more.rules {
            let Some(l) = rule.layer else { continue };
            let layer = {
                let name = &more.layers[l];
                self.layers.iter().position(|n| n == name).unwrap_or_else(|| {
                    self.layers.push(name.clone());
                    self.layers.len() - 1
                })
            };
            // Under its old number it would be known with its old layer.
            let rule = Arc::make_mut(rule);
            (rule.layer, rule.number) = (Some(layer), NUMBER.fetch_add(1, Ordering::Relaxed));
        }
        self.rules.append(&mut more.rules);
        self.fonts.append(&mut more.fonts);
        self.keyframes.append(&mut more.keyframes);
        self.registered.append(&mut more.registered);
    }
}

/// What `@property` says about a custom property.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Registered {
    pub name: String,
    pub inherits: bool,
    pub initial: Option<Arc<[Token]>>,
}

/// What `@keyframes` holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keyframes {
    pub name: String,
    /// How far each is, from 0 to 1, in that order.
    pub frames: Vec<(f32, Vec<Declaration>)>,
}

/// Reads what stands between the braces of `@keyframes`.
pub fn parse_keyframes(css: &str, resolve: &dyn Fn(&str) -> String) -> Keyframes {
    keyframes(String::new(), &tokenize_with(css, resolve))
}

fn keyframes(name: String, tokens: &[Token]) -> Keyframes {
    let mut frames: Vec<(f32, Vec<Declaration>)> = Vec::new();
    let mut at = 0;
    while let Some(open) = tokens[at..].iter().position(|t| *t == Token::Open('{')).map(|i| at + i) {
        let close = closing(tokens, open).min(tokens.len());
        let inside = declarations(&tokens[(open + 1).min(close)..close]);
        for place in split_commas(&tokens[at..open]) {
            let place = match trim(place) {
                [Token::Percent(p)] if (0.0..=100.0).contains(p) => p / 100.0,
                [Token::Ident(word)] if word.eq_ignore_ascii_case("from") => 0.0,
                [Token::Ident(word)] if word.eq_ignore_ascii_case("to") => 1.0,
                _ => continue,
            };
            match frames.iter_mut().find(|f| f.0 == place) {
                Some(known) => known.1.extend(inside.iter().cloned()),
                None => frames.push((place, inside.clone())),
            }
        }
        at = (close + 1).min(tokens.len());
    }
    frames.sort_by(|a, b| a.0.total_cmp(&b.0));
    Keyframes { name, frames }
}

fn tokenize_with(css: &str, resolve: &dyn Fn(&str) -> String) -> Vec<Token> {
    let mut tokens = tokenize(css);
    for token in &mut tokens {
        if let Token::Url(url) = token
            && !url.is_empty()
        {
            *url = resolve(url);
        }
    }
    tokens
}

/// Reads a stylesheet. Whatever can't be understood is left out, as CSS wants it.
/// `resolve` makes the addresses in it absolute.
pub fn parse_stylesheet(css: &str, resolve: &dyn Fn(&str) -> String) -> Stylesheet {
    let tokens = tokenize_with(css, resolve);
    let mut sheet = Stylesheet::default();
    let scope = Scope { media: Vec::new(), containers: Vec::new(), layer: None, parents: None, depth: 0 };
    Parser { tokens: &tokens }.rules(0, tokens.len(), &scope, &mut sheet);
    for import in &mut sheet.imports {
        import.url = resolve(&import.url);
    }
    sheet
}

/// Whether a property with a value means something here.
pub fn supports(name: &str, value: &str) -> bool {
    parse_declarations(&format!("{name}: {value}"), &str::to_string).len() == 1 && crate::properties::is_supported(&tokenize(&format!("{name}: {value}")))
}

/// What `@supports` would say.
pub fn supports_condition(text: &str) -> bool {
    let tokens = tokenize(text);
    crate::media::supports(trim(&tokens)) || crate::media::supports(trim(&tokenize(&format!("({text})"))))
}

/// Reads what a `style` attribute holds. `resolve` makes the addresses in it absolute.
pub fn parse_declarations(css: &str, resolve: &dyn Fn(&str) -> String) -> Vec<Declaration> {
    declarations(&tokenize_with(css, resolve))
}

fn declarations(tokens: &[Token]) -> Vec<Declaration> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < tokens.len() {
        let end = declaration_end(tokens, at, tokens.len());
        out.extend(declaration(&tokens[at..end]));
        at = end + 1;
    }
    out
}

fn declaration_end(tokens: &[Token], mut at: usize, end: usize) -> usize {
    while at < end {
        match tokens[at] {
            Token::Semicolon => return at,
            Token::Open(_) | Token::Function(_) => at = closing(tokens, at),
            _ => {}
        }
        at += 1;
    }
    end
}

fn declaration(tokens: &[Token]) -> Option<Declaration> {
    let tokens = trim(tokens);
    let (Token::Ident(name), rest) = tokens.split_first()? else { return None };
    let rest = trim(rest);
    let (Token::Colon, value) = rest.split_first()? else { return None };
    let mut value = trim(value);
    let mut important = false;
    if let [before @ .., last] = value
        && last.is_ident("important")
        && let [before @ .., Token::Delim('!')] = trim(before)
    {
        important = true;
        value = trim(before);
    }
    let custom = name.starts_with("--");
    if value.is_empty() && !custom {
        return None;
    }
    let name = if custom { name.clone() } else { name.to_ascii_lowercase() };
    Some(Declaration { name, value: value.to_vec(), important })
}

/// What lies around the rules being read.
#[derive(Clone)]
struct Scope {
    media: Vec<Vec<Token>>,
    containers: Vec<(Option<String>, Vec<Token>)>,
    layer: Option<usize>,
    /// The selectors of the rule around it, for nested rules.
    parents: Option<Vec<Selector>>,
    depth: usize,
}

struct Parser<'a> {
    tokens: &'a [Token],
}

impl Parser<'_> {
    fn rules(&self, mut at: usize, end: usize, scope: &Scope, sheet: &mut Stylesheet) {
        if scope.depth > 24 {
            return;
        }
        let mut declarations = Vec::new();
        let own_place = sheet.rules.len();
        while at < end {
            match &self.tokens[at] {
                Token::Space | Token::Semicolon | Token::Close(_) => at += 1,
                Token::At(name) => {
                    let (block, next) = self.prelude(at + 1, end);
                    let prelude = trim(&self.tokens[at + 1..block.unwrap_or(next).min(end)]);
                    self.at_rule(name, prelude, block, scope, sheet);
                    at = next + 1;
                }
                _ => {
                    if scope.parents.is_some() && self.is_declaration(at, end) {
                        let stop = declaration_end(self.tokens, at, end);
                        declarations.extend(declaration(&self.tokens[at..stop]));
                        at = stop + 1;
                        continue;
                    }
                    let mut block = at;
                    let nested = scope.parents.is_some();
                    while block < end && self.tokens[block] != Token::Open('{') && !(nested && self.tokens[block] == Token::Semicolon) {
                        block += 1;
                    }
                    if self.tokens.get(block) == Some(&Token::Semicolon) && block < end {
                        // A declaration that makes no sense; the next one may.
                        at = block + 1;
                        continue;
                    }
                    if block >= end {
                        break;
                    }
                    let close = closing(self.tokens, block).min(end);
                    if let Some(selectors) = parse_nested(&self.tokens[at..block], scope.parents.as_deref()) {
                        let inner = Scope { parents: Some(selectors), depth: scope.depth + 1, ..scope.clone() };
                        self.rules(block + 1, close, &inner, sheet);
                    }
                    at = close + 1;
                }
            }
        }
        if let Some(parents) = &scope.parents
            && !declarations.is_empty()
        {
            // The rule itself comes before the ones nested in it.
            let rule = Rule { selectors: parents.clone(), declarations, media: scope.media.clone(), containers: scope.containers.clone(), layer: scope.layer, number: NUMBER.fetch_add(1, Ordering::Relaxed) };
            sheet.rules.insert(own_place, Arc::new(rule));
        }
    }

    /// Whether `name: value` begins here, and not a nested rule such as `a:hover { }`.
    fn is_declaration(&self, at: usize, end: usize) -> bool {
        let Token::Ident(name) = &self.tokens[at] else { return false };
        let colon = at + 1 + (self.tokens.get(at + 1) == Some(&Token::Space)) as usize;
        if self.tokens.get(colon) != Some(&Token::Colon) {
            return false;
        }
        name.starts_with("--")
            || !self.tokens[colon..end].iter().take_while(|t| **t != Token::Semicolon).any(|t| *t == Token::Open('{'))
    }

    /// Where the block of an at-rule begins, if it has one, and the last token of the rule.
    fn prelude(&self, mut at: usize, end: usize) -> (Option<usize>, usize) {
        while at < end {
            match self.tokens[at] {
                Token::Semicolon => return (None, at),
                Token::Open('{') => return (Some(at), closing(self.tokens, at).min(end)),
                _ => at += 1,
            }
        }
        (None, end)
    }

    fn at_rule(&self, name: &str, prelude: &[Token], block: Option<usize>, scope: &Scope, sheet: &mut Stylesheet) {
        let mut inner = Scope { depth: scope.depth + 1, ..scope.clone() };
        match name {
            "import" => {
                if let Some((Token::Url(url) | Token::Str(url), rest)) = prelude.split_first()
                    && sheet.rules.is_empty()
                {
                    sheet.imports.push(Import { url: url.clone(), media: trim(rest).to_vec() });
                }
                return;
            }
            "media" => inner.media.push(prelude.to_vec()),
            "supports" => {
                if !crate::media::supports(prelude) {
                    return;
                }
            }
            "layer" => {
                for name in split_commas(prelude) {
                    let name: String = name
                        .iter()
                        .map(|t| match t {
                            Token::Ident(i) => i.as_str(),
                            _ => ".",
                        })
                        .collect();
                    // A layer without a name is one of its own.
                    let known = sheet.layers.iter().position(|l| *l == name && !name.is_empty());
                    inner.layer = Some(known.unwrap_or_else(|| {
                        sheet.layers.push(name);
                        sheet.layers.len() - 1
                    }));
                }
            }
            "font-face" => {
                if let Some(block) = block
                    && let Some(font) = FontFace::new(&declarations(&self.tokens[block + 1..closing(self.tokens, block)]))
                {
                    sheet.fonts.push((scope.media.clone(), Arc::new(font)));
                }
                return;
            }
            "property" => {
                if let (Some(block), [Token::Ident(name)]) = (block, prelude)
                    && name.starts_with("--")
                {
                    let inside = declarations(&self.tokens[block + 1..closing(self.tokens, block).min(self.tokens.len())]);
                    let find = |what: &str| inside.iter().find(|d| d.name == what).map(|d| d.value.as_slice());
                    let inherits = !matches!(find("inherits"), Some([Token::Ident(word)]) if word.eq_ignore_ascii_case("false"));
                    sheet.registered.push(Registered { name: name.clone(), inherits, initial: find("initial-value").map(Into::into) });
                }
                return;
            }
            "keyframes" | "-webkit-keyframes" => {
                if let (Some(block), Some(Token::Ident(own) | Token::Str(own))) = (block, prelude.first()) {
                    let all = keyframes(own.clone(), &self.tokens[block + 1..closing(self.tokens, block).min(self.tokens.len())]);
                    sheet.keyframes.push((scope.media.clone(), Arc::new(all)));
                }
                return;
            }
            "container" => match prelude.split_first() {
                Some((Token::Ident(name), rest)) if !name.eq_ignore_ascii_case("not") => inner.containers.push((Some(name.clone()), trim(rest).to_vec())),
                Some(_) => inner.containers.push((None, prelude.to_vec())),
                None => return,
            },
            "scope" | "starting-style" => return,
            _ => return,
        }
        if let Some(block) = block {
            self.rules(block + 1, closing(self.tokens, block), &inner, sheet);
        }
    }
}
