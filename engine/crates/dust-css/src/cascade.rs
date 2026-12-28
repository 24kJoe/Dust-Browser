//! Decides which declarations count for each element, and computes its style from them.

use std::collections::HashMap;
use std::hash::Hasher;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use dust_html::{Document, Element, MAX_DEPTH, NodeId, Touch};

use crate::custom::{Custom, Own};
use crate::fast::{FastMap, Quick};
use crate::media::{Container, Environment};
use crate::motion::{Around, Motion, Target};
use crate::parser::{Declaration, Keyframes, Registered, Rule, Stylesheet, parse_declarations, parse_stylesheet};
use crate::properties::{Context, apply, comes_first, has_variables, keyword, substitute};
use crate::selector::{FOCUS, HOVER, Key, Matcher, Mentioned, Names, PLACES, PseudoElement, STATE, Selector};
use crate::style::*;
use crate::{Token, hints};

/// The styles of a whole document.
#[derive(Default)]
pub struct Styles {
    elements: Vec<Option<Rc<ComputedStyle>>>,
    pseudo: FastMap<(NodeId, PseudoElement), Rc<ComputedStyle>>,
}

impl PartialEq for Styles {
    fn eq(&self, other: &Self) -> bool {
        // Many elements share a style, and most have the one they had before.
        let mut known: FastMap<(usize, usize), bool> = FastMap::default();
        let mut same = |a: &Rc<ComputedStyle>, b: &Rc<ComputedStyle>| {
            Rc::ptr_eq(a, b) || *known.entry((Rc::as_ptr(a) as usize, Rc::as_ptr(b) as usize)).or_insert_with(|| **a == **b)
        };
        self.elements.len() == other.elements.len()
            && self.pseudo.len() == other.pseudo.len()
            && self.elements.iter().zip(&other.elements).all(|pair| match pair {
                (Some(a), Some(b)) => same(a, b),
                (a, b) => a.is_none() && b.is_none(),
            })
            && self.pseudo.iter().all(|(key, a)| other.pseudo.get(key).is_some_and(|b| same(a, b)))
    }
}

/// What the style of an element comes from.
#[derive(PartialEq)]
struct Source {
    /// Which rules, with what decides between them, the weakest first.
    rules: Vec<(u64, u32, i32, Option<PseudoElement>, i32)>,
    /// Those of its attributes.
    hints: String,
    inline: String,
    is_root: bool,
}

/// An element's own style, and those of `::before` and `::after`.
type Three = [Option<Rc<ComputedStyle>>; 3];

impl Source {
    fn hash(&self) -> u64 {
        let mut hasher = Quick::default();
        self.rules.iter().for_each(|r| hasher.write_u64(r.0));
        hasher.write(self.hints.as_bytes());
        hasher.write(self.inline.as_bytes());
        hasher.finish()
    }
}

struct Known {
    parent: Rc<ComputedStyle>,
    rem: f32,
    source: Rc<Source>,
    styles: Three,
}

/// How an element came to its style the last time.
struct Kept {
    /// Counts only if that was in the round before.
    round: u64,
    /// The one around it, as it is shown.
    outer: Option<NodeId>,
    /// The names of it and those around it.
    names: Names,
    /// None where nothing is shown.
    found: Option<Found>,
}

struct Found {
    parent: Rc<ComputedStyle>,
    rem: f32,
    /// What the matching of selectors looked at, see [`Matcher::take_asked`].
    asked: u8,
    hash: u64,
    source: Rc<Source>,
    styles: Three,
    /// Nothing about it moves by itself.
    still: bool,
}

/// The element has to be matched again,
const SELF: u8 = 1;
/// and all that is in it,
const INSIDE: u8 = 2;
/// or what is in it as far as places matter to it.
const ORDER: u8 = 4;

/// Styles that were computed before. Where nothing was touched, an element keeps the one that it
/// had. Where the same rules meet the same style around them, the result is the same, both for
/// elements next to each other and the next time around.
#[derive(Default)]
pub struct Memory {
    env: Environment,
    initial: Option<Rc<ComputedStyle>>,
    known: FastMap<u64, Vec<Known>>,
    /// How many there are, and at how many it is time to look which are still in use.
    count: usize,
    limit: usize,
    round: u64,
    kept: Vec<Option<Box<Kept>>>,
    /// How far the changes of the document were read.
    seen: (u64, u64),
    hovered: Vec<NodeId>,
    /// The element that has the focus and those around it, and whether it shows.
    focused: (Vec<NodeId>, bool),
    /// The rules of the browser, of the page, and of each shadow tree.
    rules: (u64, u64, FastMap<NodeId, u64>),
}

impl Memory {
    fn find(&self, hash: u64, parent: &Rc<ComputedStyle>, rem: f32, source: &Source) -> Option<Three> {
        let same = |k: &&Known| Rc::ptr_eq(&k.parent, parent) && k.rem == rem && *k.source == *source;
        self.known.get(&hash)?.iter().find(same).map(|k| k.styles.clone())
    }

    fn add(&mut self, hash: u64, known: Known) {
        self.known.entry(hash).or_default().push(known);
        self.count += 1;
    }

