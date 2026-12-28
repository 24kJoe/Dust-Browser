//! The functions behind `$` in `dom.js`. Nodes are numbers there, and -1 is none.

use std::rc::Rc;
use std::time::{Duration, Instant};

use dust_css::{Display, Matcher, Position, Spec, Timing, WhiteSpace, parse_selectors, parse_stylesheet, supports, supports_condition, tokenize};
use dust_html::{Control, Document, NodeData, NodeId, parse_fragment, parse_with};
use dust_js::{Args, NativeFn, Res, Value, Vm};
use dust_layout::Rect;
use dust_net::{Request, Url, decode_text, may_load, script_cookies, set_script_cookie};
use dust_render::turned;
use dust_svg::turn_of;

use super::fields::Action;
use super::script::{self, Ask, page};
use super::{Page, Picture, Stale, Wanted};

type R = Res<Value>;

pub(super) fn node(vm: &mut Vm, a: &Args, i: usize) -> Option<NodeId> {
    match a.get(vm, i) {
        Value::Num(n) if n >= 0.0 && (n as usize) < page(vm).doc.len() => Some(NodeId(n as usize)),
        _ => None,
    }
}

/// The node an argument stands for; without one, there is nothing to do.
macro_rules! node {
    ($vm:ident, $a:ident, $i:expr, $or:expr) => {
        match crate::page::natives::node($vm, $a, $i) {
            Some(n) => n,
            None => return Ok($or),
        }
    };
}
pub(super) use node as node_or;

pub(super) fn text(vm: &mut Vm, a: &Args, i: usize) -> Res<String> {
    let v = a.get(vm, i);
    vm.to_text(&v)
}

pub(super) fn number(vm: &mut Vm, a: &Args, i: usize) -> Res<f64> {
    let v = a.get(vm, i);
    vm.to_number(&v)
}

pub(super) fn truth(vm: &mut Vm, a: &Args, i: usize) -> bool {
    let v = a.get(vm, i);
    vm.truthy(&v)
}

/// About how much room a node takes, besides its texts. The nodes of a page are never freed, so
/// that scripts can't make any number of them.
const NODE: usize = 250;

/// Makes sure that HTML does not become more nodes than there is room for.
fn use_html(vm: &mut Vm, html: &str) -> Res<()> {
    vm.use_up(html.len() + html.bytes().filter(|&b| b == b'<').count() * NODE)
}

/// Something is replaced; only what is longer than before counts.
fn use_more(vm: &mut Vm, new: usize, old: usize) -> Res<()> {
    vm.use_up(new.saturating_sub(old))
}

fn id(n: Option<NodeId>) -> R {
    Ok(Value::Num(n.map_or(-1.0, |n| n.0 as f64)))
}

fn ids(vm: &mut Vm, list: impl IntoIterator<Item = NodeId>) -> R {
    let list = list.into_iter().map(|n| Value::Num(n.0 as f64)).collect();
    Ok(vm.array(list).into())
}

fn numbers(vm: &mut Vm, list: &[f32]) -> R {
    let list = list.iter().map(|&n| Value::Num(n as f64)).collect();
    Ok(vm.array(list).into())
}

pub(super) fn texts(vm: &mut Vm, list: Vec<String>) -> R {
    let list = list.into_iter().map(Value::from).collect();
    Ok(vm.array(list).into())
}

fn maybe(s: Option<String>) -> R {
    Ok(s.map_or(Value::Null, Value::from))
}

pub(super) const NOTHING: Value = Value::Undefined;

fn is_foreign(p: &Page, n: NodeId) -> bool {
    let live = p.live.as_ref();
    live.is_some_and(|l| l.foreign.contains(&n)) || p.doc.ancestors(n).take_while(|&n| p.doc.name(n) != "foreignobject").any(|n| matches!(p.doc.name(n), "svg" | "math"))
}

/// Which of two nodes comes first. None if they have nothing to do with each other.
fn compare(doc: &Document, a: NodeId, b: NodeId) -> Option<std::cmp::Ordering> {
    let way = |n: NodeId| {
        let mut way: Vec<NodeId> = doc.ancestors(n).collect();
        if way.first() != Some(&n) {
            way.insert(0, n);
        }
        way.reverse();
        way
    };
    let (a, b) = (way(a), way(b));
    if a[0] != b[0] {
        return None;
    }
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let (Some(x), Some(y)) = (a.get(same), b.get(same)) else { return Some(a.len().cmp(&b.len())) };
    let children = doc.children(a[same - 1]);
    children.iter().find(|c| *c == x || *c == y).map(|c| if c == x { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater })
}

/// The address as [href, protocol, name, password, host, hostname, port, path, query, fragment, origin].
fn parts(url: &Url) -> Vec<String> {
    let port = url.port.map(|p| p.to_string()).unwrap_or_default();
    let host = if port.is_empty() { url.host.clone() } else { format!("{}:{port}", url.host) };
    let mark = |mark: &str, s: &Option<String>| s.as_ref().filter(|s| !s.is_empty()).map_or(String::new(), |s| format!("{mark}{s}"));
    let origin = if matches!(url.scheme.as_str(), "http" | "https") { url.origin() } else { "null".into() };
    vec![url.to_string(), format!("{}:", url.scheme), String::new(), String::new(), host, url.host.clone(), port, url.path.clone(), mark("?", &url.query), mark("#", &url.fragment), origin]
}

fn with_part(url: &Url, part: &str, value: &str) -> Option<Url> {
    let mut u = url.clone();
    let after = |c: char| Some(value.strip_prefix(c).unwrap_or(value).to_string()).filter(|v| !v.is_empty());
    match part {
        "protocol" => u.scheme = value.trim_end_matches(':').to_ascii_lowercase(),
        "hostname" => u.host = value.into(),
        "host" => {
            let (host, port) = value.split_once(':').unwrap_or((value, ""));
            (u.host, u.port) = (host.into(), port.parse().ok());
        }
        "port" => u.port = value.parse().ok(),
        "pathname" => u.path = if value.starts_with('/') { value.into() } else { format!("/{value}") },
        "search" => u.query = after('?').map(|q| q.replace('#', "%23")),
        "hash" => u.fragment = after('#'),
        _ => {}
    }
    if part == "pathname" {
        u.path = u.path.replace('?', "%3F").replace('#', "%23");
    }
    Url::parse(&u.to_string())
}

impl Page {
    fn viewport(&self) -> (f32, f32) {
        self.view()
    }

    /// Where an element is in the window, as far as that is known without drawing it.
    fn place(&self, n: NodeId) -> Option<Rect> {
        let mut rect = self.places.get(&n)?.0;
        let styles = self.styles.as_ref()?;
        let mut fixed = false;
        for at in self.doc.shown_ancestors(n) {
            if at != n && let Some(s) = self.scrolled.get(&at) {
                rect = rect.moved(-s.0, -s.1);
            }
            let Some(style) = styles.get(at) else { continue };
            // Where things are only moved, the layout has done it.
            if let Some((own, Some(_))) = self.places.get(&at).filter(|p| style.is_moved() && style.shift(p.0.width, p.0.height).is_none()) {
                rect = turned(&rect, &turn_of(style, [own.x, own.y, own.width, own.height]));
            }
            if let Some(by) = self.list.stuck.get(&at) {
                rect = rect.moved(by.0, by.1);
            }
            if style.position == Position::Fixed {
                fixed = true;
                break;
            }
        }
        Some(if fixed { rect } else { rect.moved(-self.scroll.0, -self.scroll.1) })
    }

