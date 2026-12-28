//! Makes the DOM tree out of the tokens.
//!
//! This follows the results of the HTML standard and not its state machine: missing `<html>`,
//! `<head>`, `<body>` and `<tbody>` are added, elements such as `<p>` and `<li>` end by
//! themselves, content lost between table rows moves in front of the table, and wrongly nested
//! formatting (`<b><i></b></i>`) is untangled in one step. Not done: opening formatting again
//! after a paragraph that ended by itself, templates as separate documents, and framesets.

use crate::{Document, NodeData, NodeId, Token, Tokenizer, is_void};

/// How deep elements can lie in each other. Deeper ones become siblings, as in other browsers,
/// so that a hostile page can't exhaust the stack of anything that walks the tree.
pub const MAX_DEPTH: usize = 128;

pub fn parse(html: &str) -> Document {
    parse_with(html, false)
}

/// `scripting` says whether scripts are going to run.
pub fn parse_with(html: &str, scripting: bool) -> Document {
    let mut builder = Builder::default();
    builder.doc.scripting = scripting;
    for token in Tokenizer::new(html).scripting(scripting) {
        builder.token(token);
    }
    builder.ensure_body();
    builder.doc.split_templates(Document::ROOT);
    builder.doc
}

/// Reads HTML that is to be put into an element with the name `context` of `doc`. The nodes
/// belong to the document then, but have no parent yet.
pub fn parse_fragment(doc: &mut Document, html: &str, context: &str) -> Vec<NodeId> {
    let mut builder = Builder { fragment: true, ..Builder::default() };
    let root = builder.ensure_html();
    // Parts of tables mean something only in a table.
    let around: &[&str] = match context {
        "tr" => &["table", "tbody"],
        "td" | "th" => &["table", "tbody", "tr"],
        "tbody" | "thead" | "tfoot" | "caption" | "colgroup" => &["table"],
        _ => &[],
    };
    around.iter().for_each(|name| builder.push(name, Vec::new(), false));
    builder.push(context, Vec::new(), false);
    let place = builder.current();
    (builder.head, builder.body) = (Some(root), Some(root));
    for token in Tokenizer::new(html).scripting(true) {
        // A stray end tag must not lead out of the place.
        let open = builder.open.clone();
        builder.token(token);
        if !builder.open.contains(&place) {
            builder.open = open;
        }
    }
    builder.doc.split_templates(Document::ROOT);
    let source = builder.doc;
    let place = source.templates.get(&place).copied().unwrap_or(place);
    source.children(place).to_vec().into_iter().map(|child| doc.import(&source, child)).collect()
}

#[derive(Default)]
struct Builder {
    doc: Document,
    /// The open elements; the last one gets the next node.
    open: Vec<NodeId>,
    html: Option<NodeId>,
    head: Option<NodeId>,
    body: Option<NodeId>,
    /// Open elements beyond the greatest depth, which are not in `open`.
    too_deep: Vec<String>,
    /// Only a part of a document, which has no `<html>` and `<body>` of its own.
    fragment: bool,
}

