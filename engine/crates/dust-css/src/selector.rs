//! Selectors, and matching them against elements.

use std::cell::{Cell, RefCell};

use std::hash::Hasher;

use dust_html::{Document, Element, NodeData, NodeId};

use crate::fast::{FastMap, Quick};
use crate::token::{Token, closing, split_commas, tokenize, trim};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PseudoElement {
    Before,
    After,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Combinator {
    Descendant,
    Child,
    NextSibling,
    LaterSibling,
}

#[derive(Clone, PartialEq, Debug)]
enum Test {
    Tag(String),
    Defined,
    Popped,
    /// What a custom element says about itself.
    State(String),
    Id(String),
    Class(String),
    Attribute { name: String, operator: char, value: String, ignore_case: bool },
    /// `:nth-child(an+b)` and its relatives.
    Nth { a: i32, b: i32, of_type: bool, from_end: bool },
    Not(Vec<Selector>),
    /// Whether there is one like that inside, or after it.
    Has(Vec<(Combinator, Selector)>),
    /// The element that `:has()` is asked about.
    Anchor,
    Is(Vec<Selector>),
    Root,
    /// The element that a script searches in; the root without one.
    Scope,
    Empty,
    Link,
    Hover,
    Checked,
    Disabled,
    Enabled,
    Focus,
    FocusVisible,
    FocusWithin,
    PlaceholderShown,
    Required,
    Optional,
    ReadOnly,
    Valid,
    /// The element that shows the shadow tree that the rule is for, if it matches these.
    Host(Option<Vec<Selector>>),
    /// The same, if it or anything around it does.
    HostContext(Vec<Selector>),
    /// States that never come up here, such as `:visited`.
    Never,
}

/// Whether what someone does to it changes more than its attributes.
fn is_field(name: &str) -> bool {
    matches!(name, "input" | "option" | "select" | "textarea" | "button" | "fieldset" | "optgroup" | "form")
}

impl Test {
    /// Whether it is about what someone did to a field.
    fn is_state(&self) -> bool {
        use Test::*;
        matches!(
            self,
            Checked | Disabled | Enabled | PlaceholderShown | Required | Optional | ReadOnly | Valid
        )
    }
}

/// The classes, ids and attributes that some selectors ask for. No other makes a difference.
#[derive(Default)]
pub(crate) struct Mentioned {
    pub classes: FastMap<Box<str>, ()>,
    pub ids: FastMap<Box<str>, ()>,
    pub attributes: FastMap<Box<str>, ()>,
    /// Whether any asks if a custom element is defined.
    pub defined: bool,
}

impl Mentioned {
    pub(crate) fn add(&mut self, selector: &Selector) {
        selector.parts.iter().flat_map(|(tests, _)| tests).for_each(|t| self.test(t));
        selector.slotted.iter().for_each(|s| self.add(s));
        selector.part.iter().flat_map(|p| &p.1).for_each(|t| self.test(t));
    }

    fn test(&mut self, test: &Test) {
        match test {
            Test::Class(name) => _ = self.classes.insert(name.as_str().into(), ()),
            Test::Id(name) => _ = self.ids.insert(name.as_str().into(), ()),
            Test::Attribute { name, .. } => _ = self.attributes.insert(name.as_str().into(), ()),
            Test::Defined => self.defined = true,
            Test::Not(list) | Test::Is(list) | Test::Host(Some(list)) | Test::HostContext(list) => list.iter().for_each(|s| self.add(s)),
            Test::Has(list) => list.iter().for_each(|(_, s)| self.add(s)),
            _ => {}
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Selector {
    /// The rightmost part first; each with how it hangs together with the one after it here.
    parts: Vec<(Vec<Test>, Combinator)>,
    pub pseudo: Option<PseudoElement>,
    /// Ids, classes and tags, each in ten bits.
    pub specificity: u32,
    /// `::slotted()`: what has to match the element, while all else is about its slot.
    slotted: Option<Box<Selector>>,
    /// `::part()`: the names, and what the part has to be like. All else is about the host.
    part: Option<(Vec<String>, Vec<Test>)>,
    /// Names that elements around a match must have, by their places in [`Names`].
    above: Vec<u16>,
}

/// Which names some elements have. Names can share a place, so it only knows for sure what is
/// not there. That is enough to rule out most selectors at once.
#[derive(Clone, Copy, Default)]
pub(crate) struct Names([u64; 8]);

impl Names {
    fn place(kind: u8, name: &str) -> u16 {
        let mut hasher = Quick::default();
        hasher.write_u8(kind);
        hasher.write(name.as_bytes());
        (hasher.finish() >> 17) as u16 % 512
    }

    pub(crate) fn add(&mut self, element: &Element) {
        let mut set = |place: u16| self.0[place as usize / 64] |= 1 << (place % 64);
        set(Self::place(b't', &element.name));
        element.attr("id").into_iter().for_each(|id| set(Self::place(b'i', id)));
        element.classes().for_each(|class| set(Self::place(b'c', class)));
    }

    pub(crate) fn has(&self, place: u16) -> bool {
        self.0[place as usize / 64] >> (place % 64) & 1 == 1
    }
}

/// Something every match of a selector must have; rules are sorted by it.
#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) enum Key<'a> {
    Id(&'a str),
    Class(&'a str),
    Tag(&'a str),
    Any,
}

impl Selector {
    pub(crate) fn key(&self) -> Key<'_> {
        let tests = &self.parts[0].0;
        let mut key = Key::Any;
        for test in tests {
            match test {
                Test::Id(id) => return Key::Id(id),
                Test::Class(class) => key = Key::Class(class),
                Test::Tag(tag) if key == Key::Any => key = Key::Tag(tag),
                Test::Is(list) if key == Key::Any && list.len() == 1 => key = list[0].key(),
                _ => {}
            }
        }
        key
    }

    pub(crate) fn is_slotted(&self) -> bool {
        self.slotted.is_some()
    }

    pub(crate) fn is_part(&self) -> bool {
        self.part.is_some()
    }

    /// Whether it is for the element around a shadow tree, and not for something in it.
    pub(crate) fn is_host(&self) -> bool {
        mentions_host(&self.parts[0].0)
    }

    /// Some of the names that elements around a match must have; `none` where there are no more.
    pub(crate) fn some_above(&self, none: u16) -> [u16; 3] {
        std::array::from_fn(|i| self.above.get(i).copied().unwrap_or(none))
    }

    /// Whether it can match an element inside of others with these names.
    pub(crate) fn fits(&self, above: &Names) -> bool {
        self.above.iter().all(|&place| above.has(place))
    }

    /// `outside` is whether it is for an element around the match.
    fn names_above(&self, mut outside: bool, out: &mut Vec<u16>) {
        for (tests, combinator) in &self.parts {
            for test in tests {
                match test {
                    Test::Tag(name) if outside => out.push(Names::place(b't', name)),
                    Test::Id(name) if outside => out.push(Names::place(b'i', name)),
                    Test::Class(name) if outside => out.push(Names::place(b'c', name)),
                    Test::Is(list) if list.len() == 1 => list[0].names_above(outside, out),
                    _ => {}
                }
            }
            outside = matches!(combinator, Combinator::Child | Combinator::Descendant);
        }
    }

    pub(crate) fn uses_hover(&self) -> bool {
        self.parts.iter().flat_map(|(tests, _)| tests).any(|test| match test {
            Test::Hover => true,
            Test::Not(list) | Test::Is(list) | Test::Host(Some(list)) | Test::HostContext(list) => list.iter().any(Selector::uses_hover),
            Test::Has(list) => list.iter().any(|(_, s)| s.uses_hover()),
            _ => false,
        }) || self.slotted.as_ref().is_some_and(|s| s.uses_hover())
            || self.part.as_ref().is_some_and(|p| p.1.contains(&Test::Hover))
    }
}

fn mentions_host(tests: &[Test]) -> bool {
    tests.iter().any(|test| match test {
        Test::Host(_) | Test::HostContext(_) => true,
        Test::Is(list) => list.iter().any(|s| mentions_host(&s.parts[0].0)),
        _ => false,
    })
}

/// Reads a list of selectors. As in CSS, one mistake makes the whole list invalid.
pub fn parse_selectors(text: &str) -> Option<Vec<Selector>> {
    parse_nested(&tokenize(text), None)
}

/// Reads the selectors of a rule, which may lie in another one with the selectors `parents`.
pub(crate) fn parse_nested(tokens: &[Token], parents: Option<&[Selector]>) -> Option<Vec<Selector>> {
    split_commas(tokens).into_iter().map(|part| selector(part, parents, true, 0)).collect()
}

fn selector(tokens: &[Token], parents: Option<&[Selector]>, nested: bool, depth: usize) -> Option<Selector> {
    if depth > 8 {
        return None;
    }
    let mut out = Selector { parts: Vec::new(), pseudo: None, specificity: 0, slotted: None, part: None, above: Vec::new() };
    let mut tests: Vec<Test> = Vec::new();
    let mut any = false;
    // The combinator before the part being read; `None` right after a finished part.
    let mut before: Option<Combinator> = None;
    let mut parts: Vec<(Vec<Test>, Combinator)> = Vec::new();
    let mut leading = None;
    let mut tokens = trim(tokens);
    if tokens.is_empty() {
        return None;
    }
    let mut mentions_parent = false;

    while let Some((token, rest)) = tokens.split_first() {
        let combinator = match token {
            Token::Space => Some(Combinator::Descendant),
            Token::Delim('>') => Some(Combinator::Child),
            Token::Delim('+') => Some(Combinator::NextSibling),
            Token::Delim('~') => Some(Combinator::LaterSibling),
            _ => None,
        };
        if let Some(combinator) = combinator {
            if out.part.is_some() || out.slotted.is_some() {
                return None;
            }
            if any {
                parts.push((std::mem::take(&mut tests), before.unwrap_or(Combinator::Descendant)));
                any = false;
                before = Some(combinator);
            } else if parts.is_empty() && combinator != Combinator::Descendant {
                // "> a" in a nested rule.
                if leading.is_some() {
                    return None;
                }
                leading = Some(combinator);
            } else if combinator != Combinator::Descendant {
                if before != Some(Combinator::Descendant) {
                    return None;
                }
                before = Some(combinator);
            }
            tokens = rest;
            continue;
        }
        if out.pseudo.is_some() || out.slotted.is_some() && *token != Token::Colon {
            return None;
        }
        any = true;
        tokens = rest;
        match token {
            Token::Ident(name) => {
                tests.push(Test::Tag(name.to_ascii_lowercase()));
                out.specificity += 1;
            }
            Token::Delim('*') => {}
            Token::Delim('&') => {
                mentions_parent = true;
                match parents {
                    Some(parents) => {
                        out.specificity += greatest(parents);
                        tests.push(Test::Is(parents.to_vec()));
                    }
                    None => tests.push(Test::Root),
                }
            }
            Token::Hash(id) => {
                tests.push(Test::Id(id.clone()));
                out.specificity += 1 << 20;
            }
            Token::Delim('.') => {
                let (Token::Ident(class), rest) = rest.split_first()? else { return None };
                tests.push(Test::Class(class.clone()));
                out.specificity += 1 << 10;
                tokens = rest;
            }
            Token::Open('[') => {
                let end = rest.iter().position(|t| *t == Token::Close(']'))?;
                tests.push(attribute(&rest[..end])?);
                out.specificity += 1 << 10;
                tokens = &rest[end + 1..];
            }
            Token::Colon => {
                let (next, rest) = rest.split_first()?;
                if *next == Token::Colon {
                    if let Some((Token::Function(name), _)) = rest.split_first() {
                        let end = closing(rest, 0);
                        let inner = trim(rest.get(1..end)?);
                        if out.part.is_some() || out.slotted.is_some() {
                            return None;
                        }
                        match name.to_ascii_lowercase().as_str() {
                            "slotted" => {
                                let inside = selector(inner, parents, false, depth + 1).filter(|s| s.parts.len() == 1)?;
                                out.specificity += 1 + inside.specificity;
                                out.slotted = Some(Box::new(inside));
                            }
                            "part" => {
                                let names = inner.iter().filter(|t| **t != Token::Space).map(|t| if let Token::Ident(name) = t { Some(name.clone()) } else { None }).collect::<Option<Vec<_>>>()?;
                                out.specificity += 1;
                                out.part = Some((names, std::mem::take(&mut tests)));
                            }
                            // `::highlight()`, `::view-transition-group()` and so on.
                            _ => tests.push(Test::Never),
                        }
                        tokens = rest.get(end + 1..).unwrap_or(&[]);
                        continue;
                    }
                    let (Token::Ident(name), rest) = rest.split_first()? else { return None };
                    out.specificity += 1;
                    tokens = rest;
                    match pseudo_element(name) {
                        Some(pseudo) => out.pseudo = Some(pseudo),
                        // They are there, but nothing here draws them.
                        None if is_other_pseudo(name) => tests.push(Test::Never),
                        None => return None,
                    }
                    continue;
                }
                match next {
                    Token::Ident(name) => {
                        tokens = rest;
                        // The two that CSS 2 wrote with one colon.
                        if let Some(pseudo) = pseudo_element(name) {
                            out.pseudo = Some(pseudo);
                            out.specificity += 1;
                            continue;
                        }
                        tests.push(pseudo_class(&name.to_ascii_lowercase())?);
                        out.specificity += 1 << 10;
                    }
                    Token::Function(name) => {
                        let whole = tokens;
                        let end = closing(whole, 0);
                        let inner = trim(whole.get(1..end)?);
                        tokens = whole.get(end + 1..).unwrap_or(&[]);
                        let list = || -> Option<Vec<Selector>> {
                            split_commas(inner).into_iter().map(|p| selector(p, parents, false, depth + 1)).collect()
                        };
                        // These forgive selectors they don't know.
                        let forgiving = || -> Vec<Selector> {
                            split_commas(inner).into_iter().filter_map(|p| selector(p, parents, false, depth + 1)).collect()
                        };
                        match name.as_str() {
                            "not" => {
                                let list = list()?;
                                out.specificity += greatest(&list);
                                tests.push(Test::Not(list));
                            }
                            "is" | "matches" | "-webkit-any" | "-moz-any" => {
                                let list = forgiving();
                                out.specificity += greatest(&list);
                                tests.push(Test::Is(list));
                            }
                            "where" => tests.push(Test::Is(forgiving())),
                            "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                                let (a, b) = nth(inner)?;
                                tests.push(Test::Nth { a, b, of_type: name.ends_with("type"), from_end: name.contains("last") });
                                out.specificity += 1 << 10;
                            }
                            "has" => {
                                let mut list = Vec::new();
                                for part in split_commas(inner) {
                                    let part = trim(part);
                                    let (how, rest) = match part.split_first()? {
                                        (Token::Delim('>'), rest) => (Combinator::Child, rest),
                                        (Token::Delim('+'), rest) => (Combinator::NextSibling, rest),
                                        (Token::Delim('~'), rest) => (Combinator::LaterSibling, rest),
                                        _ => (Combinator::Descendant, part),
                                    };
                                    if let Some(mut found) = selector(rest, parents, false, depth + 1) {
                                        found.parts.last_mut()?.1 = how;
                                        found.parts.push((vec![Test::Anchor], Combinator::Descendant));
                                        list.push((how, found));
                                    }
                                }
                                out.specificity += list.iter().map(|(_, s)| s.specificity).max().unwrap_or(0);
                                tests.push(Test::Has(list));
                            }
                            "host" | "host-context" => {
                                let list = list()?;
                                out.specificity += (1 << 10) + greatest(&list);
                                tests.push(if name == "host" { Test::Host(Some(list)) } else { Test::HostContext(list) });
                            }
                            "state" => {
                                let [Token::Ident(state)] = trim(inner) else { return None };
                                out.specificity += 1 << 10;
                                tests.push(Test::State(state.clone()));
                            }
                            "lang" | "dir" => {
                                tests.push(Test::Never);
                                out.specificity += 1 << 10;
                            }
                            _ => return None,
                        }
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    if !any {
        return None;
    }
    // What came before the part is about the host, and what came after about the part itself.
    if let Some((_, host)) = &mut out.part {
        std::mem::swap(host, &mut tests);
    }
    parts.push((tests, before.unwrap_or(Combinator::Descendant)));

    match (parents, leading) {
        // A nested rule without "&" means what lies inside the parent.
        (Some(parents), _) if nested && (leading.is_some() || !mentions_parent) => {
            out.specificity += greatest(parents);
            parts[0].1 = leading.unwrap_or(Combinator::Descendant);
            parts.insert(0, (vec![Test::Is(parents.to_vec())], Combinator::Descendant));
        }
        (_, Some(_)) => return None,
        _ => {}
    }
    parts.reverse();
    out.parts = parts;
    if depth == 0 {
        let mut above = Vec::new();
        out.names_above(false, &mut above);
        out.above = above;
    }
    Some(out)
}

fn greatest(list: &[Selector]) -> u32 {
    list.iter().map(|s| s.specificity).max().unwrap_or(0)
}

fn pseudo_element(name: &str) -> Option<PseudoElement> {
    match name.to_ascii_lowercase().as_str() {
        "before" => Some(PseudoElement::Before),
        "after" => Some(PseudoElement::After),
        _ => None,
    }
}

fn is_other_pseudo(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let known = ["placeholder", "selection", "marker", "backdrop", "first-line", "first-letter", "file-selector-button", "details-content", "cue", "target-text"];
    name.starts_with("-webkit-") || known.contains(&name.as_str())
}

fn pseudo_class(name: &str) -> Option<Test> {
    let nth = |of_type, from_end| Test::Nth { a: 0, b: 1, of_type, from_end };
    Some(match name {
        "root" => Test::Root,
        "defined" => Test::Defined,
        "popover-open" => Test::Popped,
        "scope" => Test::Scope,
        "empty" => Test::Empty,
        "link" | "any-link" => Test::Link,
        "hover" => Test::Hover,
        "checked" => Test::Checked,
        "disabled" => Test::Disabled,
        "enabled" => Test::Enabled,
        "focus" => Test::Focus,
        "focus-visible" => Test::FocusVisible,
        "focus-within" => Test::FocusWithin,
        "placeholder-shown" => Test::PlaceholderShown,
        "required" => Test::Required,
        "optional" => Test::Optional,
        "read-only" => Test::ReadOnly,
        "read-write" => Test::Not(vec![simple(Test::ReadOnly)]),
        "valid" => Test::Valid,
        "invalid" => Test::Not(vec![simple(Test::Valid)]),
        "first-child" => nth(false, false),
        "last-child" => nth(false, true),
        "first-of-type" => nth(true, false),
        "last-of-type" => nth(true, true),
        "only-child" => Test::Is(vec![only(false)]),
        "only-of-type" => Test::Is(vec![only(true)]),
        "host" => Test::Host(None),
        "visited" | "active" | "target" | "indeterminate" | "default"
        | "autofill" | "fullscreen" | "modal"
        | "user-invalid" | "user-valid" | "in-range" | "out-of-range" => Test::Never,
        _ => return None,
    })
}

fn simple(test: Test) -> Selector {
    Selector { parts: vec![(vec![test], Combinator::Descendant)], pseudo: None, specificity: 0, slotted: None, part: None, above: Vec::new() }
}

/// The first and the last at once.
fn only(of_type: bool) -> Selector {
    let nth = |from_end| Test::Nth { a: 0, b: 1, of_type, from_end };
    Selector { parts: vec![(vec![nth(false), nth(true)], Combinator::Descendant)], pseudo: None, specificity: 0, slotted: None, part: None, above: Vec::new() }
}

fn attribute(tokens: &[Token]) -> Option<Test> {
    let mut tokens: Vec<&Token> = tokens.iter().filter(|t| **t != Token::Space).collect();
    let mut ignore_case = false;
    if tokens.len() > 3 {
        match tokens.last()? {
            t if t.is_ident("i") => {
                ignore_case = true;
                tokens.pop();
            }
            t if t.is_ident("s") => {
                tokens.pop();
            }
            _ => {}
        }
    }
    let (Token::Ident(name), rest) = tokens.split_first()? else { return None };
    let name = name.to_ascii_lowercase();
    let (operator, value) = match rest {
        [] => return Some(Test::Attribute { name, operator: ' ', value: String::new(), ignore_case }),
        [Token::Delim('='), value] => ('=', value),
        [Token::Delim(c @ ('~' | '|' | '^' | '$' | '*')), Token::Delim('='), value] => (*c, value),
        _ => return None,
    };
    let (Token::Ident(value) | Token::Str(value)) = value else { return None };
    Some(Test::Attribute { name, operator, value: value.clone(), ignore_case })
}

/// `odd`, `even`, `3`, `2n`, `-n+3`, `2n + 1`.
fn nth(tokens: &[Token]) -> Option<(i32, i32)> {
    let mut text = String::new();
    for token in tokens {
        match token {
            Token::Ident(i) => text.push_str(&i.to_ascii_lowercase()),
            // The sign gets lost in the number, and "+1" is what tells "2n+1" apart from "2n 1".
            Token::Number(n) => text.push_str(&if text.contains('n') && !text.ends_with(['+', '-']) { format!("{n:+}") } else { n.to_string() }),
            Token::Dimension(n, unit) => text.push_str(&format!("{n}{unit}")),
            Token::Delim(c @ ('+' | '-')) => text.push(*c),
            Token::Space => {}
            _ => return None,
        }
    }
    match text.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    let Some((a, b)) = text.split_once('n') else { return Some((0, text.parse().ok()?)) };
    let a = match a {
        "" | "+" => 1,
        "-" => -1,
        _ => a.parse().ok()?,
    };
    Some((a, if b.is_empty() { 0 } else { b.parse().ok()? }))
}

/// How a try to match failed. "Everywhere" means that a different ancestor would not help either,
/// which keeps selectors with many parts from trying every combination of ancestors.
#[derive(PartialEq)]
enum Outcome {
    Match,
    No,
    NoEverywhere,
}

/// Matches selectors against the elements of one document.
pub struct Matcher<'a> {
    doc: &'a Document,
    /// The element under the mouse and those around it.
    hovered: &'a [NodeId],
    /// For each element whose parent was asked about: its place among its sibling elements,
    /// and how many there are. Zero means not known yet.
    places: RefCell<Vec<(u32, u32)>>,
    scope: Option<NodeId>,
    /// How many more elements `:has()` may look at.
    patience: Cell<u32>,
    anchor: Cell<Option<NodeId>>,
    /// What the answers since the last [`Matcher::take_asked`] came from.
    asked: Cell<u8>,
}

/// The order of the elements around it.
pub(crate) const PLACES: u8 = 1;
/// Where the mouse is.
pub(crate) const HOVER: u8 = 2;
/// Something that can change without a word about it.
pub(crate) const STATE: u8 = 4;
/// What the keyboard is for.
pub(crate) const FOCUS: u8 = 8;

/// Enough for large pages, and still over within a moment for those made to be slow.
const PATIENCE: u32 = 5_000_000;

impl<'a> Matcher<'a> {
    pub fn new(doc: &'a Document, hovered: &'a [NodeId]) -> Self {
        Self { doc, hovered, places: RefCell::default(), scope: None, patience: Cell::new(PATIENCE), anchor: Cell::new(None), asked: Cell::new(0) }
    }

    pub fn within(self, scope: NodeId) -> Self {
        Self { scope: Some(scope), ..self }
    }

    fn ask(&self, what: u8) {
        self.asked.set(self.asked.get() | what);
    }

    /// What was looked at besides the names and attributes of an element and those around it.
    pub(crate) fn take_asked(&self) -> u8 {
        self.asked.take()
    }

    /// Whether `node` matches, without a look at the pseudo-element.
    pub fn matches(&self, selector: &Selector, node: NodeId) -> bool {
        !selector.is_slotted() && !selector.is_part() && self.from(selector, 0, node) == Outcome::Match
    }

    /// Whether a rule of a shadow tree is for its host.
    pub(crate) fn matches_host(&self, selector: &Selector, host: NodeId) -> bool {
        selector.parts.len() == 1 && self.host_fits(&selector.parts[0].0, host)
    }

    /// Whether a rule of a shadow tree is for `node`, which one of its slots has got.
    pub(crate) fn matches_slotted(&self, selector: &Selector, slot: NodeId, node: NodeId) -> bool {
        selector.slotted.as_ref().is_some_and(|s| self.matches(s, node)) && self.from(selector, 0, slot) == Outcome::Match
    }

    /// Whether a rule is for a part with these names of what `host` shows.
    pub(crate) fn matches_part(&self, selector: &Selector, host: NodeId, names: &[&str], node: NodeId) -> bool {
        let Some((wanted, tests)) = &selector.part else { return false };
        wanted.iter().all(|w| names.contains(&w.as_str())) && tests.iter().all(|t| self.test(t, node)) && self.from(selector, 0, host) == Outcome::Match
    }

    /// From inside of its shadow tree, only what is said with `:host` can mean the host.
    fn host_fits(&self, tests: &[Test], host: NodeId) -> bool {
        mentions_host(tests)
            && tests.iter().all(|test| match test {
                Test::Host(None) => true,
                Test::Host(Some(list)) => list.iter().any(|s| self.matches(s, host)),
                Test::HostContext(list) => self.doc.composed_ancestors(host).any(|n| list.iter().any(|s| self.matches(s, n))),
                Test::Is(list) => list.iter().any(|s| self.matches_host(s, host)),
                Test::Not(list) => !list.iter().any(|s| self.matches_host(s, host)),
                _ => false,
            })
    }

    fn from(&self, selector: &Selector, index: usize, node: NodeId) -> Outcome {
        let (tests, combinator) = &selector.parts[index];
        if !tests.iter().all(|t| self.test(t, node)) {
            return Outcome::No;
        }
        if index + 1 == selector.parts.len() {
            return Outcome::Match;
        }
        let element_parent = |n: NodeId| self.doc.parent(n).filter(|&p| self.doc.element(p).is_some());
        // At the top of a shadow tree, there is still its host.
        let host = |n: NodeId| {
            let host = self.doc.parent(n).and_then(|root| self.doc.host_of(root));
            let fits = index + 2 == selector.parts.len() && host.is_some_and(|h| self.host_fits(&selector.parts[index + 1].0, h));
            if fits { Outcome::Match } else { Outcome::NoEverywhere }
        };
        match combinator {
            Combinator::Child => match element_parent(node) {
                Some(parent) => self.from(selector, index + 1, parent),
                None => host(node),
            },
            Combinator::Descendant => {
                let mut at = node;
                while let Some(parent) = element_parent(at) {
                    match self.from(selector, index + 1, parent) {
                        Outcome::No => at = parent,
                        done => return done,
                    }
                }
                host(at)
            }
            Combinator::NextSibling => match self.siblings_before(node).next() {
                Some(sibling) => self.from(selector, index + 1, sibling),
                None => Outcome::No,
            },
            Combinator::LaterSibling => {
                for sibling in self.siblings_before(node) {
                    match self.from(selector, index + 1, sibling) {
                        Outcome::No => {}
                        done => return done,
                    }
                }
                Outcome::No
            }
        }
    }

    /// Whether `selector`, which begins at the anchor `node`, leads to any element.
    fn has(&self, node: NodeId, how: Combinator, selector: &Selector) -> bool {
        let fits = |n: NodeId| {
            let left = self.patience.get();
            self.patience.set(left.saturating_sub(1));
            left > 0 && self.doc.element(n).is_some() && self.matches(selector, n)
        };
        // With one step, what is found is right there; with more, it can be further inside.
        let one_step = selector.parts.len() == 2;
        let siblings = || {
            let all = self.doc.parent(node).map_or(&[][..], |p| self.doc.children(p));
            let own = all.iter().position(|&n| n == node).map_or(all.len(), |i| i + 1);
            all[own..].iter().copied().filter(|&n| self.doc.element(n).is_some())
        };
        let mut at_or_in = |n: NodeId| if one_step { fits(n) } else { self.doc.descendants(n).any(fits) };
        match how {
            Combinator::Child if one_step => self.doc.children(node).iter().any(|&n| fits(n)),
            Combinator::Child | Combinator::Descendant => self.doc.descendants(node).any(|n| n != node && fits(n)),
            // What is next to the next one can be meant as well.
            Combinator::NextSibling if one_step => siblings().next().is_some_and(fits),
            Combinator::NextSibling | Combinator::LaterSibling => siblings().any(&mut at_or_in),
        }
    }

    fn siblings_before(&self, node: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.ask(PLACES);
        let siblings = self.doc.parent(node).map_or(&[][..], |p| self.doc.children(p));
        let at = siblings.iter().position(|&n| n == node).unwrap_or(0);
        siblings[..at].iter().rev().copied().filter(|&n| self.doc.element(n).is_some())
    }

    fn place(&self, node: NodeId) -> (u32, u32) {
        let known = self.places.borrow().get(node.0).copied().unwrap_or_default();
        if known.0 != 0 {
            return known;
        }
        let Some(parent) = self.doc.parent(node) else { return (1, 1) };
        let elements = self.doc.children(parent).iter().filter(|&&n| self.doc.element(n).is_some());
        let count = elements.clone().count() as u32;
        let mut places = self.places.borrow_mut();
        places.resize(self.doc.len(), (0, 0));
        for (i, id) in elements.enumerate() {
            places[id.0] = (i as u32 + 1, count);
        }
        places[node.0]
    }

    fn test(&self, test: &Test, node: NodeId) -> bool {
        let Some(element) = self.doc.element(node) else { return false };
        match test {
            Test::Focus | Test::FocusVisible | Test::FocusWithin => self.ask(FOCUS),
            _ if test.is_state() && is_field(&element.name) => self.ask(STATE),
            _ => {}
        }
        match test {
            Test::Tag(name) => element.name == *name,
            Test::Id(id) => element.attr("id") == Some(id),
            Test::Class(class) => element.has_class(class),
            Test::Attribute { name, operator, value, ignore_case } => {
                let Some(actual) = element.attr(name) else { return false };
                if *ignore_case {
                    attribute_matches(&actual.to_lowercase(), *operator, &value.to_lowercase())
                } else {
                    attribute_matches(actual, *operator, value)
                }
            }
            Test::Nth { a, b, of_type, from_end } => {
                self.ask(PLACES);
                let index = if *of_type {
                    let siblings = self.doc.parent(node).map_or(&[][..], |p| self.doc.children(p));
                    let at = siblings.iter().position(|&n| n == node).unwrap_or(0);
                    let side = if *from_end { siblings.get(at..).unwrap_or(&[]) } else { siblings.get(..=at).unwrap_or(&[]) };
                    side.iter().filter(|&&n| self.doc.name(n) == element.name).count() as i32
                } else {
                    let (place, count) = self.place(node);
                    if *from_end { (count - place + 1) as i32 } else { place as i32 }
                };
                let rest = index - b;
                if *a == 0 { rest == 0 } else { rest % a == 0 && rest / a >= 0 }
            }
            Test::Not(list) => !list.iter().any(|s| self.matches(s, node)),
            Test::Is(list) => list.iter().any(|s| s.pseudo.is_none() && self.matches(s, node)),
            Test::Anchor => {
                self.patience.set(self.patience.get().saturating_sub(1));
                self.anchor.get() == Some(node)
            }
            Test::Has(list) => {
                self.ask(STATE);
                let outside = self.anchor.replace(Some(node));
                let found = list.iter().any(|(how, s)| self.has(node, *how, s));
                self.anchor.set(outside);
                found
            }
            Test::Scope if self.scope.is_some() => self.scope == Some(node),
            Test::Root | Test::Scope => self.doc.parent(node) == Some(Document::ROOT),
            Test::Defined => self.doc.is_defined(node),
            Test::Popped => self.doc.is_popped(node),
            Test::State(name) => self.doc.has_state(node, name),
            Test::Empty => {
                self.ask(PLACES);
                self.doc.children(node).iter().all(|&c| matches!(self.doc.node(c).data, NodeData::Comment(_)))
            }
            Test::Link => matches!(element.name.as_str(), "a" | "area") && element.attr("href").is_some(),
            Test::Hover => {
                self.ask(HOVER);
                self.hovered.contains(&node)
            }
            Test::Checked => matches!(element.name.as_str(), "input" | "option") && self.doc.is_checked(node),
            Test::Disabled => self.doc.is_disabled(node),
            Test::Enabled => {
                matches!(element.name.as_str(), "button" | "input" | "select" | "textarea") && !self.doc.is_disabled(node)
            }
            Test::Focus => self.doc.focus() == Some(node),
            Test::FocusVisible => self.doc.focus() == Some(node) && self.doc.focus_shows(),
            Test::FocusWithin => self.doc.focus().is_some_and(|f| self.doc.shown_ancestors(f).any(|n| n == node)),
            Test::PlaceholderShown => element.attr("placeholder").is_some() && self.doc.control(node).is_some_and(|c| c.is_text()) && self.doc.value(node).is_empty(),
            Test::Required => element.attr("required").is_some(),
            Test::Optional => self.doc.control(node).is_some() && element.attr("required").is_none(),
            Test::ReadOnly => !self.doc.is_editable(node),
            // Only fields are the one or the other.
            Test::Valid => self.doc.control(node).is_none() || self.doc.is_valid(node),
            Test::Host(_) | Test::HostContext(_) | Test::Never => false,
        }
    }
}

fn attribute_matches(actual: &str, operator: char, value: &str) -> bool {
    match operator {
        ' ' => true,
        '=' => actual == value,
        '~' => actual.split_ascii_whitespace().any(|w| w == value),
        '|' => actual.strip_prefix(value).is_some_and(|rest| rest.is_empty() || rest.starts_with('-')),
        _ if value.is_empty() => false,
        '^' => actual.starts_with(value),
        '$' => actual.ends_with(value),
        _ => actual.contains(value),
    }
}