    /// What scripts call client, scroll size and scroll position.
    fn measures(&self, n: NodeId) -> [f32; 8] {
        let view = self.viewport();
        if Some(n) == self.doc.html() {
            return [0.0, 0.0, view.0, view.1, self.size().0, self.size().1, self.scroll.0, self.scroll.1];
        }
        let Some(b) = self.places.get(&n).and_then(|p| p.1).and_then(|id| Some(self.tree.as_ref()?.get(id))) else { return [0.0; 8] };
        let (width, height) = (b.rect.width - b.border.left - b.border.right, b.rect.height - b.border.top - b.border.bottom);
        let at = self.scrolled.get(&n).copied().unwrap_or_default();
        let bar = self.list.scrollers.iter().find(|s| s.node == n);
        let content = bar.map_or(b.content_size, |s| s.content);
        [b.border.left, b.border.top, width, height, content.0.max(width), content.1.max(height), at.0, at.1]
    }

    /// The text of an element as someone sees it.
    fn seen_text(&mut self, root: NodeId) -> String {
        self.update_styles();
        let Some(styles) = &self.styles else { return String::new() };
        if styles.get(root).is_none_or(|s| s.display == Display::None) {
            return self.doc.text_content(root);
        }
        enum Step {
            Node(NodeId),
            Line,
            Tab,
        }
        let mut out = String::new();
        // How many line breaks are due before the next text.
        let mut due = 0usize;
        let mut steps = vec![Step::Node(root)];
        while let Some(step) = steps.pop() {
            let n = match step {
                Step::Node(n) => n,
                Step::Line => {
                    due = due.max(1);
                    continue;
                }
                Step::Tab => {
                    out.push('\t');
                    continue;
                }
            };
            match &self.doc.node(n).data {
                NodeData::Text(t) => {
                    let Some(style) = self.doc.parent(n).and_then(|p| styles.get(p)) else { continue };
                    if !style.visible {
                        continue;
                    }
                    let keeps = matches!(style.white_space, WhiteSpace::Pre | WhiteSpace::PreWrap);
                    let shown = if keeps {
                        t.clone()
                    } else {
                        let mut line = String::new();
                        for c in t.chars() {
                            if !c.is_ascii_whitespace() {
                                line.push(c);
                            } else if !line.ends_with(' ') && !(line.is_empty() && (due > 0 || out.is_empty() || out.ends_with([' ', '\n', '\t']))) {
                                line.push(' ');
                            }
                        }
                        line
                    };
                    if shown.is_empty() {
                        continue;
                    }
                    if due > 0 {
                        out.truncate(out.trim_end_matches(' ').len());
                        if !out.is_empty() {
                            out.push_str(&"\n".repeat(due));
                        }
                        due = 0;
                    }
                    out.push_str(&shown);
                }
                NodeData::Element(e) => {
                    let Some(style) = styles.get(n).filter(|s| s.display != Display::None) else { continue };
                    if e.name == "br" {
                        out.push('\n');
                        continue;
                    }
                    let block = !style.display.is_inline_level() && !matches!(style.display, Display::Contents | Display::TableCell);
                    if block && n != root {
                        due = due.max(if e.name == "p" { 2 } else { 1 });
                        steps.push(Step::Line);
                    }
                    if style.display == Display::TableCell && self.doc.children(self.doc.parent(n).unwrap_or(n)).iter().rev().find(|&&c| self.doc.element(c).is_some()) != Some(&n) {
                        steps.push(Step::Tab);
                    }
                    steps.extend(self.doc.children(n).iter().rev().map(|&c| Step::Node(c)));
                }
                _ => {}
            }
        }
        out.trim_end_matches([' ', '\n']).to_string()
    }

    /// Adds rules to the end of a sheet, which is a lot less work than reading all of it again.
    fn more_rules(&mut self, index: usize, css: &str) {
        let base = self.base.clone();
        let more = parse_stylesheet(css, &|t| Page::address(&base, t));
        self.sheets[index].css.get_or_insert_default().append(more);
        self.restyle = true;
    }

    fn by_id(&mut self, root: NodeId, name: &str) -> Option<NodeId> {
        let version = self.doc.version();
        let fits = |doc: &Document, n: NodeId| doc.attr(n, "id") == Some(name);
        if root == Document::ROOT
            && let Some(live) = &self.live
            && let Some(&(known, at)) = live.ids.get(name)
        {
            match known {
                Some(n) if fits(&self.doc, n) && self.doc.root_of(n) == root => return known,
                None if at == version => return None,
                _ => {}
            }
        }
        let found = self.doc.descendants(root).find(|&n| fits(&self.doc, n));
        if root == Document::ROOT && let Some(live) = &mut self.live {
            if live.ids.len() > 10_000 {
                live.ids.clear();
            }
            live.ids.insert(name.into(), (found, version));
        }
        found
    }

    /// None if the selector makes no sense.
    fn selectors(&mut self, text: &str) -> Option<Rc<Vec<dust_css::Selector>>> {
        let live = self.live.as_mut()?;
        if let Some(known) = live.selectors.get(text) {
            return known.clone();
        }
        let parsed = parse_selectors(text).map(Rc::new);
        if text.len() > 10_000 {
            return parsed;
        }
        if live.selectors.len() > 2000 {
            live.selectors.clear();
        }
        live.selectors.insert(text.into(), parsed.clone());
        parsed
    }

    fn query(&mut self, root: NodeId, text: &str, all: bool) -> Option<Vec<NodeId>> {
        let simple = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        if root == Document::ROOT && !all && let Some(name) = text.strip_prefix('#').filter(|n| !n.is_empty() && n.chars().all(simple) && !n.starts_with(|c: char| c.is_ascii_digit())) {
            return Some(self.by_id(root, name).into_iter().collect());
        }
        let selectors = self.selectors(text)?;
        let matcher = Matcher::new(&self.doc, &self.hovered).within(root);
        let found = self.doc.descendants(root).filter(|&n| n != root && self.doc.element(n).is_some() && selectors.iter().any(|s| s.pseudo.is_none() && matcher.matches(s, n)));
        Some(if all { found.collect() } else { found.take(1).collect() })
    }

    /// Something that styles do not depend on changed in the fields.
    fn field_set(&mut self) {
        (self.restyle, self.stale) = (true, Stale::Layout);
    }

    fn set_value(&mut self, n: NodeId, value: &str) {
        if self.doc.value(n) == value && self.doc.is_value_changed(n) {
            return;
        }
        self.doc.set_value(n, value);
        self.reset_edit(n);
        self.field_set();
    }

