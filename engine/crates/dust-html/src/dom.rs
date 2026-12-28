//! The DOM: nodes in one vector, pointing at each other by index.

/// Names a node in its [`Document`]. While parsing, ids are given out in document order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(pub usize);

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// The tag name in lower case.
    pub name: String,
    pub attrs: Vec<(String, String)>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes().any(|c| c == class)
    }

    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.attr("class").unwrap_or("").split_ascii_whitespace()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NodeData {
    Document,
    Doctype(String),
    Element(Element),
    Text(String),
    Comment(String),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub data: NodeData,
}

/// Something that can make other rules of a stylesheet apply to an element or those near it.
#[derive(Clone, Debug, PartialEq)]
pub enum Touch {
    /// An attribute, and what it was if that is a class or an id.
    Attr(NodeId, Box<str>, Option<Box<str>>),
    /// Other children than before.
    Children(NodeId),
    /// It is in another place than before.
    Moved(NodeId),
    /// The element could be anything now.
    Other(NodeId),
    /// It is known what elements of this name are.
    Defined(Box<str>),
}

/// What was touched, in order. Whoever reads it remembers how far they got.
#[derive(Clone, Debug)]
struct Touches {
    /// Tells documents apart.
    document: u64,
    first: u64,
    list: std::collections::VecDeque<Touch>,
}

/// When more than that has changed, all of it may have.
const MAX_TOUCHES: usize = 4096;

impl Default for Touches {
    fn default() -> Self {
        static DOCUMENTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self { document: DOCUMENTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed), first: 0, list: Default::default() }
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    nodes: Vec<Node>,
    touches: Touches,
    /// What someone did to the fields.
    pub(crate) changes: crate::form::Changes,
    pub(crate) focus: Option<NodeId>,
    pub(crate) focus_shows: bool,
    /// What is in the `<template>` elements, each in a document of its own that is not shown.
    pub(crate) templates: std::collections::HashMap<NodeId, NodeId>,
    /// The roots of those documents.
    pub(crate) inert: std::collections::HashSet<NodeId>,
    pub(crate) internals: std::collections::HashMap<NodeId, crate::form::Internals>,
    pub(crate) shadows: crate::shadow::Shadows,
    /// The names of custom elements that scripts have defined.
    defined: std::collections::HashSet<String>,
    /// The elements with `popover` that are shown.
    popped: std::collections::HashSet<NodeId>,
    /// Whether scripts run in it. Then what is in a `<noscript>` is not shown.
    pub scripting: bool,
    version: u64,
    content: u64,
    shape: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub const ROOT: NodeId = NodeId(0);

    pub fn new() -> Self {
        Self { nodes: vec![Node { parent: None, children: Vec::new(), data: NodeData::Document }], touches: Default::default(), changes: Default::default(), focus: None, focus_shows: false, templates: Default::default(), inert: Default::default(), internals: Default::default(), shadows: Default::default(), defined: Default::default(), popped: Default::default(), scripting: false, version: 0, content: 0, shape: 0 }
    }

    /// A script has said what elements of this name do.
    pub fn define(&mut self, name: &str) {
        self.defined.insert(name.into());
        self.touch(Touch::Defined(name.into()));
        self.changed();
    }

    /// Shows or hides an element with `popover`.
    pub fn pop(&mut self, id: NodeId, open: bool) {
        if if open { self.popped.insert(id) } else { self.popped.remove(&id) } {
            self.touch(Touch::Other(id));
            self.changed();
        }
    }

    pub fn is_popped(&self, id: NodeId) -> bool {
        self.popped.contains(&id)
    }

    /// Whether it is known what an element is: all are, but those with a name of their own.
    pub fn is_defined(&self, id: NodeId) -> bool {
        self.element(id).is_some_and(|e| !e.name.contains('-') || self.defined.contains(&e.name))
    }