    /// Forgets the styles that no element has any more.
    fn clean(&mut self) {
        if self.count < self.limit.max(2000) {
            return;
        }
        let round = self.round;
        self.kept.iter_mut().filter(|k| k.as_ref().is_some_and(|k| k.round != round)).for_each(|k| *k = None);
        self.known.retain(|_, list| {
            list.retain(|k| k.styles.iter().flatten().any(|s| Rc::strong_count(s) > 1));
            !list.is_empty()
        });
        self.count = self.known.values().map(Vec::len).sum();
        self.limit = self.count * 2;
    }
}

impl Styles {
    /// The style of an element; none for text, and for whatever lies in something not displayed.
    pub fn get(&self, node: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.elements.get(node.0)?.as_ref()
    }

    pub(crate) fn put(&mut self, (node, pseudo): Target, style: Rc<ComputedStyle>) {
        match pseudo {
            None => self.elements[node.0] = Some(style),
            Some(pseudo) => _ = self.pseudo.insert((node, pseudo), style),
        }
    }

    pub fn pseudo(&self, node: NodeId, pseudo: PseudoElement) -> Option<&Rc<ComputedStyle>> {
        self.pseudo.get(&(node, pseudo))
    }
}

/// Later and greater wins: importance and origin, the tree it is from, whether it is in the
/// `style` attribute, layer, specificity, order in the source.
type Priority = (u8, i32, bool, i32, u32, u32);

/// One selector of a rule, with what is asked of it most often close at hand.
struct Entry {
    rule: Arc<Rule>,
    /// Which of the selectors of the rule.
    at: u32,
    author: bool,
    layer: i32,
    order: u32,
    /// Some of the names that have to be above, or [`NO_NAME`].
    above: [u16; 3],
}

const NO_NAME: u16 = u16::MAX;

impl Entry {
    fn selector(&self) -> &Selector {
        &self.rule.selectors[self.at as usize]
    }

    fn fits(&self, above: &Names) -> bool {
        self.above.iter().all(|&place| place == NO_NAME || above.has(place)) && self.selector().fits(above)
    }
}

/// The rules for one tree, sorted by what they need.
#[derive(Default)]
struct Rules {
    ids: FastMap<Box<str>, Vec<Entry>>,
    classes: FastMap<Box<str>, Vec<Entry>>,
    tags: FastMap<Box<str>, Vec<Entry>>,
    rest: Vec<Entry>,
    /// Those that are for something outside of the tree or further inside.
    hosts: Vec<Entry>,
    slotted: Vec<Entry>,
    parts: Vec<Entry>,
    uses_hover: bool,
    uses_containers: bool,
    layers: Vec<String>,
    order: u32,
    /// The sheets and rules that these were made of.
    source: Vec<u64>,
    /// Another one whenever there are other rules.
    number: u64,
    mentioned: Mentioned,
}

/// A rule that applies, and from how much further inside than the element it is.
struct Match<'e> {
    entry: &'e Entry,
    inside: i32,
}

impl std::ops::Deref for Match<'_> {
    type Target = Entry;

    fn deref(&self) -> &Entry {
        self.entry
    }
}

/// What rules are made of: each sheet with its layers, and the numbers of its rules.
fn source_of(sheets: &[&Stylesheet]) -> Vec<u64> {
    let mut source = Vec::with_capacity(sheets.iter().map(|s| s.rules.len() + 1).sum());
    for sheet in sheets {
        let mut hasher = Quick::default();
        sheet.layers.iter().for_each(|l| {
            hasher.write_usize(l.len());
            hasher.write(l.as_bytes());
        });
        // Numbers of rules never get that far.
        source.push(hasher.finish() | 1 << 63);
        source.extend(sheet.rules.iter().map(|r| r.number));
    }
    source
}

impl Rules {
    fn new(sheets: &[&Stylesheet], env: &Environment, author: bool) -> Self {
        let mut rules = Self::default();
        rules.extend(sheets, source_of(sheets), env, author);
        rules
    }

    /// Adds what comes after that which is in here already.
    fn extend(&mut self, sheets: &[&Stylesheet], source: Vec<u64>, env: &Environment, author: bool) {
        let known = self.source.len();
        let mut place = 0;
        for sheet in sheets {
            // A layer of the same name in another sheet is the same layer.
            let begins = place;
            place += 1 + sheet.rules.len();
            if place <= known {
                continue;
            }
            let places: Vec<i32> = sheet
                .layers
                .iter()
                .map(|name| match self.layers.iter().position(|l| l == name && !name.is_empty()) {
                    Some(at) => at as i32,
                    None => {
                        self.layers.push(name.clone());
                        self.layers.len() as i32 - 1
                    }
                })
                .collect();
            for rule in &sheet.rules[known.saturating_sub(begins + 1)..] {
                self.add(rule, rule.layer.map_or(NO_LAYER, |l| places[l]), env, author);
            }
        }
        self.source = source;
        static NUMBERS: AtomicU64 = AtomicU64::new(1);
        self.number = NUMBERS.fetch_add(1, Ordering::Relaxed);
    }