    fn base64(bytes: &[u8]) -> String {
        const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
        for part in bytes.chunks(3) {
            let all = (part[0] as u32) << 16 | (*part.get(1).unwrap_or(&0) as u32) << 8 | *part.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                out.push(if i <= part.len() { LETTERS[(all >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
            }
        }
        out
    }
}

/// How many units of a string of scripts come before a byte of ours, and the other way round.
fn units(text: &str, at: usize) -> usize {
    text[..at].encode_utf16().count()
}

fn bytes(text: &str, units: usize) -> usize {
    let mut seen = 0;
    for (i, c) in text.char_indices() {
        if seen >= units {
            return i;
        }
        seen += c.len_utf16();
    }
    text.len()
}

/// The pairs in a flat list of texts.
fn pairs(vm: &mut Vm, v: &Value) -> Res<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut key = None;
    for v in vm.list_from(v)? {
        let text = vm.to_text(&v)?;
        match key.take() {
            Some(key) => out.push((key, text)),
            None => key = Some(text),
        }
    }
    Ok(out)
}

/// The request that a script described, unless it may not be made.
fn request(vm: &mut Vm, a: &Args, i: usize) -> Res<Result<Request, String>> {
    let (method, url) = (text(vm, a, i)?, text(vm, a, i + 1)?);
    let headers = a.get(vm, i + 2);
    let headers = pairs(vm, &headers)?;
    let body = a.get(vm, i + 3);
    let size = vm.bytes_of(&body).map_or(0, <[u8]>::len);
    vm.use_up(size + 500)?;
    let body = vm.bytes_of(&body).map(<[u8]>::to_vec);
    let from = page(vm).url.clone();
    let Some(url) = Url::parse(&url).filter(|u| may_load(&from, u)) else { return Ok(Err("the address is not allowed here".into())) };
    if !method.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') || method.is_empty() || matches!(method.to_ascii_uppercase().as_str(), "CONNECT" | "TRACE" | "TRACK") {
        return Ok(Err("the method is not allowed".into()));
    }
    // What only the browser itself may say.
    let reserved = |name: &str| {
        name.starts_with("sec-") || name.starts_with("proxy-") || matches!(name, "accept-encoding" | "connection" | "content-length" | "cookie" | "cookie2" | "date" | "dnt" | "expect" | "host" | "keep-alive" | "origin" | "referer" | "te" | "trailer" | "transfer-encoding" | "upgrade" | "via" | "user-agent")
    };
    let broken = |c: char| matches!(c, '\r' | '\n' | '\0');
    let clean = |(name, value): &(String, String)| !reserved(&name.to_ascii_lowercase()) && !name.is_empty() && !name.contains(|c| broken(c) || c == ':') && !value.contains(broken);
    let headers = headers.into_iter().filter(clean).collect();
    let (site, within) = (page(vm).site(), page(vm).outermost().cloned());
    Ok(Ok(Request { method, headers, body, from: Some(site), within, script: true, ..Request::new(url) }))
}

pub(super) const NATIVES: &[(&str, usize, NativeFn)] = &[
    // Nodes
    ("type", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let p = page(vm);
        Ok(Value::Num(match &p.doc.node(n).data {
            NodeData::Element(_) => 1.0,
            NodeData::Text(_) => 3.0,
            NodeData::Comment(_) => 8.0,
            NodeData::Doctype(_) => 10.0,
            NodeData::Document if n == Document::ROOT || p.live.as_ref().is_some_and(|l| l.documents.contains(&n)) => 9.0,
            NodeData::Document => 11.0,
        }))
    }),
    ("name", 1, |vm, a| { let n = node!(vm, a, 0, "".into()); Ok(page(vm).doc.name(n).into()) }),
    ("parent", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(page(vm).doc.parent(n)) }),
    ("children", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); let all = page(vm).doc.children(n).to_vec(); ids(vm, all) }),
    ("child", 2, |vm, a| {
        let n = node!(vm, a, 0, Value::Num(-1.0));
        let last = number(vm, a, 1)? < 0.0;
        let all = page(vm).doc.children(n);
        id(if last { all.last() } else { all.first() }.copied())
    }),
    ("elements", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let doc = &page(vm).doc;
        let all: Vec<_> = doc.children(n).iter().copied().filter(|&c| doc.element(c).is_some()).collect();
        ids(vm, all)
    }),
    ("elementChild", 2, |vm, a| {
        let n = node!(vm, a, 0, Value::Num(-1.0));
        let last = number(vm, a, 1)? < 0.0;
        let doc = &page(vm).doc;
        let mut all = doc.children(n).iter().copied().filter(|&c| doc.element(c).is_some());
        id(if last { all.next_back() } else { all.next() })
    }),
    ("sibling", 3, |vm, a| {
        let n = node!(vm, a, 0, Value::Num(-1.0));
        let (back, elements) = (number(vm, a, 1)? < 0.0, truth(vm, a, 2));
        let doc = &page(vm).doc;
        let Some(all) = doc.parent(n).map(|p| doc.children(p)) else { return id(None) };
        let at = all.iter().position(|&c| c == n).unwrap_or(0);
        let fits = |c: &&NodeId| !elements || doc.element(**c).is_some();
        id(if back { all[..at].iter().rev().find(fits) } else { all[at + 1..].iter().find(fits) }.copied())
    }),
    ("attached", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).doc.is_attached(n).into()) }),
    ("contains", 2, |vm, a| {
        let (n, other) = (node!(vm, a, 0, false.into()), node!(vm, a, 1, false.into()));
        Ok((n == other || page(vm).doc.ancestors(other).any(|p| p == n)).into())
    }),
    ("compare", 2, |vm, a| {
        let (n, other) = (node!(vm, a, 0, NOTHING), node!(vm, a, 1, NOTHING));
        Ok(Value::Num(compare(&page(vm).doc, n, other).map_or(0.0, |o| o as i32 as f64)))
    }),
    ("version", 0, |vm, _| Ok(Value::Num(page(vm).doc.version() as f64))),
    ("text", 1, |vm, a| {
        let n = node!(vm, a, 0, "".into());
        Ok(match &page(vm).doc.node(n).data { NodeData::Text(t) | NodeData::Comment(t) | NodeData::Doctype(t) => t.as_str().into(), _ => "".into() })
    }),
    ("setText", 2, |vm, a| {
        let (n, new) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        let old = if let NodeData::Text(t) | NodeData::Comment(t) = &page(vm).doc.node(n).data { t.len() } else { 0 };
        use_more(vm, new.len(), old)?;
        if let NodeData::Text(t) | NodeData::Comment(t) = &mut page(vm).doc.node_mut(n).data {
            *t = new;
        }
        Ok(NOTHING)
    }),
    ("textContent", 1, |vm, a| { let n = node!(vm, a, 0, "".into()); Ok(page(vm).doc.text_content(n).into()) }),
    ("innerText", 1, |vm, a| { let n = node!(vm, a, 0, "".into()); Ok(page(vm).seen_text(n).into()) }),
    ("create", 1, |vm, a| { let name = text(vm, a, 0)?; vm.use_up(NODE + name.len())?; id(Some(page(vm).doc.create_element(&name, Vec::new()))) }),
    ("createText", 1, |vm, a| { let t = text(vm, a, 0)?; vm.use_up(NODE + t.len())?; id(Some(page(vm).doc.create(NodeData::Text(t)))) }),
    ("createComment", 1, |vm, a| { let t = text(vm, a, 0)?; vm.use_up(NODE + t.len())?; id(Some(page(vm).doc.create(NodeData::Comment(t)))) }),
    ("fragment", 0, |vm, _| { vm.use_up(NODE)?; id(Some(page(vm).doc.create(NodeData::Document))) }),
    ("newDocument", 1, |vm, a| {
        let html = text(vm, a, 0)?;
        use_html(vm, &html)?;
        let p = page(vm);
        let new = p.doc.import(&parse_with(&html, true), Document::ROOT);
        p.live.as_mut().map(|l| l.documents.insert(new));
        p.mark_scripts(new);
        id(Some(new))
    }),
    ("setForeign", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); page(vm).live.as_mut().map(|l| l.foreign.insert(n)); Ok(NOTHING) }),
    ("isForeign", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(is_foreign(page(vm), n).into()) }),
    ("template", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(Some(page(vm).doc.template_content(n))) }),
    ("copy", 2, |vm, a| {
        let (n, deep) = (node!(vm, a, 0, Value::Num(-1.0)), truth(vm, a, 1));
        let doc = &page(vm).doc;
        let size = |n: NodeId| NODE + match &doc.node(n).data {
            NodeData::Text(t) | NodeData::Comment(t) => t.len(),
            NodeData::Element(e) => e.attrs.iter().map(|(k, v)| k.len() + v.len() + 48).sum(),
            _ => 0,
        };
        let size = if deep { doc.descendants(n).map(size).sum() } else { size(n) };
        vm.use_up(size)?;
        let p = page(vm);
        let foreign = is_foreign(p, n);
        let copy = p.doc.copy(n, deep);
        if let Some(live) = &mut p.live {
            if foreign && !matches!(p.doc.name(n), "svg" | "math") {
                live.foreign.insert(copy);
            }
            if live.started.contains(&n) {
                live.started.insert(copy);
            }
        }
        id(Some(copy))
    }),
    ("insert", 3, |vm, a| {
        let (to, n) = (node!(vm, a, 0, NOTHING), node!(vm, a, 1, NOTHING));
        let before = node(vm, a, 2);
        let doc = &mut page(vm).doc;
        match before.filter(|&b| doc.parent(b) == Some(to)) {
            Some(before) => doc.insert_before(to, n, before),
            None => doc.append(to, n),
        }
        Ok(NOTHING)
    }),
    ("detach", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); page(vm).doc.detach(n); Ok(NOTHING) }),
    ("clear", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let doc = &mut page(vm).doc;
        doc.children(n).to_vec().into_iter().rev().for_each(|c| doc.detach(c));
        Ok(NOTHING)
    }),
    ("parse", 3, |vm, a| {
        let (html, context, runs) = (text(vm, a, 0)?, text(vm, a, 1)?, truth(vm, a, 2));
        use_html(vm, &html)?;
        let p = page(vm);
        let all = parse_fragment(&mut p.doc, &html, &context);
        if !runs {
            all.iter().for_each(|&n| p.mark_scripts(n));
        }
        ids(vm, all)
    }),
    ("html", 1, |vm, a| { let n = node!(vm, a, 0, "".into()); Ok(page(vm).doc.inner_html(n).into()) }),
    ("outer", 1, |vm, a| { let n = node!(vm, a, 0, "".into()); Ok(page(vm).doc.to_html(n).into()) }),
    ("scripts", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); script::added(vm, n); Ok(NOTHING) }),
    // Whether custom elements stay what they are there: in templates and in other documents.
    ("inert", 1, |vm, a| {
        let n = node!(vm, a, 0, false.into());
        let p = page(vm);
        let other = p.live.as_ref().is_some_and(|l| l.documents.contains(&p.doc.root_of(n)));
        Ok((other || p.doc.is_inert(n)).into())
    }),
    ("custom", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let doc = &page(vm).doc;
        let all: Vec<_> = doc.everything(n).filter(|&c| doc.name(c).contains('-')).collect();
        ids(vm, all)
    }),
    ("write", 1, |vm, a| { let html = text(vm, a, 0)?; use_html(vm, &html)?; script::write(vm, &html); Ok(NOTHING) }),
    // Attributes
    ("attr", 2, |vm, a| {
        let (n, name) = (node!(vm, a, 0, Value::Null), text(vm, a, 1)?);
        Ok(page(vm).doc.attr(n, &name).map_or(Value::Null, Value::from))
    }),
    ("attrs", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let all = page(vm).doc.element(n).map_or(Vec::new(), |e| e.attrs.iter().flat_map(|(k, v)| [k.clone(), v.clone()]).collect());
        texts(vm, all)
    }),
    ("setAttr", 3, |vm, a| {
        let (n, name, value) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?, text(vm, a, 2)?);
        let old = page(vm).doc.attr(n, &name).map_or(0, str::len);
        use_more(vm, value.len(), old)?;
        let doc = &mut page(vm).doc;
        if doc.attr(n, &name) != Some(&value) {
            doc.set_attr(n, &name, &value);
        }
        Ok(NOTHING)
    }),
    ("removeAttr", 2, |vm, a| { let (n, name) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?); page(vm).doc.remove_attr(n, &name); Ok(NOTHING) }),
    // Finding things
    ("byId", 2, |vm, a| { let (n, name) = (node!(vm, a, 0, Value::Num(-1.0)), text(vm, a, 1)?); if name.is_empty() { return id(None) } id(page(vm).by_id(n, &name)) }),
    ("pop", 2, |vm, a| { let (n, open) = (node!(vm, a, 0, NOTHING), truth(vm, a, 1)); page(vm).doc.pop(n, open); Ok(NOTHING) }),
    ("popped", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).doc.is_popped(n).into()) }),
    ("define", 1, |vm, a| {
        let name = text(vm, a, 0)?;
        vm.use_up(name.len() + NODE)?;
        page(vm).doc.define(&name);
        Ok(NOTHING)
    }),
    ("byTag", 2, |vm, a| {
        let (n, name) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        let doc = &page(vm).doc;
        let all: Vec<_> = doc.descendants(n).filter(|&c| c != n && doc.element(c).is_some_and(|e| name == "*" || e.name == name)).collect();
        ids(vm, all)
    }),
    ("byClass", 2, |vm, a| {
        let (n, names) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        let names: Vec<&str> = names.split_ascii_whitespace().collect();
        let doc = &page(vm).doc;
        let fits = |e: &dust_html::Element| !names.is_empty() && names.iter().all(|c| e.has_class(c));
        let all: Vec<_> = doc.descendants(n).filter(|&c| c != n && doc.element(c).is_some_and(fits)).collect();
        ids(vm, all)
    }),
    ("query", 3, |vm, a| {
        let (n, selector, all) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?, truth(vm, a, 2));
        match page(vm).query(n, &selector, all) { Some(found) => ids(vm, found), None => Ok(Value::Null) }
    }),
    ("matches", 2, |vm, a| {
        let (n, selector) = (node!(vm, a, 0, false.into()), text(vm, a, 1)?);
        let p = page(vm);
        let Some(all) = p.selectors(&selector) else { return Ok(Value::Null) };
        let matcher = Matcher::new(&p.doc, &p.hovered).within(n);
        Ok(all.iter().any(|s| s.pseudo.is_none() && matcher.matches(s, n)).into())
    }),
    ("closest", 2, |vm, a| {
        let (n, selector) = (node!(vm, a, 0, Value::Num(-1.0)), text(vm, a, 1)?);
        let p = page(vm);
        let Some(all) = p.selectors(&selector) else { return Ok(Value::Null) };
        let matcher = Matcher::new(&p.doc, &p.hovered).within(n);
        id(std::iter::once(n).chain(p.doc.ancestors(n)).find(|&n| p.doc.element(n).is_some() && all.iter().any(|s| s.pseudo.is_none() && matcher.matches(s, n))))
    }),
    ("hit", 2, |vm, a| {
        let at = (number(vm, a, 0)? as f32, number(vm, a, 1)? as f32);
        let p = page(vm);
        p.update_own();
        let hit = p.list.hit(at.0, at.1, p.scroll).and_then(|h| h.node);
        id(hit.and_then(|n| p.doc.shown_ancestors(n).find(|&n| p.doc.element(n).is_some())).or(p.doc.html()))
    }),
    // Places and looks
    ("rect", 1, |vm, a| {
        let n = node!(vm, a, 0, Value::Null);
        let p = page(vm);
        p.update_own();
        match p.place(n) { Some(r) => numbers(vm, &[r.x, r.y, r.width, r.height]), None => Ok(Value::Null) }
    }),
    ("box", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let p = page(vm);
        p.update_own();
        let m = p.measures(n);
        numbers(vm, &m)
    }),
    // Which look of the page this is. Unless it is to be worked out, there is none while things change.
    ("looks", 1, |vm, a| {
        let now = truth(vm, a, 0);
        let p = page(vm);
        if now {
            p.update_own();
        }
        let looks = p.live.as_ref().map_or(0, |l| l.looks);
        Ok(Value::Num(if p.is_own_stale() { -2.0 } else { looks as f64 }))
    }),
    ("view", 0, |vm, _| {
        let p = page(vm);
        let all = [p.window.0, p.window.1, p.scale, p.scroll.0, p.scroll.1];
        numbers(vm, &all)
    }),
    ("screen", 0, |vm, _| { let p = page(vm); let s = p.live.as_ref().and_then(|l| l.screen).unwrap_or(p.window); numbers(vm, &[s.0, s.1]) }),
    ("scroll", 3, |vm, a| {
        let to = (number(vm, a, 1)? as f32, number(vm, a, 2)? as f32);
        let n = node(vm, a, 0);
        let p = page(vm);
        p.update_own();
        match n.filter(|&n| Some(n) != p.doc.html()) {
            Some(n) => drop(p.scroll_element(n, to)),
            None => drop(p.scroll_to(to)),
        }
        Ok(NOTHING)
    }),
    ("animate", 12, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let id = number(vm, a, 1)? as u64;
        let css = if let Value::Str(_) = a.get(vm, 2) { Some(text(vm, a, 2)?) } else { None };
        let (duration, delay, count) = (number(vm, a, 3)?, number(vm, a, 4)?, number(vm, a, 5)?);
        let (direction, fill, timing) = (text(vm, a, 6)?, text(vm, a, 7)?, text(vm, a, 8)?);
        let (current, held) = (number(vm, a, 9)?, matches!(a.get(vm, 10), Value::Bool(true)));
        let spec = Spec {
            duration: duration.max(0.0) as f32,
            delay: delay as f32,
            timing: Timing::LINEAR,
            count: count.max(0.0) as f32,
            direction: (direction.ends_with("reverse"), direction.starts_with("alternate")),
            fill: (matches!(fill.as_str(), "both" | "backwards"), matches!(fill.as_str(), "both" | "forwards")),
        };
        page(vm).begin_animation(n, id, css.as_deref(), spec, &timing, current, held);
        Ok(NOTHING)
    }),
    ("animateNot", 2, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let id = number(vm, a, 1)? as u64;
        page(vm).end_animation(n, id);
        Ok(NOTHING)
    }),
    // Name and time left, one after the other.
    ("goingOn", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let p = page(vm);
        p.update_styles();
        let all: Vec<String> = p.motion.going_on(n).into_iter().map(|(name, left)| format!("{name} {left}")).collect();
        Ok(all.join("\n").into())
    }),
    ("scrollIntoView", 2, |vm, a| {
        let (n, how) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        let p = page(vm);
        p.update_own();
        let (Some(r), height) = (p.place(n), p.viewport().1) else { return Ok(NOTHING) };
        let by = match how.as_str() {
            "center" => r.y - (height - r.height) / 2.0,
            "end" => r.bottom() - height,
            "nearest" if r.y >= 0.0 && r.bottom() <= height => 0.0,
            "nearest" if r.y > 0.0 => r.bottom() - height,
            _ => r.y,
        };
        let (x, y) = p.scroll;
        p.scroll_to((x, y + by));
        Ok(NOTHING)
    }),
    ("moved", 0, |vm, _| { let all = page(vm).live.as_mut().map(|l| std::mem::take(&mut l.moved)).unwrap_or_default(); ids(vm, all) }),
    ("computed", 3, |vm, a| {
        let (n, pseudo, name) = (node!(vm, a, 0, "".into()), text(vm, a, 1)?, text(vm, a, 2)?);
        Ok(page(vm).computed_style(n, &pseudo, &name).into())
    }),
    ("supports", 2, |vm, a| { let (n, v) = (text(vm, a, 0)?, text(vm, a, 1)?); Ok(supports(&n, &v).into()) }),
    ("supportsText", 1, |vm, a| { let t = text(vm, a, 0)?; Ok(supports_condition(&t).into()) }),
    ("media", 1, |vm, a| {
        let q = text(vm, a, 0)?;
        let p = page(vm);
        Ok(p.environment().matches(&tokenize(&q)).into())
    }),
    // Shadow trees
    ("hasShadows", 0, |vm, _| Ok(page(vm).doc.has_shadows().into())),
    ("attachShadow", 2, |vm, a| {
        let (n, closed) = (node!(vm, a, 0, Value::Num(-1.0)), truth(vm, a, 1));
        vm.use_up(NODE)?;
        id(page(vm).doc.attach_shadow(n, closed))
    }),
    ("declare", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); page(vm).doc.attach_declared(n); Ok(NOTHING) }),
    ("shadow", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(page(vm).doc.shadow_root(n)) }),
    ("host", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(page(vm).doc.host_of(n)) }),
    ("isClosed", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).doc.is_closed(n).into()) }),
    ("root", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(Some(page(vm).doc.root_of(n))) }),
    // Whether it is around the other one, also from outside of its shadow tree.
    ("holds", 2, |vm, a| {
        let (n, other) = (node!(vm, a, 0, false.into()), node!(vm, a, 1, false.into()));
        Ok(page(vm).doc.composed_ancestors(other).any(|p| p == n).into())
    }),
    // What an event goes to next.
    ("around", 1, |vm, a| {
        let n = node!(vm, a, 0, Value::Num(-1.0));
        let doc = &mut page(vm).doc;
        doc.fill_slots();
        id(doc.slot_of(n).or_else(|| doc.parent(n)).or_else(|| doc.host_of(n)))
    }),
    ("slotOf", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); let doc = &mut page(vm).doc; doc.fill_slots(); id(doc.slot_of(n)) }),
    ("given", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); let doc = &mut page(vm).doc; doc.fill_slots(); let all = doc.given_to(n).to_vec(); ids(vm, all) }),
    ("changedSlots", 0, |vm, _| { let all = page(vm).doc.take_changed_slots(); ids(vm, all) }),
    ("byHand", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); page(vm).doc.fill_by_hand(n); Ok(NOTHING) }),
    ("isByHand", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).doc.is_by_hand(n).into()) }),
    ("assign", 2, |vm, a| {
        let (n, all) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        vm.use_up(all.len() * 4)?;
        let doc = &mut page(vm).doc;
        let all = all.split(',').filter_map(|n| n.parse().ok()).filter(|&n| n < doc.len()).map(NodeId).collect();
        doc.assign(n, all);
        Ok(NOTHING)
    }),
    // Custom elements about themselves: a field, its values by name, whether they are wrong, states.
    ("internals", 5, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let (field, invalid) = (truth(vm, a, 1), truth(vm, a, 3));
        let (values, states) = (text(vm, a, 2)?, text(vm, a, 4)?);
        vm.use_up(NODE + values.len() * 2 + states.len() * 2)?;
        let list = |t: &str| t.split_terminator('\0').map(str::to_string).collect::<Vec<_>>();
        let entries = list(&values).chunks_exact(2).map(|p| (p[0].strip_prefix('=').map(str::to_string), p[1].clone())).collect();
        *page(vm).doc.internals(n) = dust_html::Internals { field, entries, invalid, states: list(&states) };
        Ok(NOTHING)
    }),
    // Style sheets
    ("adopt", 2, |vm, a| {
        let (n, all) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        vm.use_up(all.len() * 2)?;
        let p = page(vm);
        p.adopted.insert(n, all.split(',').filter_map(|n| n.parse().ok()).collect());
        p.seen = None;
        Ok(NOTHING)
    }),
    ("madeText", 2, |vm, a| {
        let (number, css) = (number(vm, a, 0)? as u32, text(vm, a, 1)?);
        vm.use_up(css.len() * 10)?;
        let p = page(vm);
        let known = p.made_sheets.get(&number).copied();
        let Some(i) = known.or_else(|| p.add_sheet(Vec::new(), 0)) else { return Ok(NOTHING) };
        p.made_sheets.insert(number, i);
        let base = p.base.clone();
        // `@import` is not allowed in these.
        let mut sheet = parse_stylesheet(&css, &|t| Page::address(&base, t));
        sheet.imports.clear();
        p.put_sheet(i, "", sheet, &base);
        Ok(NOTHING)
    }),
    ("madeMore", 2, |vm, a| {
        let (number, css) = (number(vm, a, 0)? as u32, text(vm, a, 1)?);
        vm.use_up(css.len() * 10)?;
        let p = page(vm);
        if let Some(&i) = p.made_sheets.get(&number) {
            p.more_rules(i, &css);
        }
        Ok(NOTHING)
    }),
    ("sheetReady", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); let p = page(vm); p.sync(); Ok(p.sheet_of(n).is_some_and(|i| p.sheets[i].css.is_some()).into()) }),
    ("sheetSource", 1, |vm, a| {
        let n = node!(vm, a, 0, "".into());
        let p = page(vm);
        p.sync();
        let Some(i) = p.sheet_of(n) else { return Ok("".into()) };
        let (own, source) = (p.sheets[i].own, p.sheets[i].text.clone());
        if !own {
            return Err(vm.type_error("Failed to read the 'cssRules' property: the style sheet belongs to another site"));
        }
        Ok((&*source).into())
    }),
    ("sheetText", 2, |vm, a| {
        let (n, css) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        let p = page(vm);
        p.sync();
        if let Some(i) = p.sheet_of(n) {
            let base = p.base.clone();
            p.sheets[i].imports.clear();
            p.fill_sheet(i, &css, &base);
        }
        Ok(NOTHING)
    }),
    ("sheetMore", 2, |vm, a| {
        let (n, css) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        // Rules take much more room than their text.
        vm.use_up(css.len() * 10)?;
        let p = page(vm);
        p.sync();
        if let Some(i) = p.sheet_of(n) {
            p.more_rules(i, &css);
        }
        Ok(NOTHING)
    }),
    // Images
    ("loadImage", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); page(vm).find_image(n); Ok(NOTHING) }),
    ("image", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let p = page(vm);
        p.find_image(n);
        let source = p.sources.get(&n).cloned();
        let size = source.as_ref().and_then(|s| p.image_size(s)).map_or((0.0, 0.0), |s| (s.width as f64, s.height as f64));
        let loading = source.as_ref().is_some_and(|s| matches!(p.images.get(s), Some(Picture::Loading)));
        Ok(vm.array(vec![(!loading).into(), size.0.round().into(), size.1.round().into(), source.map_or("".into(), |s| s.strip_prefix(super::OPEN).unwrap_or(&s).into())]).into())
    }),
    // Fields and the focus
    ("value", 1, |vm, a| { let n = node!(vm, a, 0, "".into()); Ok(page(vm).doc.value(n).into()) }),
    ("setValue", 2, |vm, a| { let (n, v) = (node!(vm, a, 0, NOTHING), text(vm, a, 1)?); let old = page(vm).doc.value(n).len(); use_more(vm, v.len(), old)?; page(vm).set_value(n, &v); Ok(NOTHING) }),
    ("checked", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).doc.is_checked(n).into()) }),
    ("setChecked", 2, |vm, a| { let (n, on) = (node!(vm, a, 0, NOTHING), truth(vm, a, 1)); let p = page(vm); p.doc.set_checked(n, on); p.field_set(); Ok(NOTHING) }),
    ("group", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); let all = page(vm).doc.radio_group(n); ids(vm, all) }),
    ("options", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); let all = page(vm).doc.options(n); ids(vm, all) }),
    ("selected", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); let all = page(vm).doc.selected_options(n); ids(vm, all) }),
    ("disabled", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).doc.is_disabled(n).into()) }),
    ("focusable", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).doc.is_focusable(n).into()) }),
    ("formOf", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(page(vm).doc.form_of(n)) }),
    ("controls", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let doc = &page(vm).doc;
        let all: Vec<_> = doc.controls(n).into_iter().filter(|&c| doc.attr(c, "type").is_none_or(|t| !t.eq_ignore_ascii_case("image"))).collect();
        ids(vm, all)
    }),
    ("labels", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let doc = &page(vm).doc;
        let all: Vec<_> = doc.descendants(doc.root_of(n)).filter(|&l| doc.name(l) == "label" && doc.labelled(l) == Some(n)).collect();
        ids(vm, all)
    }),
    ("labelled", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(page(vm).doc.labelled(n)) }),
    ("valid", 1, |vm, a| { let n = node!(vm, a, 0, true.into()); Ok(page(vm).doc.is_valid(n).into()) }),
    ("invalid", 2, |vm, a| { let form = node!(vm, a, 0, Value::Num(-1.0)); let by = node(vm, a, 1); id(page(vm).doc.first_invalid(form, by)) }),
    ("reset", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); page(vm).reset_form(n); Ok(NOTHING) }),
    ("entries", 2, |vm, a| {
        let form = node!(vm, a, 0, NOTHING);
        let by = node(vm, a, 1);
        // Three for each: for a file, the third says which.
        let doc = &page(vm).doc;
        let (entries, files) = doc.entries(form, by);
        let mut all = Vec::new();
        for i in 0..=entries.len() {
            for f in files.iter().filter(|f| f.at == i) {
                all.extend([f.name.clone(), String::new(), f.file.as_ref().map_or("none".into(), |f| f.id.to_string())]);
            }
            all.extend(entries.get(i).into_iter().flat_map(|(k, v)| [k.clone(), v.clone(), String::new()]));
        }
        texts(vm, all)
    }),
    ("send", 2, |vm, a| {
        let form = node!(vm, a, 0, NOTHING);
        let by = node(vm, a, 1);
        let p = page(vm);
        let action = p.send(form, by);
        p.ask(Ask::Act(action, false));
        Ok(NOTHING)
    }),
    ("refuse", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); let p = page(vm); p.focus(Some(n), true); p.ask(Ask::Act(Action::Refused, false)); Ok(NOTHING) }),
    ("target", 1, |vm, a| { let n = node!(vm, a, 0, Value::Num(-1.0)); id(page(vm).target_of(n)) }),
    ("activate", 2, |vm, a| {
        let (n, elsewhere) = (node!(vm, a, 0, NOTHING), truth(vm, a, 1));
        let p = page(vm);
        let action = p.activate(n);
        p.ask(Ask::Act(action, elsewhere));
        Ok(NOTHING)
    }),
    ("focus", 0, |vm, _| id(page(vm).doc.focus())),
    ("setFocus", 1, |vm, a| { let n = node(vm, a, 0); page(vm).focus(n, false); Ok(NOTHING) }),
    ("selection", 1, |vm, a| {
        let n = node!(vm, a, 0, NOTHING);
        let p = page(vm);
        let value = p.doc.value(n);
        let (from, to) = p.edit_range(n).unwrap_or((value.len(), value.len()));
        numbers(vm, &[units(&value, from) as f32, units(&value, to) as f32])
    }),
    ("select", 3, |vm, a| {
        let (n, from, to) = (node!(vm, a, 0, NOTHING), number(vm, a, 1)?, number(vm, a, 2)?);
        let p = page(vm);
        let value = p.doc.value(n);
        let (from, to) = (bytes(&value, from.max(0.0) as usize), bytes(&value, to.max(0.0) as usize));
        p.set_edit_range(n, from.min(to), to);
        Ok(NOTHING)
    }),
    ("selectNode", 1, |vm, a| {
        let n = node(vm, a, 0);
        let p = page(vm);
        p.update_own();
        p.select_node(n);
        Ok(NOTHING)
    }),
    ("selectedText", 0, |vm, _| Ok(page(vm).selected_text().into())),
    ("copyText", 1, |vm, a| { let t = text(vm, a, 0)?; vm.use_up(t.len())?; page(vm).ask(Ask::Copy(t)); Ok(NOTHING) }),
    // Loading scripts
    ("current", 0, |vm, _| id(page(vm).live.as_ref().and_then(|l| l.current))),
    ("isOrdered", 1, |vm, a| { let n = node!(vm, a, 0, false.into()); Ok(page(vm).live.as_ref().is_some_and(|l| l.ordered_nodes.contains(&n) || l.parsed.contains(&n)).into()) }),
    ("setOrdered", 1, |vm, a| { let n = node!(vm, a, 0, NOTHING); page(vm).live.as_mut().map(|l| l.ordered_nodes.insert(n)); Ok(NOTHING) }),
    ("queue", 1, |vm, a| { let f = a.get(vm, 0); vm.queue(f); Ok(NOTHING) }),
    ("describe", 1, |vm, a| {
        let e = a.get(vm, 0);
        let head = vm.error_text(&e);
        let stack = match e.as_obj() { Some(o) => vm.get_named(o, "stack").ok(), None => None };
        let stack = match stack { Some(Value::Str(s)) => s.to_string(), _ => String::new() };
        let place = stack.lines().map(str::trim).find_map(|l| l.strip_prefix("at ")).map(|l| l.rsplit_once(" (").map_or(l, |(_, p)| p.trim_end_matches(')')).to_string()).unwrap_or_default();
        let (file, line) = place.rsplit_once(':').and_then(|(f, l)| Some((f.to_string(), l.parse::<f64>().ok()?))).unwrap_or_default();
        let all = if stack.starts_with(&head) { stack } else { format!("{head}{}", if stack.is_empty() { String::new() } else { format!("\n{stack}") }) };
        Ok(vm.array(vec![all.into(), file.into(), line.into()]).into())
    }),
    ("log", 2, |vm, a| { let (level, t) = (text(vm, a, 0)?, text(vm, a, 1)?); page(vm).log(&level, t); Ok(NOTHING) }),
    // Time
    ("now", 0, |vm, _| Ok(Value::Num(page(vm).live.as_ref().map_or(0.0, |l| (l.started_at.elapsed().as_secs_f64() * 10_000.0).round() / 10.0)))),
    ("origin", 0, |vm, _| Ok(Value::Num(page(vm).live.as_ref().map_or(0.0, |l| l.origin)))),
    ("wake", 1, |vm, a| { let ms = number(vm, a, 0)?.clamp(0.0, 1e9); page(vm).wake(Duration::from_micros((ms * 1000.0) as u64)); Ok(NOTHING) }),
    // Addresses
    ("address", 0, |vm, _| { let p = page(vm); Ok(p.alias.map_or_else(|| p.url.to_string(), str::to_string).into()) }),
    ("base", 0, |vm, _| Ok(page(vm).base.to_string().into())),
    ("url", 2, |vm, a| {
        let t = text(vm, a, 0)?;
        let base = match a.get(vm, 1) { Value::Null | Value::Undefined => None, v => Some(vm.to_text(&v)?) };
        let url = match &base { None => Url::parse(&t), Some(b) => Url::parse(b).and_then(|b| b.join(&t)) };
        match url { Some(u) => texts(vm, parts(&u)), None => Ok(Value::Null) }
    }),
    ("setUrl", 3, |vm, a| {
        let (href, part, value) = (text(vm, a, 0)?, text(vm, a, 1)?, text(vm, a, 2)?);
        maybe(Url::parse(&href).and_then(|u| with_part(&u, &part, &value)).map(|u| u.to_string()))
    }),
    ("go", 2, |vm, a| {
        let (url, replace) = (text(vm, a, 0)?, truth(vm, a, 1));
        let p = page(vm);
        if let Some(url) = Url::parse(&url).filter(|u| may_load(&p.url, u)) {
            p.ask(Ask::Go { url, replace });
        }
        Ok(NOTHING)
    }),
    ("open", 1, |vm, a| { let url = text(vm, a, 0)?; let p = page(vm); if let Some(url) = Url::parse(&url).filter(|u| may_load(&p.url, u)) { p.ask(Ask::Open(url)); } Ok(NOTHING) }),
    ("reload", 0, |vm, _| { page(vm).ask(Ask::Reload); Ok(NOTHING) }),
    ("travel", 1, |vm, a| { let by = number(vm, a, 0)? as i32; page(vm).ask(Ask::Travel(by)); Ok(NOTHING) }),
    ("historyLength", 0, |vm, _| Ok(Value::Num(page(vm).live.as_ref().map_or(1, |l| l.history).max(1) as f64))),
    ("pushState", 3, |vm, a| {
        let (url, state, replace) = (a.get(vm, 0), text(vm, a, 1)?, truth(vm, a, 2));
        if state.len() > script::MAX_STATE {
            return Err(vm.range_error("The state object is too large"));
        }
        let url = if let Value::Str(s) = url { Url::parse(&s.to_string()) } else { None };
        let p = page(vm);
        let url = url.filter(|u| u.origin() == p.url.origin() && u.scheme == p.url.scheme).unwrap_or_else(|| p.url.clone());
        p.move_url(url.clone());
        p.ask(Ask::Push { url, state: state.into(), replace });
        Ok(NOTHING)
    }),
    ("referrer", 0, |vm, _| Ok(page(vm).live.as_ref().map_or(String::new(), |l| l.referrer.clone()).into())),
    ("cookies", 0, |vm, _| { let p = page(vm); Ok(if p.limits().origin { script_cookies(&p.url, p.outermost()) } else { String::new() }.into()) }),
    ("setCookie", 1, |vm, a| { let t = text(vm, a, 0)?; let p = page(vm); if p.limits().origin { set_script_cookie(&p.url, p.outermost(), &t); } Ok(NOTHING) }),
    // The network
    ("request", 5, |vm, a| {
        let n = number(vm, a, 0)? as u64;
        let made = request(vm, a, 1)?;
        let fresh = matches!(a.get(vm, 5), Value::Bool(true));
        let p = page(vm);
        match made {
            Ok(mut request) => {
                request.fresh = fresh;
                p.live.as_mut().map(|l| l.requests.insert(n, request.cancel.clone()));
                p.wanted.push(Wanted::Answer(n, Box::new(request)));
            }
            Err(why) => {
                p.live.as_mut().map(|l| l.refused.push((n, why)));
                p.wake(Duration::ZERO);
            }
        }
        Ok(NOTHING)
    }),
    ("requestNow", 4, |vm, a| {
        let started = Instant::now();
        let answer = match request(vm, a, 0)? {
            Ok(request) => dust_net::fetch(&request).map_err(|e| e.to_string()),
            Err(why) => Err(why),
        };
        vm.extend(started.elapsed());
        let all = script::answer_values(vm, &answer);
        Ok(vm.array(all).into())
    }),
    ("abort", 1, |vm, a| {
        let n = number(vm, a, 0)? as u64;
        if let Some(cancel) = page(vm).live.as_mut().and_then(|l| l.requests.remove(&n)) {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Ok(NOTHING)
    }),
    // Bytes
    ("encode", 1, |vm, a| { let t = text(vm, a, 0)?; Ok(vm.bytes_array(t.into_bytes()).into()) }),
    ("decode", 2, |vm, a| {
        let (data, label) = (a.get(vm, 0), text(vm, a, 1)?);
        let Some(bytes) = vm.bytes_of(&data) else { return Err(vm.type_error("The value is not of type 'BufferSource'.")) };
        Ok(decode_text(bytes, &format!("text/plain; charset={label}")).into())
    }),
    ("bytes", 1, |vm, a| {
        let data = a.get(vm, 0);
        match vm.bytes_of(&data).map(<[u8]>::to_vec) { Some(b) => Ok(vm.bytes_array(b).into()), None => Err(vm.type_error("The value is not of type 'BufferSource'.")) }
    }),
    ("dataUrl", 2, |vm, a| {
        let (kind, data) = (text(vm, a, 0)?, a.get(vm, 1));
        let data = vm.bytes_of(&data).map(Page::base64).unwrap_or_default();
        Ok(format!("data:{};base64,{data}", if kind.is_empty() { "application/octet-stream" } else { &kind }).into())
    }),
    ("random", 1, |vm, a| {
        let n = number(vm, a, 0)?;
        if n > 65536.0 {
            return Err(vm.range_error("The requested length exceeds 65536"));
        }
        let mut bytes = vec![0; n as usize];
        crate::system::random(&mut bytes);
        Ok(vm.bytes_array(bytes).into())
    }),
    // Keeping things
    ("storeKeys", 1, |vm, a| { let kind = text(vm, a, 0)?; let all = page(vm).store(&kind, |s| s.iter().map(|(k, _)| k.clone()).collect()); texts(vm, all) }),
    ("storeGet", 2, |vm, a| { let (kind, key) = (text(vm, a, 0)?, text(vm, a, 1)?); maybe(page(vm).store(&kind, |s| s.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone()))) }),
    ("storeSet", 3, |vm, a| {
        let (kind, key, value) = (text(vm, a, 0)?, text(vm, a, 1)?, text(vm, a, 2)?);
        let page = page(vm);
        let fits = page.store(&kind, |s| {
            let used: usize = s.iter().filter(|(k, _)| *k != key).map(|(k, v)| k.len() + v.len()).sum();
            if used + key.len() + value.len() > script::MAX_STORE {
                return false;
            }
            match s.iter_mut().find(|(k, _)| *k == key) { Some((_, old)) => *old = value, None => s.push((key, value)) }
            true
        });
        page.stored(&kind);
        Ok(fits.into())
    }),
    ("storeRemove", 2, |vm, a| { let (kind, key) = (text(vm, a, 0)?, text(vm, a, 1)?); page(vm).store(&kind, |s| s.retain(|(k, _)| *k != key)); page(vm).stored(&kind); Ok(NOTHING) }),
    // The browser
    ("agent", 0, |_, _| Ok("Mozilla/5.0 (Windows NT 10.0; Win64; x64) DustView/0.1".into())),
    ("language", 0, |vm, _| Ok(vm.env.language.as_str().into())),
    ("ask", 2, |vm, a| {
        let (kind, t) = (text(vm, a, 0)?, text(vm, a, 1)?);
        let Some(dialog) = page(vm).may_ask() else { return Ok(false.into()) };
        let started = Instant::now();
        let answer = dialog(kind == "confirm", &t);
        vm.extend(started.elapsed());
        Ok(answer.into())
    }),
];

impl Page {
    /// Brings only the styles up to date.
    pub(super) fn update_styles(&mut self) {
        self.sync();
        if std::mem::take(&mut self.restyle) && self.compute_styles() {
            self.stale = Stale::Layout;
        }
    }

    fn select_node(&mut self, n: Option<NodeId>) {
        self.selection = None;
        self.stale = self.stale.max(Stale::Drawing);
        let Some(n) = n else { return };
        if self.doc.control(n).is_some_and(Control::is_text) {
            return;
        }
        let inside = |t: &dust_render::TextItem| t.node.is_some_and(|t| self.doc.shown_ancestors(t).any(|p| p == n));
        let places: Vec<_> = self.list.texts.iter().filter(|t| !t.field && inside(t)).filter_map(|t| Some((t.order, t.start, t.start + t.text.len(), t.node?))).collect();
        let first = places.iter().min_by_key(|p| (p.0, p.1)).map(|p| (p.3, p.1));
        let last = places.iter().max_by_key(|p| (p.0, p.2)).map(|p| (p.3, p.2));
        self.selection = first.zip(last);
    }
}