fn is_heading(name: &str) -> bool {
    matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

fn is_formatting(name: &str) -> bool {
    matches!(
        name,
        "a" | "b" | "big" | "code" | "em" | "font" | "i" | "nobr" | "s" | "small" | "strike" | "strong" | "tt" | "u"
    )
}

fn is_head_content(name: &str) -> bool {
    matches!(name, "base" | "link" | "meta" | "noscript" | "script" | "style" | "template" | "title")
}

/// Elements that end an open `<p>`.
fn ends_paragraph(name: &str) -> bool {
    is_heading(name)
        || matches!(
            name,
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "dd"
                | "dt" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "header" | "hgroup" | "hr" | "li"
                | "main" | "menu" | "nav" | "ol" | "p" | "pre" | "search" | "section" | "summary" | "table" | "ul"
        )
}

/// Elements that an end tag of something else does not reach through.
fn is_special(name: &str) -> bool {
    ends_paragraph(name)
        || matches!(
            name,
            "applet" | "body" | "button" | "caption" | "head" | "html" | "iframe" | "marquee" | "object" | "select"
                | "tbody" | "td" | "template" | "textarea" | "tfoot" | "th" | "thead" | "tr"
        )
}

fn is_table_part(name: &str) -> bool {
    matches!(name, "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr")
}

const SCOPE: &[&str] = &["html", "table", "td", "th", "caption", "template", "object", "marquee", "applet"];
const TABLE_SCOPE: &[&str] = &["html", "table", "template"];

impl Builder {
    fn current(&self) -> NodeId {
        self.open.last().copied().unwrap_or(Document::ROOT)
    }

    fn current_name(&self) -> &str {
        self.doc.name(self.current())
    }

    fn ensure_html(&mut self) -> NodeId {
        if let Some(html) = self.html {
            return html;
        }
        let html = self.doc.create_element("html", Vec::new());
        self.doc.append(Document::ROOT, html);
        self.open = vec![html];
        self.html = Some(html);
        html
    }

    fn ensure_head(&mut self) -> NodeId {
        let html = self.ensure_html();
        if let Some(head) = self.head {
            return head;
        }
        let head = self.doc.create_element("head", Vec::new());
        self.doc.append(html, head);
        self.head = Some(head);
        head
    }

    fn ensure_body(&mut self) {
        if self.body.is_none() {
            self.start_body(Vec::new());
        }
    }

    fn start_body(&mut self, attrs: Vec<(String, String)>) {
        let html = self.ensure_html();
        self.ensure_head();
        let body = self.doc.create_element("body", attrs);
        self.doc.append(html, body);
        self.open = vec![html, body];
        self.body = Some(body);
    }

    fn merge_attrs(&mut self, id: NodeId, attrs: Vec<(String, String)>) {
        if let NodeData::Element(e) = &mut self.doc.node_mut(id).data {
            for (name, value) in attrs {
                if e.attr(&name).is_none() {
                    e.attrs.push((name, value));
                }
            }
        }
    }

    /// Where in `open` the nearest `name` is, unless one of `limits` is nearer.
    fn in_scope(&self, name: &str, limits: &[&str]) -> Option<usize> {
        for (at, &id) in self.open.iter().enumerate().rev() {
            let open = self.doc.name(id);
            if open == name {
                return Some(at);
            }
            if limits.contains(&open) {
                return None;
            }
        }
        None
    }

    fn close_any(&mut self, names: &[&str], limits: &[&str]) {
        if let Some(at) = names.iter().filter_map(|n| self.in_scope(n, limits)).max() {
            self.open.truncate(at);
        }
    }

    fn close_paragraph(&mut self) {
        if let Some(at) = self.in_scope("p", SCOPE).filter(|&at| self.in_scope("button", SCOPE).is_none_or(|b| b < at)) {
            self.open.truncate(at);
        }
    }

    /// Adds a node at the current place, or before the table when it can't be inside one there.
    fn insert(&mut self, id: NodeId, foster: bool) {
        if foster
            && let Some(at) = self.in_scope("table", &["template"])
            && let Some(parent) = self.doc.parent(self.open[at])
        {
            let table = self.open[at];
            self.doc.insert_before(parent, id, table);
            return;
        }
        let parent = self.current();
        self.doc.append(parent, id);
    }

    fn between_table_parts(&self) -> bool {
        matches!(self.current_name(), "table" | "tbody" | "thead" | "tfoot" | "tr")
    }

    fn push(&mut self, name: &str, attrs: Vec<(String, String)>, foster: bool) {
        let id = self.doc.create_element(name, attrs);
        self.insert(id, foster);
        self.open.push(id);
    }

    fn token(&mut self, token: Token) {
        match token {
            Token::Doctype(name) => {
                if self.html.is_none() {
                    let id = self.doc.create(NodeData::Doctype(name));
                    self.doc.append(Document::ROOT, id);
                }
            }
            Token::Comment(text) => {
                let id = self.doc.create(NodeData::Comment(text));
                let parent = self.current();
                self.doc.append(parent, id);
            }
            Token::Text(text) => self.text(text),
            Token::Start { name, attrs, self_closing } => self.start(&name, attrs, self_closing),
            Token::End(name) => self.end(&name),
        }
    }

    fn text(&mut self, text: String) {
        let blank = text.trim_ascii().is_empty();
        if self.body.is_none() {
            // Text inside <title> or <style> is theirs; any other text begins the body.
            let raw = matches!(self.current_name(), "title" | "style" | "script" | "template" | "noscript");
            if !raw {
                if blank {
                    return;
                }
                self.ensure_body();
            }
        }
        let foster = !blank && self.between_table_parts();
        let parent = self.current();
        if !foster
            && let Some(&last) = self.doc.children(parent).last()
            && let NodeData::Text(before) = &mut self.doc.node_mut(last).data
        {
            before.push_str(&text);
            return;
        }
        let id = self.doc.create(NodeData::Text(text));
        self.insert(id, foster);
    }

    fn start(&mut self, name: &str, attrs: Vec<(String, String)>, self_closing: bool) {
        match name {
            "html" | "head" | "body" if self.fragment => return,
            "html" => {
                let html = self.ensure_html();
                return self.merge_attrs(html, attrs);
            }
            "head" => {
                let head = self.ensure_head();
                self.merge_attrs(head, attrs);
                return;
            }
            "body" => {
                return match self.body {
                    Some(body) => self.merge_attrs(body, attrs),
                    None => self.start_body(attrs),
                };
            }
            _ => {}
        }
        if self.body.is_none() {
            if is_head_content(name) {
                if self.open.len() < 2 {
                    let head = self.ensure_head();
                    self.open.push(head);
                }
            } else {
                self.ensure_body();
            }
        }

        let foreign = self.open.iter().any(|&n| matches!(self.doc.name(n), "svg" | "math"));
        if !foreign {
            self.end_implied(name);
        }

        let no_content = is_void(name) || (self_closing && (foreign || matches!(name, "svg" | "math")));
        let foster = self.between_table_parts()
            && !is_table_part(name)
            && !matches!(name, "script" | "style" | "template" | "form");
        if no_content {
            let id = self.doc.create_element(name, attrs);
            self.insert(id, foster);
        } else if self.open.len() >= MAX_DEPTH {
            let id = self.doc.create_element(name, attrs);
            self.insert(id, foster);
            self.too_deep.push(name.to_string());
        } else {
            self.push(name, attrs, foster);
        }
    }

    /// Ends the elements that `name` can't be inside of, and adds the table parts it needs.
    fn end_implied(&mut self, name: &str) {
        if ends_paragraph(name) {
            self.close_paragraph();
        }
        match name {
            "li" => self.close_any(&["li"], &["ul", "ol", "menu", "html", "table", "td", "th", "template"]),
            "dd" | "dt" => self.close_any(&["dd", "dt"], &["dl", "html", "table", "td", "th", "template"]),
            "option" => self.close_any(&["option"], &["select", "html"]),
            "optgroup" => self.close_any(&["option", "optgroup"], &["select", "html"]),
            "a" => {
                if self.in_scope("a", SCOPE).is_some() {
                    self.end_formatting("a");
                }
            }
            "button" => self.close_any(&["button"], SCOPE),
            _ if is_heading(name) => {
                if is_heading(self.current_name()) {
                    self.open.pop();
                }
            }
            _ => {}
        }
        if !is_table_part(name) || self.in_scope("table", &["template"]).is_none() {
            return;
        }
        match name {
            "td" | "th" => {
                self.close_any(&["td", "th", "caption"], TABLE_SCOPE);
                if self.in_scope("tr", TABLE_SCOPE).is_none() {
                    self.need_section();
                    self.push("tr", Vec::new(), false);
                }
            }
            "tr" => {
                self.close_any(&["tr", "caption", "colgroup"], TABLE_SCOPE);
                self.need_section();
            }
            _ => self.close_any(&["tbody", "thead", "tfoot", "caption", "colgroup"], TABLE_SCOPE),
        }
    }

    fn need_section(&mut self) {
        if !["tbody", "thead", "tfoot"].iter().any(|n| self.in_scope(n, TABLE_SCOPE).is_some()) {
            self.push("tbody", Vec::new(), false);
        }
    }

    fn end(&mut self, name: &str) {
        if self.too_deep.last().is_some_and(|n| n == name) {
            self.too_deep.pop();
            return;
        }
        match name {
            "html" | "body" => return,
            "head" => {
                if self.body.is_none() && self.head.is_some() {
                    self.open.truncate(1);
                }
                return;
            }
            "br" => return self.start("br", Vec::new(), false),
            "p" => {
                if self.in_scope("p", SCOPE).is_none() {
                    self.ensure_body();
                    self.push("p", Vec::new(), false);
                }
                return self.close_any(&["p"], SCOPE);
            }
            _ => {}
        }
        if is_formatting(name) {
            return self.end_formatting(name);
        }
        if is_heading(name) {
            return self.close_any(&["h1", "h2", "h3", "h4", "h5", "h6"], SCOPE);
        }
        if name == "table" || is_table_part(name) {
            return self.close_any(&[name], if name == "table" { &["template", "html"] } else { TABLE_SCOPE });
        }
        let limits = if is_special(name) { SCOPE } else { &[] };
        for at in (0..self.open.len()).rev() {
            let open = self.doc.name(self.open[at]);
            if open == name {
                // <html>, <head> and <body> stay open; those tags returned above.
                self.open.truncate(at);
                return;
            }
            if (limits.is_empty() && is_special(open)) || limits.contains(&open) {
                return;
            }
        }
    }

    /// `</b>` and its like, which may come while other elements are still open inside.
    fn end_formatting(&mut self, name: &str) {
        let Some(at) = self.in_scope(name, SCOPE) else { return };
        let element = self.open[at];
        let inner = self.open[at + 1..].to_vec();
        let block = inner.iter().position(|&n| is_special(self.doc.name(n)));
        let Some(block) = block else {
            // <b><i></b>: both end, and the <i> begins again.
            self.open.truncate(at);
            let copies: Vec<_> = inner.iter().filter_map(|&n| self.doc.element(n).cloned()).collect();
            for copy in copies.into_iter().filter(|e| is_formatting(&e.name)) {
                self.push(&copy.name, copy.attrs, false);
            }
            return;
        };
        // <b><p>text</b>: the paragraph moves out of the <b>, and its content so far gets one.
        let block = inner[block];
        let Some(parent) = self.doc.parent(element) else { return };
        let next = self.doc.children(parent).iter().position(|&c| c == element).unwrap() + 1;
        match self.doc.children(parent).get(next).copied() {
            Some(next) => self.doc.insert_before(parent, block, next),
            None => self.doc.append(parent, block),
        }
        let copy = self.doc.element(element).cloned().unwrap();
        let copy = self.doc.create_element(&copy.name, copy.attrs);
        for child in self.doc.children(block).to_vec() {
            self.doc.append(copy, child);
        }
        self.doc.append(block, copy);
        let keep = self.open.iter().position(|&n| n == block).unwrap();
        self.open.drain(at..keep);
    }
}
