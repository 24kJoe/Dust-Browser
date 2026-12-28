//! Shadow trees: what elements show instead of their own content.
//!
//! The root of one is a node like that of a document. It has no parent, so that nothing that
//! walks the tree gets into it or out of it by accident. What is shown is another tree, made of
//! all of them: the children of a host are those of its root, and those of a `<slot>` are the
//! children of the host that were given to it.

use std::collections::{HashMap, HashSet};

use crate::dom::{ById, Plain};
use crate::{Document, NodeData, NodeId};

#[derive(Clone, Debug, Default)]
pub(crate) struct Shadows {
    /// The root in each host, and the other way around.
    roots: ById<NodeId>,
    hosts: ById<NodeId>,
    closed: HashSet<NodeId, Plain>,
    /// Roots that were written in the HTML, and that no script has asked for yet.
    declared: HashSet<NodeId, Plain>,
    /// Roots whose slots are filled by scripts, and with what.
    by_hand: HashSet<NodeId, Plain>,
    assigned: ById<Vec<NodeId>>,
    /// What was given to each slot, and to which slot each node was.
    given: ById<Vec<NodeId>>,
    slots: ById<NodeId>,
    /// Slots have to be filled again.
    stale: bool,
    /// Slots with other content than before.
    changed: Vec<NodeId>,
}

fn can_host(name: &str) -> bool {
    let known = ["article", "aside", "blockquote", "body", "div", "footer", "h1", "h2", "h3", "h4", "h5", "h6", "header", "main", "nav", "p", "section", "span"];
    name.contains('-') || known.contains(&name)
}

impl Document {
    pub fn has_shadows(&self) -> bool {
        !self.shadows.roots.is_empty()
    }

    /// Gives an element a tree of its own. None if it can't have one, or has one already. One
    /// from the HTML is given out once, empty.
    pub fn attach_shadow(&mut self, host: NodeId, closed: bool) -> Option<NodeId> {
        if let Some(&root) = self.shadows.roots.get(&host) {
            if !self.shadows.declared.remove(&root) || self.shadows.closed.contains(&root) != closed {
                return None;
            }
            self.children(root).to_vec().into_iter().for_each(|c| self.detach(c));
            return Some(root);
        }
        if !can_host(self.name(host)) {
            return None;
        }
        let root = self.create(NodeData::Document);
        self.link(host, root, closed);
        Some(root)
    }

    fn link(&mut self, host: NodeId, root: NodeId, closed: bool) {
        self.shadows.roots.insert(host, root);
        self.shadows.hosts.insert(root, host);
        if closed {
            self.shadows.closed.insert(root);
        }
        self.touch(crate::dom::Touch::Moved(host));
        self.reshaped();
    }

    /// Makes shadow trees of all `<template shadowrootmode>` in a part of the document.
    pub fn attach_declared(&mut self, part: NodeId) {
        let mut waiting = vec![part];
        while let Some(part) = waiting.pop() {
            let mode = |n: NodeId| self.attr(n, "shadowrootmode").map(str::to_ascii_lowercase).filter(|m| m == "open" || m == "closed");
            let found: Vec<(NodeId, bool)> = self.descendants(part).filter(|&n| self.name(n) == "template").filter_map(|n| Some((n, mode(n)? == "closed"))).collect();
            for (template, closed) in found {
                let Some(host) = self.parent(template) else { continue };
                if !can_host(self.name(host)) || self.shadows.roots.contains_key(&host) {
                    continue;
                }
                let root = self.template_content(template);
                self.templates.remove(&template);
                self.inert.remove(&root);
                self.detach(template);
                self.link(host, root, closed);
                self.shadows.declared.insert(root);
                waiting.push(root);
            }
        }
    }

    /// From now on, scripts say what goes to the slots in this tree.
    pub fn fill_by_hand(&mut self, root: NodeId) {
        self.shadows.by_hand.insert(root);
        self.reshaped();
    }

    pub fn is_by_hand(&self, root: NodeId) -> bool {
        self.shadows.by_hand.contains(&root)
    }

    pub fn assign(&mut self, slot: NodeId, nodes: Vec<NodeId>) {
        self.shadows.assigned.values_mut().for_each(|a| a.retain(|n| !nodes.contains(n)));
        self.shadows.assigned.insert(slot, nodes);
        self.reshaped();
    }

    pub fn shadow_root(&self, host: NodeId) -> Option<NodeId> {
        self.shadows.roots.get(&host).copied()
    }

    /// The element that shows the tree of this root.
    pub fn host_of(&self, root: NodeId) -> Option<NodeId> {
        self.shadows.hosts.get(&root).copied()
    }