    fn add(&mut self, rule: &Arc<Rule>, layer: i32, env: &Environment, author: bool) {
        if !rule.media.iter().all(|query| env.matches(query)) {
            return;
        }
        self.uses_containers |= !rule.containers.is_empty();
        for (at, selector) in rule.selectors.iter().enumerate() {
            self.uses_hover |= selector.uses_hover();
            self.mentioned.add(selector);
            let entry = || Entry { rule: rule.clone(), at: at as u32, author, layer, order: self.order, above: selector.some_above(NO_NAME) };
            let entry = entry();
            self.order += 1;
            if selector.is_slotted() {
                self.slotted.push(entry);
                continue;
            }
            if selector.is_part() {
                self.parts.push(entry);
                continue;
            }
            if selector.is_host() {
                self.hosts.push(Entry { rule: rule.clone(), ..entry });
            }
            let (map, name) = match selector.key() {
                Key::Id(id) => (&mut self.ids, id),
                Key::Class(class) => (&mut self.classes, class),
                Key::Tag(tag) => (&mut self.tags, tag),
                Key::Any => {
                    self.rest.push(entry);
                    continue;
                }
            };
            match map.get_mut(name) {
                Some(list) => list.push(entry),
                None => _ = map.insert(name.into(), vec![entry]),
            }
        }
    }

    fn for_element<'e, 'n>(&'e self, element: &'n Element) -> impl Iterator<Item = &'e Entry> + use<'e, 'n> {
        let lists = element
            .attr("id")
            .and_then(|id| self.ids.get(id))
            .into_iter()
            .chain(element.classes().filter_map(|class| self.classes.get(class)))
            .chain(self.tags.get(element.name.as_str()))
            .chain([&self.rest]);
        lists.flatten()
    }
}

/// Rules that are sorted already. Sorting them takes longer than using them, and most of the time
/// they are the same as before, or a sheet was added at the end.
#[derive(Default)]
pub struct Sorted {
    env: Environment,
    own: Option<Rc<Rules>>,
    page: Option<Rc<Rules>>,
    /// Of shadow trees.
    others: FastMap<u64, Vec<Rc<Rules>>>,
}

impl Sorted {
    fn set_environment(&mut self, env: Environment) {
        if self.env != env {
            *self = Self { env, ..Self::default() };
        }
    }

    fn own(&mut self) -> Rc<Rules> {
        self.own.get_or_insert_with(|| Rc::new(Rules::new(&[default_sheet()], &self.env, false))).clone()
    }

    fn page(&mut self, sheets: &[&Stylesheet]) -> Rc<Rules> {
        let source = source_of(sheets);
        if let Some(page) = &mut self.page {
            if page.source == source {
                return page.clone();
            }
            if source.starts_with(&page.source)
                && let Some(rules) = Rc::get_mut(page)
            {
                rules.extend(sheets, source, &self.env, true);
                return page.clone();
            }
        }
        let mut rules = Rules::default();
        rules.extend(sheets, source, &self.env, true);
        self.page.insert(Rc::new(rules)).clone()
    }
}

/// The rules of all stylesheets that apply in an environment.
pub struct Cascade<'a> {
    env: Environment,
    /// Of the browser, which are for all trees, of the document, and of shadow trees by their
    /// roots.
    own: Rc<Rules>,
    page: Rc<Rules>,
    shadows: FastMap<NodeId, Rc<Rules>>,
    keyframes: FastMap<&'a str, &'a Arc<Keyframes>>,
    registered: FastMap<&'a str, &'a Registered>,
    /// What registered custom properties are where nobody sets them.
    unset: Custom,
    uses_hover: bool,
    uses_containers: bool,
    containers: Option<&'a HashMap<NodeId, Container>>,
    resolve: &'a dyn Fn(&str) -> String,
}

fn default_sheet() -> &'static Stylesheet {
    static SHEET: OnceLock<Stylesheet> = OnceLock::new();
    SHEET.get_or_init(|| parse_stylesheet(include_str!("ua.css"), &str::to_string))
}

/// Rules outside of layers win over those inside.
const NO_LAYER: i32 = i32::MAX;