    /// How many nodes were ever made; every id is below this.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.len() == 1
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0]
    }

    /// Another number whenever anything has changed.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Another number whenever something has changed that counts for more than the styles. What
    /// is not noticed here can only make a difference by way of a stylesheet.
    pub fn content(&self) -> u64 {
        self.content
    }

    pub(crate) fn touch(&mut self, touch: Touch) {
        if self.touches.list.len() >= MAX_TOUCHES {
            self.touches.list.pop_front();
            self.touches.first += 1;
        }
        self.touches.list.push_back(touch);
    }

    /// What was touched since `seen`, which is what this gave the last time. None if that is
    /// too long ago, or was another document.
    pub fn touched_since(&self, seen: &mut (u64, u64)) -> Option<impl Iterator<Item = &Touch>> {
        let t = &self.touches;
        let (document, from) = std::mem::replace(seen, (t.document, t.first + t.list.len() as u64));
        (document == t.document && from >= t.first).then(|| t.list.iter().skip((from - t.first) as usize))
    }

    pub(crate) fn changed(&mut self) {
        self.version += 1;
        self.content += 1;
    }

    fn changed_attr(&mut self, id: NodeId, name: &str) {
        self.version += 1;
        let old = matches!(name, "class" | "id").then(|| self.attr(id, name).unwrap_or("").into());
        self.touch(Touch::Attr(id, name.into(), old));
        if name == "slot" || name == "name" && self.name(id) == "slot" {
            self.slots_stale();
        }
        let for_styles = matches!(name, "class" | "style" | "role" | "title") || name.starts_with("aria-") || name.starts_with("data-");
        // Drawings are made from more than styles.
        if !for_styles || self.name(id) == "svg" || self.ancestors(id).any(|n| self.name(n) == "svg") {
            self.content += 1;
        }
    }

    /// Another number whenever nodes were added, moved or removed.
    pub fn shape(&self) -> u64 {
        self.shape
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        self.changed();
        if self.element(id).is_some() {
            self.touch(Touch::Other(id));
        }
        &mut self.nodes[id.0]
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id.0].children
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id.0].parent
    }

    pub fn element(&self, id: NodeId) -> Option<&Element> {
        match &self.nodes[id.0].data {
            NodeData::Element(e) => Some(e),
            _ => None,
        }
    }

    /// The tag name, or "" for anything but an element.
    pub fn name(&self, id: NodeId) -> &str {
        self.element(id).map_or("", |e| &e.name)
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        self.element(id)?.attr(name)
    }

    pub fn text(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id.0].data {
            NodeData::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Makes a node that is not in the tree yet.
    pub fn create(&mut self, data: NodeData) -> NodeId {
        self.nodes.push(Node { parent: None, children: Vec::new(), data });
        NodeId(self.nodes.len() - 1)
    }

    pub fn create_element(&mut self, name: &str, attrs: Vec<(String, String)>) -> NodeId {
        self.create(NodeData::Element(Element { name: name.to_string(), attrs }))
    }

    pub fn append(&mut self, parent: NodeId, child: NodeId) {
        self.detach(child);
        self.reshaped();
        self.nodes[child.0].parent = Some(parent);
        self.nodes[parent.0].children.push(child);
        self.placed(parent, child);
    }

    fn placed(&mut self, parent: NodeId, child: NodeId) {
        self.touch(Touch::Children(parent));
        self.touch(Touch::Moved(child));
    }

    /// Puts `child` right before `before`, which has to be a child of `parent`; else at the end.
    pub fn insert_before(&mut self, parent: NodeId, child: NodeId, before: NodeId) {
        self.detach(child);
        self.reshaped();
        self.nodes[child.0].parent = Some(parent);
        let list = &mut self.nodes[parent.0].children;
        let at = list.iter().rposition(|&c| c == before).unwrap_or(list.len());
        list.insert(at, child);
        self.placed(parent, child);
    }

    pub fn detach(&mut self, id: NodeId) {
        self.leave_slots(id);
        if let Some(parent) = self.nodes[id.0].parent.take() {
            self.reshaped();
            self.touch(Touch::Children(parent));
            self.nodes[parent.0].children.retain(|&c| c != id);
        }
    }

    pub(crate) fn reshaped(&mut self) {
        self.changed();
        self.slots_stale();
        self.shape += 1;
    }

    pub fn set_attr(&mut self, id: NodeId, name: &str, value: &str) {
        if self.attr(id, name) == Some(value) {
            return;
        }
        self.changed_attr(id, name);
        if let NodeData::Element(e) = &mut self.nodes[id.0].data {
            match e.attrs.iter_mut().find(|(n, _)| n == name) {
                Some((_, old)) => *old = value.to_string(),
                None => e.attrs.push((name.to_string(), value.to_string())),
            }
        }
    }

    pub fn remove_attr(&mut self, id: NodeId, name: &str) {
        if self.attr(id, name).is_none() {
            return;
        }
        self.changed_attr(id, name);
        if let NodeData::Element(e) = &mut self.nodes[id.0].data {
            e.attrs.retain(|(n, _)| n != name);
        }
    }

    /// The document that the content of a `<template>` is in.
    pub fn template_content(&mut self, template: NodeId) -> NodeId {
        if let Some(&content) = self.templates.get(&template) {
            return content;
        }
        let content = self.create(NodeData::Document);
        for child in std::mem::take(&mut self.nodes[template.0].children) {
            self.nodes[child.0].parent = Some(content);
            self.nodes[content.0].children.push(child);
        }
        self.templates.insert(template, content);
        self.inert.insert(content);
        content
    }

    /// Whether it is in a `<template>`, where nothing comes to life.
    pub fn is_inert(&self, id: NodeId) -> bool {
        let mut root = self.root_of(id);
        while let Some(host) = self.host_of(root) {
            root = self.root_of(host);
        }
        self.inert.contains(&root)
    }

    /// Moves the content of all `<template>` elements to where it does nothing.
    pub(crate) fn split_templates(&mut self, root: NodeId) {
        // Those inside others are found after the ones around them.
        let mut waiting = vec![root];
        while let Some(root) = waiting.pop() {
            let found: Vec<NodeId> = self.descendants(root).filter(|&n| self.name(n) == "template" && !self.templates.contains_key(&n)).collect();
            for template in found {
                // One inside another has already moved, and comes with the content of that.
                if self.ancestors(template).any(|n| n == root) {
                    waiting.push(self.template_content(template));
                }
            }
        }
    }

    /// Copies a node of another document, with everything in it, into this one.
    pub fn import(&mut self, source: &Document, id: NodeId) -> NodeId {
        let copy = self.create(source.node(id).data.clone());
        let mut waiting = vec![(id, copy)];
        while let Some((from, to)) = waiting.pop() {
            if let Some(&content) = source.templates.get(&from) {
                let inner = self.create(NodeData::Document);
                self.templates.insert(to, inner);
                self.inert.insert(inner);
                waiting.push((content, inner));
            }
            if let Some(change) = source.changes.get(&from) {
                self.changes.insert(to, change.clone());
            }
            for &child in source.children(from) {
                let new = self.create(source.node(child).data.clone());
                self.nodes[new.0].parent = Some(to);
                self.nodes[to.0].children.push(new);
                waiting.push((child, new));
            }
        }
        copy
    }

    /// A copy of a node without a parent, with or without what is in it.
    pub fn copy(&mut self, id: NodeId, deep: bool) -> NodeId {
        let mut part = Document::new();
        if deep {
            let root = part.import(self, id);
            return self.import(&part, root);
        }
        let copy = self.create(self.node(id).data.clone());
        if let Some(change) = self.changes.get(&id).cloned() {
            self.changes.insert(copy, change);
        }
        copy
    }

    /// Whether a node is part of the page, and not only kept by a script.
    pub fn is_attached(&self, id: NodeId) -> bool {
        self.composed_ancestors(id).last() == Some(Self::ROOT)
    }

    /// `id` itself and everything in it, in document order.
    pub fn descendants(&self, id: NodeId) -> Descendants<'_> {
        Descendants { doc: self, stack: vec![id] }
    }

    /// `id`, then its parent, up to the document.
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(id), |&n| self.parent(n))
    }

    pub fn find(&self, name: &str) -> Option<NodeId> {
        self.descendants(Self::ROOT).find(|&n| self.name(n) == name)
    }

    pub fn by_id(&self, value: &str) -> Option<NodeId> {
        self.descendants(Self::ROOT).find(|&n| self.attr(n, "id") == Some(value))
    }

    pub fn html(&self) -> Option<NodeId> {
        self.children(Self::ROOT).iter().copied().find(|&n| self.name(n) == "html")
    }

    pub fn body(&self) -> Option<NodeId> {
        self.children(self.html()?).iter().copied().find(|&n| self.name(n) == "body")
    }

    pub fn title(&self) -> Option<String> {
        let text = self.text_content(self.find("title")?);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then_some(text)
    }

    pub fn text_content(&self, id: NodeId) -> String {
        self.descendants(id).filter_map(|n| self.text(n)).collect()
    }

    /// The tree as HTML again.
    pub fn to_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.write_html(id, &mut out);
        out
    }

    /// Only what is in the element.
    pub fn inner_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.children(self.templates.get(&id).copied().unwrap_or(id)).iter().for_each(|&c| self.write_html(c, &mut out));
        out
    }

    fn write_html(&self, id: NodeId, out: &mut String) {
        enum Step {
            Node(NodeId),
            End(NodeId),
        }
        let raw = |id: Option<NodeId>| id.is_some_and(|p| matches!(self.name(p), "script" | "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript"));
        let mut steps = vec![Step::Node(id)];
        while let Some(step) = steps.pop() {
            let id = match step {
                Step::Node(id) => id,
                Step::End(id) => {
                    out.push_str(&format!("</{}>", self.name(id)));
                    continue;
                }
            };
            match &self.node(id).data {
                NodeData::Document => {}
                NodeData::Doctype(name) => out.push_str(&format!("<!DOCTYPE {name}>")),
                NodeData::Comment(text) => out.push_str(&format!("<!--{text}-->")),
                NodeData::Text(text) if raw(self.parent(id)) => out.push_str(text),
                NodeData::Text(text) => {
                    out.push_str(&text.replace('&', "&amp;").replace('\u{a0}', "&nbsp;").replace('<', "&lt;").replace('>', "&gt;"));
                }
                NodeData::Element(e) => {
                    out.push_str(&format!("<{}", e.name));
                    for (name, value) in &e.attrs {
                        out.push_str(&format!(" {name}=\"{}\"", value.replace('&', "&amp;").replace('\u{a0}', "&nbsp;").replace('"', "&quot;")));
                    }
                    out.push('>');
                    if crate::is_void(&e.name) {
                        continue;
                    }
                    steps.push(Step::End(id));
                }
            }
            let inside = self.templates.get(&id).copied().unwrap_or(id);
            steps.extend(self.children(inside).iter().rev().map(|&c| Step::Node(c)));
        }
    }
}

pub struct Descendants<'a> {
    doc: &'a Document,
    stack: Vec<NodeId>,
}

impl Iterator for Descendants<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let id = self.stack.pop()?;
        self.stack.extend(self.doc.children(id).iter().rev());
        Some(id)
    }
}

/// Tables by [`NodeId`], which are numbers in order and need little mixing.
pub(crate) type ById<T> = std::collections::HashMap<NodeId, T, Plain>;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Plain(u64);

impl std::hash::BuildHasher for Plain {
    type Hasher = Self;

    fn build_hasher(&self) -> Self {
        Self(0)
    }
}

impl std::hash::Hasher for Plain {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("ids are numbers")
    }

    fn write_usize(&mut self, n: usize) {
        self.0 = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 ^= self.0 >> 32;
    }
}