    /// Whether scripts are not meant to get to it from outside.
    pub fn is_closed(&self, root: NodeId) -> bool {
        self.shadows.closed.contains(&root)
    }

    /// The top of the tree that a node is in: the document, a shadow root, or something that is
    /// not in the page.
    pub fn root_of(&self, id: NodeId) -> NodeId {
        self.ancestors(id).last().unwrap_or(id)
    }

    /// `id`, then what it is in, also out of shadow trees.
    pub fn composed_ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(id), |&n| self.parent(n).or_else(|| self.host_of(n)))
    }

    /// `id` and everything in it, also in shadow trees, whether it is shown or not.
    pub fn everything(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack = vec![id];
        std::iter::from_fn(move || {
            let id = stack.pop()?;
            stack.extend(self.children(id).iter().rev());
            stack.extend(self.shadow_root(id));
            Some(id)
        })
    }

    // The tree as it is shown

    /// The slot that shows a child of a host.
    pub fn slot_of(&self, id: NodeId) -> Option<NodeId> {
        self.shadows.slots.get(&id).copied()
    }

    /// What was given to a slot.
    pub fn given_to(&self, slot: NodeId) -> &[NodeId] {
        self.shadows.given.get(&slot).map_or(&[], |g| g)
    }

    pub fn shown_children(&self, id: NodeId) -> &[NodeId] {
        if !self.has_shadows() {
            return self.children(id);
        }
        if let Some(root) = self.shadow_root(id) {
            return self.children(root);
        }
        let given = self.given_to(id);
        if given.is_empty() { self.children(id) } else { given }
    }

    /// None as well for what is not shown, since no slot has it.
    pub fn shown_parent(&self, id: NodeId) -> Option<NodeId> {
        let parent = self.parent(id)?;
        if !self.has_shadows() {
            return Some(parent);
        }
        if let Some(host) = self.host_of(parent) {
            return Some(host);
        }
        if self.shadow_root(parent).is_some() {
            return self.slot_of(id);
        }
        Some(parent).filter(|&p| self.given_to(p).is_empty())
    }

    pub fn shown_ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(Some(id), |&n| self.shown_parent(n))
    }

    pub fn shown_descendants(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        let mut stack = vec![id];
        std::iter::from_fn(move || {
            let id = stack.pop()?;
            stack.extend(self.shown_children(id).iter().rev());
            Some(id)
        })
    }

    // Slots

    pub(crate) fn slots_stale(&mut self) {
        self.shadows.stale = self.has_shadows();
    }

    /// Something leaves its place. Until slots are filled again, it must not lead back into
    /// itself.
    pub(crate) fn leave_slots(&mut self, id: NodeId) {
        if self.shadows.slots.is_empty() {
            return;
        }
        let empty = |shadows: &mut Shadows, child: NodeId| {
            if let Some(slot) = shadows.slots.remove(&child)
                && let Some(given) = shadows.given.get_mut(&slot)
            {
                given.retain(|&c| c != child);
                shadows.changed.push(slot);
            }
        };
        empty(&mut self.shadows, id);
        let slots: Vec<NodeId> = self.descendants(id).filter(|n| self.shadows.given.contains_key(n)).collect();
        for slot in slots {
            for child in self.given_to(slot).to_vec() {
                empty(&mut self.shadows, child);
            }
        }
    }

    /// Gives the children of all hosts to the slots with their names. To be called after
    /// changes, before anyone asks what is shown.
    pub fn fill_slots(&mut self) {
        if !std::mem::take(&mut self.shadows.stale) {
            return;
        }
        let mut given: ById<Vec<NodeId>> = ById::default();
        for (&host, &root) in &self.shadows.roots {
            if self.shadows.by_hand.contains(&root) {
                for slot in self.descendants(root).filter(|n| self.shadows.assigned.contains_key(n)) {
                    let all = self.shadows.assigned[&slot].iter().copied().filter(|&n| self.parent(n) == Some(host));
                    given.insert(slot, all.collect());
                }
                continue;
            }
            let mut names: HashMap<&str, NodeId> = HashMap::new();
            for slot in self.descendants(root).filter(|&n| self.name(n) == "slot") {
                names.entry(self.attr(slot, "name").unwrap_or("")).or_insert(slot);
            }
            if names.is_empty() {
                continue;
            }
            for &child in self.children(host) {
                let wanted = match &self.node(child).data {
                    NodeData::Element(e) => e.attr("slot").unwrap_or(""),
                    NodeData::Text(_) => "",
                    _ => continue,
                };
                if let Some(&slot) = names.get(wanted) {
                    given.entry(slot).or_default().push(child);
                }
            }
        }
        let shadows = &mut self.shadows;
        let empty = Vec::new();
        let other = |slot: &&NodeId| given.get(*slot).unwrap_or(&empty) != shadows.given.get(*slot).unwrap_or(&empty);
        let mut changed: Vec<NodeId> = given.keys().chain(shadows.given.keys()).filter(other).copied().collect();
        shadows.changed.append(&mut changed);
        shadows.slots = given.iter().flat_map(|(&slot, all)| all.iter().map(move |&c| (c, slot))).collect();
        shadows.given = given;
    }

    /// The slots that have got other content since the last time.
    pub fn take_changed_slots(&mut self) -> Vec<NodeId> {
        self.fill_slots();
        let mut all = std::mem::take(&mut self.shadows.changed);
        all.sort_unstable();
        all.dedup();
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn shown(doc: &Document, id: NodeId) -> String {
        doc.shown_descendants(id).filter_map(|n| doc.text(n)).collect()
    }

    fn page(html: &str) -> Document {
        let mut doc = parse(html);
        doc.attach_declared(Document::ROOT);
        doc.fill_slots();
        doc
    }

    const CARD: &str = "<x-a id=h>1<b slot=t>2</b><i slot=no>3</i>4<template shadowrootmode=open>[<slot name=t></slot>|<slot></slot>|<slot name=none>own</slot>]</template></x-a>";

    #[test]
    fn slots_show_what_is_meant_for_them() {
        let mut doc = page(CARD);
        assert_eq!(shown(&doc, Document::ROOT), "[2|14|own]");
        let (host, bold, italic) = (doc.by_id("h").unwrap(), doc.find("b").unwrap(), doc.find("i").unwrap());
        let root = doc.shadow_root(host).unwrap();
        // Nothing of it is in the document itself.
        assert!(doc.find("slot").is_none() && doc.find("template").is_none());
        assert_eq!(doc.to_html(host), "<x-a id=\"h\">1<b slot=\"t\">2</b><i slot=\"no\">3</i>4</x-a>");
        assert!(doc.is_attached(root) && doc.root_of(bold) == Document::ROOT);
        assert_eq!(doc.shown_parent(italic), None);
        let slot = doc.slot_of(bold).unwrap();
        assert_eq!(doc.shown_ancestors(bold).take(3).collect::<Vec<_>>(), [bold, slot, host]);

        assert_eq!(doc.take_changed_slots().len(), 2);
        doc.set_attr(italic, "slot", "none");
        doc.detach(bold);
        assert_eq!(doc.take_changed_slots().len(), 2);
        assert_eq!(shown(&doc, host), "[|14|3]");
        assert!(doc.take_changed_slots().is_empty());
    }

    #[test]
    fn who_can_have_a_shadow() {
        let mut doc = page(CARD);
        let (host, bold) = (doc.by_id("h").unwrap(), doc.find("b").unwrap());
        assert_eq!(doc.attach_shadow(bold, false), None);
        // A script takes over the one from the HTML, once.
        let root = doc.attach_shadow(host, false).unwrap();
        assert!(doc.children(root).is_empty());
        assert_eq!(doc.attach_shadow(host, false), None);
        doc.fill_slots();
        assert_eq!(shown(&doc, host), "");
    }

    #[test]
    fn things_in_each_other() {
        // What is given to a slot that is given to a slot, and slots inside of what is moved.
        let mut doc = page("<x-a><template shadowrootmode=open><x-b><template shadowrootmode=open>(<slot></slot>)</template><slot></slot></x-b></template>in</x-a>");
        assert_eq!(shown(&doc, Document::ROOT), "(in)");
        let outer = doc.find("x-a").unwrap();
        let inner = doc.everything(outer).find(|&n| doc.name(n) == "x-b").unwrap();
        doc.append(outer, inner);
        // Also before slots are filled again, it has to end.
        assert!(doc.shown_descendants(Document::ROOT).count() < 20);
        doc.fill_slots();
        assert_eq!(shown(&doc, Document::ROOT), "");
    }

    #[test]
    fn slots_filled_by_hand() {
        let mut doc = page(CARD);
        let (host, bold) = (doc.by_id("h").unwrap(), doc.find("b").unwrap());
        let root = doc.shadow_root(host).unwrap();
        doc.fill_by_hand(root);
        doc.fill_slots();
        assert_eq!(shown(&doc, host), "[||own]");
        let slot = doc.descendants(root).filter(|&n| doc.name(n) == "slot").nth(1).unwrap();
        doc.assign(slot, vec![bold]);
        doc.fill_slots();
        assert_eq!(shown(&doc, host), "[|2|own]");
    }
}