impl<'a> Cascade<'a> {
    pub fn new(sheets: &[&'a Stylesheet], env: Environment) -> Self {
        Self::again(sheets, env, &mut Sorted::default())
    }

    /// The same, but takes what it can from the time before.
    pub fn again(sheets: &[&'a Stylesheet], env: Environment, sorted: &mut Sorted) -> Self {
        sorted.set_environment(env);
        let page = sorted.page(sheets);
        let mut cascade = Self {
            env,
            own: sorted.own(),
            keyframes: FastMap::default(),
            registered: FastMap::default(),
            unset: Custom::default(),
            uses_hover: page.uses_hover,
            uses_containers: page.uses_containers,
            page,
            shadows: FastMap::default(),
            containers: None,
            resolve: &|url| url.to_string(),
        };
        for sheet in sheets {
            cascade.registered.extend(sheet.registered.iter().map(|r| (r.name.as_str(), r)));
            for (media, keyframes) in &sheet.keyframes {
                if media.iter().all(|query| env.matches(query)) {
                    cascade.keyframes.insert(&keyframes.name, keyframes);
                }
            }
        }
        let initial: Own = cascade.registered.values().filter_map(|r| Some((r.name.as_str().into(), Some(Rc::from(&**r.initial.as_ref()?))))).collect();
        if !initial.is_empty() {
            cascade.unset = Custom::default().with(initial);
        }
        cascade
    }

    /// Adds the style sheets of shadow trees, by their roots.
    pub fn with_shadows(mut self, shadows: &[(NodeId, Vec<&'a Stylesheet>)], sorted: &mut Sorted) -> Self {
        let mut before = std::mem::take(&mut sorted.others);
        // Elements of a kind mostly share their sheets.
        let mut known: FastMap<Vec<usize>, Rc<Rules>> = FastMap::default();
        for (root, sheets) in shadows {
            let names = sheets.iter().map(|s| std::ptr::from_ref(*s) as usize).collect();
            let rules = known.entry(names).or_insert_with(|| {
                // What the page has by the same name comes first.
                for (media, keyframes) in sheets.iter().flat_map(|s| &s.keyframes) {
                    if media.iter().all(|query| self.env.matches(query)) {
                        self.keyframes.entry(&keyframes.name).or_insert(keyframes);
                    }
                }
                let source = source_of(sheets);
                let mut hasher = Quick::default();
                source.iter().for_each(|&n| hasher.write_u64(n));
                let hash = hasher.finish();
                let same = before.get_mut(&hash).and_then(|list| list.iter().position(|r| r.source == source).map(|at| list.swap_remove(at)));
                let rules = same.unwrap_or_else(|| {
                    let mut rules = Rules::default();
                    rules.extend(sheets, source, &self.env, true);
                    Rc::new(rules)
                });
                sorted.others.entry(hash).or_default().push(rules.clone());
                rules
            });
            self.uses_hover |= rules.uses_hover;
            self.uses_containers |= rules.uses_containers;
            self.shadows.insert(*root, rules.clone());
        }
        self
    }

    /// Sets what makes addresses in `style` attributes absolute; without it, they stay as they are.
    pub fn with_addresses(mut self, resolve: &'a dyn Fn(&str) -> String) -> Self {
        self.resolve = resolve;
        self
    }

    /// Sets how large the elements are that can be asked for it. Without, no such rule applies.
    pub fn with_containers(mut self, containers: &'a HashMap<NodeId, Container>) -> Self {
        self.containers = Some(containers);
        self
    }

    /// Whether anything depends on the size of what it is in.
    pub fn uses_containers(&self) -> bool {
        self.uses_containers
    }

    /// Whether the boxes around an element are as its rule wants them.
    fn is_contained(&self, doc: &Document, node: NodeId, entry: &Entry) -> bool {
        entry.rule.containers.iter().all(|(name, query)| {
            let own = Some(node).filter(|_| entry.selector().pseudo.is_some());
            own.into_iter()
                .chain(doc.shown_ancestors(node).filter(|&n| n != node))
                .filter_map(|n| self.containers?.get(&n))
                .find(|c| c.answers(name.as_deref(), query))
                .is_some_and(|c| c.matches(query, &self.env))
        })
    }

    /// Whether anything looks different under the mouse.
    pub fn uses_hover(&self) -> bool {
        self.uses_hover
    }

    /// Computes the styles of all elements. `hovered` is the element under the mouse and
    /// everything around it. If the document has shadow trees, their slots have to be filled.
    pub fn compute(&self, doc: &Document, hovered: &[NodeId]) -> Styles {
        self.compute_again(doc, hovered, &mut Memory::default())
    }

    /// The same, but takes what it can from the time before.
    pub fn compute_again(&self, doc: &Document, hovered: &[NodeId], memory: &mut Memory) -> Styles {
        self.compute_moving(doc, hovered, memory, &mut Motion::default(), None)
    }

    /// What has to be looked at again, by the bits above. None if that is everything.
    fn touched(&self, doc: &Document, memory: &mut Memory) -> Option<Vec<u8>> {
        let rules = (self.own.number, self.page.number, self.shadows.iter().map(|(&root, r)| (root, r.number)).collect::<FastMap<_, _>>());
        let before = std::mem::replace(&mut memory.rules, rules);
        let touches = doc.touched_since(&mut memory.seen)?;
        if (before.0, before.1) != (self.own.number, self.page.number) {
            return None;
        }
        let mut marks = vec![0u8; doc.len()];
        let mut mark = |node: Option<NodeId>, bits: u8| {
            // The root of a shadow tree is not shown itself, but as what is in its host.
            let shown = node.map(|n| doc.host_of(n).unwrap_or(n));
            shown.into_iter().for_each(|n| marks[n.0] |= bits);
        };
        for root in before.2.keys().chain(memory.rules.2.keys()) {
            if before.2.get(root) != memory.rules.2.get(root) {
                mark(Some(*root), INSIDE);
            }
        }
        let mut all: Vec<&Rules> = vec![&self.own, &self.page];
        for rules in self.shadows.values() {
            if !all.iter().any(|r| r.number == rules.number) {
                all.push(rules);
            }
        }
        let mut defined: Vec<&str> = Vec::new();
        for touch in touches {
            match touch {
                Touch::Defined(name) => defined.push(name),
                Touch::Attr(node, name, old) => {
                    let asked = all.iter().any(|r| r.mentioned.attributes.contains_key(name));
                    let now = doc.attr(*node, name).unwrap_or("");
                    let old = old.as_deref().unwrap_or("");
                    let bits = match &**name {
                        _ if asked => INSIDE | ORDER,
                        "class" => {
                            let one = |a: &str, b: &str| {
                                a.split_ascii_whitespace().any(|c| all.iter().any(|r| r.mentioned.classes.contains_key(c)) && !b.split_ascii_whitespace().any(|o| o == c))
                            };
                            if one(old, now) || one(now, old) { INSIDE | ORDER } else { 0 }
                        }
                        "id" if old != now => {
                            if all.iter().any(|r| r.mentioned.ids.contains_key(old) || r.mentioned.ids.contains_key(now)) { INSIDE | ORDER } else { 0 }
                        }
                        "id" | "role" | "title" | "tabindex" | "src" | "alt" => 0,
                        "style" => SELF,
                        name if name.starts_with("aria-") || name.starts_with("data-") => 0,
                        _ => INSIDE | ORDER,
                    };
                    mark(Some(*node), bits & !ORDER);
                    if bits & ORDER != 0 {
                        mark(doc.parent(*node), ORDER);
                    }
                }
                Touch::Children(node) => {
                    mark(Some(*node), ORDER);
                    // Someone next to it can ask whether it is empty.
                    mark(doc.parent(*node), ORDER);
                }
                Touch::Moved(node) | Touch::Other(node) => {
                    mark(Some(*node), INSIDE);
                    mark(doc.parent(*node), ORDER);
                }
            }
        }
        if !defined.is_empty() && all.iter().any(|r| r.mentioned.defined) {
            let is_one = |n: NodeId| doc.element(n).is_some_and(|e| e.name.contains('-') && defined.contains(&e.name.as_str()));
            (0..doc.len()).map(NodeId).filter(|&n| is_one(n)).for_each(|n| marks[n.0] |= INSIDE);
        }
        Some(marks)
    }

    /// The same, with everything where it is on its way from how it looked before.
    pub fn compute_moving(&self, doc: &Document, hovered: &[NodeId], memory: &mut Memory, motion: &mut Motion, looked: Option<&Styles>) -> Styles {
        if memory.env != self.env {
            *memory = Memory { env: self.env, ..Memory::default() };
        }
        let marks = self.touched(doc, memory);
        memory.round += 1;
        memory.kept.resize_with(doc.len(), || None);
        let round = memory.round;
        let other_hovered = memory.hovered != hovered;
        if other_hovered {
            memory.hovered = hovered.to_vec();
        }
        let focused = (doc.focus().map(|f| doc.shown_ancestors(f).collect()).unwrap_or_default(), doc.focus_shows());
        let other_focused = std::mem::replace(&mut memory.focused, focused) != memory.focused;
        let again = STATE | if other_hovered { HOVER } else { 0 } | if other_focused { FOCUS } else { 0 };
        let mut styles = Styles { elements: vec![None; doc.len()], pseudo: FastMap::default() };
        let matcher = Matcher::new(doc, hovered);
        if memory.initial.as_ref().is_some_and(|i| i.custom != self.unset) {
            memory.initial = None;
        }
        let initial = memory.initial.get_or_insert_with(|| Rc::new(ComputedStyle { custom: self.unset.clone(), ..ComputedStyle::initial() })).clone();
        let mut rem = initial.font_size;
        let mut in_svg = vec![false; doc.len()];
        // Where what is inside goes by how things look at rest, and not by how they are shown.
        let mut at_rest: FastMap<NodeId, Rc<ComputedStyle>> = FastMap::default();
        let mut depth = vec![0u16; doc.len()];
        // What has to be looked at again, also for what is around.
        let mut stale = vec![0u8; doc.len()];
        // The tree that each element is in, and how far inside of others each tree is.
        let mut trees = vec![Document::ROOT; doc.len()];
        let mut levels: FastMap<NodeId, i32> = FastMap::default();
        let mut waiting: Vec<(NodeId, Option<NodeId>)> = vec![(Document::ROOT, None)];
        while let Some((node, outer)) = waiting.pop() {
            waiting.extend(doc.shown_children(node).iter().rev().map(|&c| (c, Some(node))));
            let Some(element) = doc.element(node) else { continue };
            depth[node.0] = outer.map_or(0, |p| depth[p.0].saturating_add(1));
            let place = doc.parent(node);
            let inside_element = place.is_some_and(|p| doc.element(p).is_some());
            if let Some(p) = place {
                trees[node.0] = if inside_element { trees[p.0] } else { p };
            }
            if let Some(root) = doc.shadow_root(node) {
                levels.insert(root, levels.get(&trees[node.0]).copied().unwrap_or(0) + 1);
            }
            let mut kept = memory.kept[node.0].take().filter(|k| k.round + 1 == round && k.outer == outer);
            let mark = match &marks {
                Some(marks) if kept.is_some() => marks[node.0] | outer.map_or(0, |p| stale[p.0] & (INSIDE | ORDER)),
                _ => INSIDE,
            };
            stale[node.0] = mark;
            let above = place.filter(|_| inside_element).and_then(|p| memory.kept[p.0].as_ref()).map(|k| k.names).unwrap_or_default();
            let names = match &kept {
                Some(kept) if mark & INSIDE == 0 => kept.names,
                _ => {
                    let mut names = above;
                    names.add(element);
                    names
                }
            };
            let old = kept.as_mut().and_then(|k| k.found.take());
            // The room is used again.
            let keep = |memory: &mut Memory, found: Option<Found>| {
                let new = Kept { round, outer, names, found };
                memory.kept[node.0] = Some(match kept {
                    Some(mut kept) => {
                        *kept = new;
                        kept
                    }
                    None => Box::new(new),
                });
            };
            // Scripts can nest things without end; what is that far inside is not shown.
            if depth[node.0] as usize > MAX_DEPTH + 8 || doc.scripting && element.name == "noscript" {
                keep(memory, None);
                continue;
            }
            let is_root = place == Some(Document::ROOT);
            in_svg[node.0] = element.name == "svg" || outer.is_some_and(|p| in_svg[p.0]);
            let parent = if is_root {
                initial.clone()
            } else {
                // Without a style, the parent is not displayed, and neither is this.
                match outer.and_then(|p| at_rest.get(&p).or(styles.get(p))).filter(|p| p.display != Display::None) {
                    Some(parent) => parent.clone(),
                    // Shapes can be used from elsewhere even if they are not displayed here.
                    None if in_svg[node.0] => outer.and_then(|p| styles.get(p)).unwrap_or(&initial).clone(),
                    None => {
                        keep(memory, None);
                        continue;
                    }
                }
            };
            let old = old.filter(|f| mark & (SELF | INSIDE) == 0 && (mark & ORDER == 0 || f.asked & PLACES == 0) && f.asked & again == 0);
            let is_same = |f: &Found| Rc::ptr_eq(&f.parent, &parent) && f.rem == rem;
            let mut matches = None;
            // From the least work to the most: it is as it was, it was like this somewhere, or
            // it is something new.
            let found = if old.as_ref().is_some_and(is_same) {
                old
            } else {
                let (asked, hash, source) = match old {
                    Some(old) => (old.asked, old.hash, old.source),
                    None => {
                        matcher.take_asked();
                        let all = self.matching(doc, &matcher, element, node, &above, &trees, &levels);
                        let mut asked = matcher.take_asked();
                        if all.1 {
                            asked |= STATE;
                        }
                        let source = self.source(doc, node, element, &all.0, in_svg[node.0], is_root);
                        matches = Some(all.0);
                        (asked, source.hash(), Rc::new(source))
                    }
                };
                let mut hasher = Quick::default();
                hasher.write_usize(Rc::as_ptr(&parent) as usize);
                hasher.write_u64(hash);
                let place = hasher.finish();
                let known = memory.find(place, &parent, rem, &source);
                let (three, shared) = match known {
                    Some(three) => (three, true),
                    None => {
                        let matches = matches.unwrap_or_else(|| self.matching(doc, &matcher, element, node, &above, &trees, &levels).0);
                        let (three, shared) = self.three(&matches, &source, &parent, rem, element);
                        if shared {
                            memory.add(place, Known { parent: parent.clone(), rem, source: source.clone(), styles: three.clone() });
                        }
                        (three, shared)
                    }
                };
                let still = three.iter().flatten().all(|s| s.transition.is_none() && s.animation.is_none());
                shared.then(|| Found { parent: parent.clone(), rem, asked, hash, source: source.clone(), styles: three.clone(), still }).or_else(|| {
                    // This one can't be kept, but is needed for now.
                    Some(Found { parent: parent.clone(), rem: f32::NAN, asked: STATE, hash, source, styles: three, still })
                })
            };
            let new = found.as_ref().unwrap();
            if let Some(own) = new.styles[0].as_ref().filter(|_| is_root) {
                rem = own.font_size;
            }
            styles.elements[node.0] = new.styles[0].clone();
            for (pseudo, style) in [PseudoElement::Before, PseudoElement::After].into_iter().zip(&new.styles[1..]) {
                if let Some(style) = style {
                    styles.pseudo.insert((node, pseudo), style.clone());
                }
            }
            if !new.still || motion.knows(node) {
                self.set_in_motion(motion, looked, node, element, &parent, rem, &mut styles, &mut at_rest);
            }
            keep(memory, found);
        }
        motion.finish();
        memory.clean();
        styles
    }

    fn source(&self, doc: &Document, node: NodeId, element: &Element, matches: &[Match], in_svg: bool, is_root: bool) -> Source {
        Source {
            rules: matches.iter().map(|m| (m.rule.number, m.selector().specificity, m.layer, m.selector().pseudo, m.inside)).collect(),
            hints: hints::of(doc, node, in_svg),
            inline: element.attr("style").unwrap_or("").to_string(),
            is_root,
        }
    }

    /// Works out the styles of an element, and says whether they are the same wherever the
    /// source is.
    fn three(&self, matches: &[Match], source: &Source, parent: &ComputedStyle, rem: f32, element: &Element) -> (Three, bool) {
        let parse = |css: &str| if css.is_empty() { Vec::new() } else { parse_declarations(css, self.resolve) };
        let (hints, inline) = (parse(&source.hints), parse(&source.inline));
        let mut style = self.style(matches, None, &hints, &inline, parent, rem, element);
        let mut rem = rem;
        if source.is_root {
            rem = style.font_size;
            style.display = if style.display == Display::None { Display::None } else { style.display.blockified() };
        }
        let style = Rc::new(style);
        let mut three = [None, None, None];
        if style.display != Display::None {
            for (place, pseudo) in [PseudoElement::Before, PseudoElement::After].into_iter().enumerate() {
                if matches.iter().any(|m| m.selector().pseudo == Some(pseudo)) {
                    let inner = self.style(matches, Some(pseudo), &[], &[], &style, rem, element);
                    if inner.content.is_some() && inner.display != Display::None {
                        three[place + 1] = Some(Rc::new(inner));
                    }
                }
            }
        }
        three[0] = Some(style);
        // Addresses and attributes can differ where all the rest is the same.
        let special = |name: &str, value: &[Token]| name == "content" && value.iter().any(|t| matches!(t, Token::Function(f) if f != "counter"));
        let shared = !matches.iter().flat_map(|m| &m.rule.declarations).any(|d| special(&d.name, &d.value))
            && !hints.iter().chain(&inline).any(|d| special(&d.name, &d.value) || d.value.iter().any(|t| matches!(t, Token::Url(_))));
        (three, shared)
    }

    #[allow(clippy::too_many_arguments)]
    fn set_in_motion(
        &self,
        motion: &mut Motion,
        before: Option<&Styles>,
        node: NodeId,
        element: &Element,
        parent: &ComputedStyle,
        rem: f32,
        styles: &mut Styles,
        at_rest: &mut FastMap<NodeId, Rc<ComputedStyle>>,
    ) {
        let Some(own) = styles.elements[node.0].clone() else { return };
        let around = |parent| Around { parent, rem, width: self.env.width, height: self.env.height, element, keyframes: &self.keyframes };
        if let Some((shown, inside)) = motion.visit((node, None), before.and_then(|b| b.get(node)), &own, &around(parent)) {
            if !inside {
                at_rest.insert(node, own.clone());
            }
            styles.elements[node.0] = Some(shown);
        }
        for pseudo in [PseudoElement::Before, PseudoElement::After] {
            let Some(style) = styles.pseudo.get(&(node, pseudo)).cloned() else { continue };
            if let Some((shown, _)) = motion.visit((node, Some(pseudo)), before.and_then(|b| b.pseudo(node, pseudo)), &style, &around(&own)) {
                styles.pseudo.insert((node, pseudo), shown);
            }
        }
    }

    /// The rules for an element, the weakest first, and whether the size of something decided.
    #[allow(clippy::too_many_arguments)]
    fn matching<'e>(
        &'e self,
        doc: &Document,
        matcher: &Matcher,
        element: &Element,
        node: NodeId,
        above: &Names,
        trees: &[NodeId],
        levels: &FastMap<NodeId, i32>,
    ) -> (Vec<Match<'e>>, bool) {
        let sized = std::cell::Cell::new(false);
        let is_contained = |entry: &Entry| {
            sized.set(sized.get() || !entry.rule.containers.is_empty());
            self.is_contained(doc, node, entry)
        };
        let tree = trees[node.0];
        let page = if tree == Document::ROOT { Some(&*self.page) } else { self.shadows.get(&tree).map(|r| &**r) };
        let mut found: Vec<Match> = Vec::new();
        for rules in [&*self.own].into_iter().chain(page) {
            for entry in rules.for_element(element) {
                if entry.fits(above) && matcher.matches(entry.selector(), node) && is_contained(entry) {
                    found.push(Match { entry, inside: 0 });
                }
            }
        }
        if doc.has_shadows() {
            let level = |tree: NodeId| levels.get(&tree).copied().unwrap_or(0);
            let mut add = |entries: &'e [Entry], inside: i32, fits: &dyn Fn(&Selector) -> bool| {
                let fitting = entries.iter().filter(|e| fits(e.selector()) && is_contained(e));
                found.extend(fitting.map(|entry| Match { entry, inside }));
            };
            // Its own shadow tree can say how it looks,
            if let Some(rules) = doc.shadow_root(node).and_then(|root| self.shadows.get(&root)) {
                add(&rules.hosts, 1, &|s| matcher.matches_host(s, node));
            }
            // and the one that shows it,
            for slot in std::iter::successors(doc.slot_of(node), |&s| doc.slot_of(s)) {
                if let Some(rules) = self.shadows.get(&trees[slot.0]) {
                    add(&rules.slotted, level(trees[slot.0]) - level(tree), &|s| matcher.matches_slotted(s, slot, node));
                }
            }
            // and those around, if it has a name for them.
            let mut names: Vec<&str> = element.attr("part").unwrap_or("").split_ascii_whitespace().collect();
            let mut inner = tree;
            while let Some(host) = doc.host_of(inner).filter(|_| !names.is_empty()) {
                inner = trees[host.0];
                let rules = if inner == Document::ROOT { Some(&*self.page) } else { self.shadows.get(&inner).map(|r| &**r) };
                if let Some(rules) = rules {
                    add(&rules.parts, level(inner) - level(tree), &|s| matcher.matches_part(s, host, &names, node));
                }
                let handed_on = doc.attr(host, "exportparts").unwrap_or("").split(',').filter_map(|pair| {
                    let (own, outside) = pair.split_once(':').unwrap_or((pair, pair));
                    names.contains(&own.trim()).then_some(outside.trim())
                });
                names = handed_on.collect();
            }
        }
        // Trees further outside win.
        found.sort_unstable_by_key(|e| (e.author, -e.inside, e.layer, e.selector().specificity, e.order));
        (found, sized.get())
    }

    #[allow(clippy::too_many_arguments)]
    fn style(
        &self,
        matches: &[Match],
        pseudo: Option<PseudoElement>,
        hints: &[Declaration],
        inline: &[Declaration],
        parent: &ComputedStyle,
        rem: f32,
        element: &Element,
    ) -> ComputedStyle {
        let mut found: Vec<(Priority, &Declaration)> = Vec::new();
        for entry in matches.iter().filter(|m| m.selector().pseudo == pseudo) {
            for declaration in &entry.rule.declarations {
                // Importance turns the order of origins and layers around.
                let (level, tree, layer) = match (entry.author, declaration.important) {
                    (false, false) => (0, 0, entry.layer),
                    (true, false) => (2, -entry.inside, entry.layer),
                    (true, true) => (4, entry.inside, -entry.layer),
                    (false, true) => (6, 0, -entry.layer),
                };
                found.push(((level, tree, false, layer, entry.selector().specificity, entry.order), declaration));
            }
        }
        found.extend(hints.iter().map(|d| ((1, 0, false, 0, 0, 0), d)));
        found.extend(inline.iter().map(|d| ((if d.important { 4 } else { 2 }, 0, true, 0, 0, 0), d)));
        found.sort_by_key(|(priority, _)| *priority);
        // `all` ends whatever was said before it, also what would be worked out later. To go back
        // to what the browser does, only that of the page is left out.
        let ends = |d: &Declaration| d.name == "all" && matches!(keyword(&d.value).as_deref(), Some("initial" | "inherit" | "unset" | "revert"));
        if let Some(at) = found.iter().rposition(|(_, d)| ends(d)) {
            let from = if keyword(&found[at].1.value).as_deref() == Some("revert") { 1 } else { 0 };
            let mut index = 0;
            found.retain(|(priority, d)| {
                index += 1;
                index > at || priority.0 < from || d.name.starts_with("--") || d.name == "direction"
            });
        }

        let mut style = ComputedStyle::inheriting(parent);
        self.custom_properties(&mut style, &found);
        let cx = Context { parent, rem, width: self.env.width, height: self.env.height, element: Some(element) };
        // What currentcolor means is only known once the color is.
        for first in [true, false] {
            if !first {
                for side in [&mut style.border.top, &mut style.border.right, &mut style.border.bottom, &mut style.border.left] {
                    (side.color, side.width) = (style.color, 3.0);
                }
            }
            for (_, declaration) in found.iter().filter(|(_, d)| comes_first(&d.name) == first) {
                if declaration.name.starts_with("--") {
                    continue;
                }
                if has_variables(&declaration.value) {
                    if let Some(value) = substitute(&declaration.value, &style.custom) {
                        apply(&mut style, &declaration.name, crate::token::trim(&value), &cx);
                    }
                } else {
                    apply(&mut style, &declaration.name, &declaration.value, &cx);
                }
            }
        }
        for side in [&mut style.border.top, &mut style.border.right, &mut style.border.bottom, &mut style.border.left] {
            if side.style == BorderStyle::None {
                side.width = 0.0;
            }
        }
        if style.is_out_of_flow() {
            style.float = Float::None;
        }
        // Lines under text don't go on into boxes that stand for themselves.
        if style.is_out_of_flow() || style.is_float() || matches!(style.display, Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable) {
            let own = |line: fn(&Decoration) -> bool| line(&style.decoration) && !line(&parent.decoration);
            style.decoration = Decoration {
                underline: own(|d| d.underline),
                overline: own(|d| d.overline),
                line_through: own(|d| d.line_through),
                color: style.decoration.color,
            };
            style.display = if style.is_out_of_flow() || style.is_float() { style.display.blockified() } else { style.display };
        }
        // One axis can't stay open when the other one scrolls or cuts off.
        if style.clips() {
            for axis in [&mut style.overflow_x, &mut style.overflow_y] {
                if *axis == Overflow::Visible {
                    *axis = Overflow::Scroll;
                }
            }
        }
        style
    }

    fn custom_properties(&self, style: &mut ComputedStyle, found: &[(Priority, &Declaration)]) {
        let around = style.custom.clone();
        let mut own = Own::default();
        for registered in self.registered.values().filter(|r| !r.inherits) {
            let name = registered.name.as_str();
            if around.get(name) != self.unset.get(name) {
                own.insert(name.into(), self.unset.get(name).map(Into::into));
            }
        }
        for (_, declaration) in found.iter().filter(|(_, d)| d.name.starts_with("--")) {
            let name = declaration.name.as_str();
            let value: Option<Rc<[Token]>> = match declaration.value.as_slice() {
                [Token::Ident(word)] if word == "initial" => self.unset.get(name).map(Into::into),
                [Token::Ident(word)] if matches!(word.as_str(), "inherit" | "unset") => {
                    own.remove(name);
                    continue;
                }
                // `--a: var(--a)` here means the one of the parent.
                value if has_variables(value) && value.iter().any(|t| matches!(t, Token::Ident(i) if i == name)) => match substitute(value, &around) {
                    Some(value) => Some(value.into()),
                    None => continue,
                },
                value => Some(value.into()),
            };
            match own.get_mut(name) {
                Some(old) => *old = value,
                None => _ = own.insert(name.into(), value),
            }
        }
        // Variables inside variables count where they are written, not where they are used.
        if own.values().flatten().any(|v| has_variables(v)) {
            let known = around.with(own.clone());
            for value in own.values_mut() {
                if let Some(tokens) = value
                    && has_variables(tokens)
                {
                    *value = substitute(tokens, &known).map(Into::into);
                }
            }
        }
        // Some pages set the same ones on every element.
        own.retain(|name, value| around.get(name) != value.as_deref());
        if !own.is_empty() {
            style.custom = around.with(own);
        }
    }
}
