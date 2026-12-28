//! Using a page: the keyboard focus, typing into fields, pressing buttons, sending forms.

use std::rc::Rc;

use dust_css::{Color, ComputedStyle, LineHeight};
use dust_html::{Control, Document, NodeId};
use dust_layout::{Font, Rect};
use dust_net::{Url, may_load};
use dust_render::{Graphic, Mark, Selection};
use dust_svg::Scene;

use super::{Page, Stale};

/// The text field that has the focus. Places in it are bytes into its value.
#[derive(Debug)]
pub(super) struct Edit {
    node: NodeId,
    /// Where selecting began; the same as `caret` when nothing is selected.
    anchor: usize,
    caret: usize,
    /// Where going up and down wants to stay.
    column: Option<f32>,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
    /// The last change was a typed letter, and the next one can be undone together with it.
    typing: bool,
}

const MAX_UNDO: usize = 200;

/// Ways to move the cursor, or to say how much is deleted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
    Start,
    End,
}

/// A request to go somewhere.
#[derive(Clone, PartialEq, Debug)]
pub struct Visit {
    pub url: Url,
    /// In a view of its own.
    pub own: bool,
    /// The name of the window for it, as the page has it; without one, the same.
    pub to: String,
    /// The content type and what is sent.
    pub post: Option<(String, Vec<u8>)>,
    /// It is not to be shown but saved, under this name if there is one.
    pub save: Option<String>,
}

impl Visit {
    pub fn to(url: Url) -> Self {
        Self { url, own: false, to: String::new(), post: None, save: None }
    }
}

/// What a press on something asks of the view.
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Nothing,
    Go(Visit),
    /// The options of a `<select>` should be offered.
    Menu(NodeId),
    /// Someone should choose files for a field.
    Files(NodeId),
    /// A form can't be sent yet; the focus is on the field that is to blame.
    Refused,
}

/// One entry of a menu.
#[derive(Clone, PartialEq, Debug)]
pub struct Choice {
    /// None for headings.
    pub option: Option<NodeId>,
    pub label: String,
    pub enabled: bool,
    pub selected: bool,
}

/// One line of a field as it is shown, with places in its shown text.
struct Row {
    y: f32,
    height: f32,
    start: usize,
    end: usize,
    /// Of the texts in the display list.
    items: Vec<usize>,
}

fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF)
}

/// The place in `b` of the character that is at a place in `a`; both have as many.
fn carry(a: &str, b: &str, at: usize) -> usize {
    let index = a.char_indices().take_while(|(i, _)| *i < at).count();
    b.char_indices().nth(index).map_or(b.len(), |(i, _)| i)
}

fn before(text: &str, at: usize) -> usize {
    text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn after(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
}

fn word_before(text: &str, at: usize) -> usize {
    let start = text[..at].trim_end();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let kind = start.chars().next_back().map(word);
    start.char_indices().rev().take_while(|(_, c)| !c.is_whitespace() && Some(word(*c)) == kind).last().map_or(0, |(i, _)| i)
}

fn word_after(text: &str, at: usize) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let rest = &text[at..];
    let kind = rest.chars().next().map(word);
    let end = rest.find(|c: char| c.is_whitespace() || Some(word(c)) != kind).unwrap_or(rest.len());
    let gap = rest[end..].find(|c: char| !c.is_whitespace()).unwrap_or(rest.len() - end);
    at + end + gap
}

/// The drawing behind one of the keys of [`Mark`].
pub(super) fn mark(key: &str) -> Option<Graphic> {
    thread_local! {
        static MARKS: Vec<(&'static str, Rc<Scene>)> = [
            (Mark::Check, "<path d='M2.8 6.4L5.2 8.8 9.6 3.6' fill='none' stroke='white' stroke-width='1.8'/>"),
            (Mark::Dot, "<circle cx='6' cy='6' r='2.6' fill='white'/>"),
            (Mark::Arrow, "<path d='M2 4l4 4 4-4' fill='none' stroke='#555' stroke-width='1.5'/>"),
        ]
        .into_iter()
        .filter_map(|(mark, shape)| Some((mark.key(), Rc::new(Scene::parse(&format!("<svg width='12' height='12'>{shape}</svg>"))?))))
        .collect();
    }
    MARKS.with(|marks| marks.iter().find(|(k, _)| *k == key).map(|(_, scene)| Graphic::Vector(scene.clone())))
}

pub(super) fn mark_of(doc: &Document, node: NodeId) -> Option<Mark> {
    match doc.control(node)? {
        Control::Text | Control::Password | Control::Area => Some(Mark::Text),
        Control::Checkbox => doc.is_checked(node).then_some(Mark::Check),
        Control::Radio => doc.is_checked(node).then_some(Mark::Dot),
        Control::Select => (!doc.is_list(node)).then_some(Mark::Arrow),
        _ => None,
    }
}

impl Page {
    // The focus

    pub fn focused(&self) -> Option<NodeId> {
        self.doc.focus()
    }

    pub fn is_control(&self, node: NodeId) -> bool {
        self.doc.control(node).is_some() || self.doc.name(node) == "summary"
    }

    /// Whether letters go into a field.
    pub fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Sends the keyboard to an element. `shows` when the keyboard brought it there.
    pub fn focus(&mut self, node: Option<NodeId>, shows: bool) {
        let node = node.filter(|&n| self.doc.is_focusable(n));
        if self.doc.focus() != node {
            self.edit = node.filter(|&n| self.doc.control(n).is_some_and(Control::is_text)).map(|node| {
                let end = self.doc.value(node).len();
                let anchor = if shows && self.doc.control(node) != Some(Control::Area) { 0 } else { end };
                Edit { node, anchor, caret: end, column: None, undo: Vec::new(), redo: Vec::new(), typing: false }
            });
            self.restyle = true;
        }
        self.doc.set_focus(node, shows);
        if node.is_some() && shows {
            self.selection = None;
            self.show_focus();
        }
    }

    /// The field that a page wants to begin with.
    pub(super) fn autofocus(&mut self) {
        let first = self.doc.everything(Document::ROOT).find(|&n| self.doc.attr(n, "autofocus").is_some() && self.doc.is_focusable(n));
        if let Some(node) = first {
            self.focus(Some(node), false);
        }
    }

    /// Goes to the next element that the keyboard can go to, or the one before.
    ///
    /// Says whether there was one. In a page inside of another, the last is the end.
    pub fn step_focus(&mut self, back: bool) -> bool {
        self.update();
        let Some(tree) = &self.tree else { return false };
        let mut shown = std::collections::HashSet::new();
        tree.walk(&mut |b, _| {
            shown.extend(b.node.filter(|_| b.style.visible));
            shown.extend(b.lines.iter().flat_map(|l| &l.boxes).filter(|i| i.style.visible).filter_map(|i| i.node));
        });
        let order = |n: NodeId| self.doc.attr(n, "tabindex").and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(0);
        let mut stops: Vec<NodeId> = self.doc.shown_descendants(Document::ROOT).filter(|n| shown.contains(n) && self.doc.is_focusable(*n) && order(*n) >= 0).collect();
        // Of a group of radio buttons, only one.
        let groups: Vec<NodeId> = stops.iter().copied().filter(|&n| self.doc.control(n) == Some(Control::Radio)).collect();
        for radio in groups {
            let group = self.doc.radio_group(radio);
            let stop = group.iter().copied().find(|&r| self.doc.is_checked(r)).unwrap_or(group[0]);
            stops.retain(|&n| n != radio || n == stop);
        }
        // Numbered ones come first, in their order.
        stops.sort_by_key(|&n| if order(n) == 0 { i32::MAX } else { order(n) });
        if stops.is_empty() {
            return false;
        }
        let here = self.doc.focus().and_then(|f| stops.iter().position(|&n| n == f));
        let next = match (here, back) {
            (Some(at), _) if self.kin.is_some() && at == if back { 0 } else { stops.len() - 1 } => return false,
            (Some(at), false) => (at + 1) % stops.len(),
            (Some(at), true) => (at + stops.len() - 1) % stops.len(),
            (None, false) => 0,
            (None, true) => stops.len() - 1,
        };
        self.focus(Some(stops[next]), true);
        true
    }

    /// Scrolls so that the focus can be seen.
    fn show_focus(&mut self) {
        self.update();
        let place = self.doc.focus().and_then(|n| self.tree.as_ref()?.rect_of(n));
        if let Some(rect) = place {
            let (x, y) = self.scroll;
            let height = self.window.1;
            if rect.y < y || rect.bottom().min(rect.y + height) > y + height {
                self.scroll_to((x, rect.y - (height - rect.height.min(height)) / 2.0));
            }
        }
    }

    /// The part of an element that can be seen, in the window.
    fn seen(&self, node: NodeId) -> Option<Rect> {
        let hits = self.list.hits.iter().filter(|h| h.node == Some(node));
        let all = hits.map(|h| h.place(self.scroll));
        all.reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
        })
    }

    /// What is to be framed because the keyboard is there, in the window.
    pub fn focus_ring(&self) -> Option<Rect> {
        self.doc.focus().filter(|_| self.edit.is_none() && self.doc.focus_shows()).and_then(|n| self.seen(n))
    }

    /// Where a menu for an element belongs, in the window.
    pub fn place_of(&self, node: NodeId) -> Option<Rect> {
        self.seen(node)
    }

    // Lines and places in a field

    fn style_of(&self, node: NodeId) -> Option<&Rc<ComputedStyle>> {
        self.styles.as_ref()?.get(node)
    }

    /// The lines of a field, in the window.
    fn rows(&self, node: NodeId) -> Vec<Row> {
        let (Some(style), Some(seen)) = (self.style_of(node), self.seen(node)) else { return Vec::new() };
        let shown = self.doc.shown_value(node);
        let metrics = self.text.metrics(&Font::of(style));
        let own = metrics.ascent + metrics.descent;
        let line = match style.line_height {
            LineHeight::Normal => own + metrics.line_gap,
            LineHeight::Number(n) => n * style.font_size,
            LineHeight::Px(px) => px,
        };
        let top = if self.doc.control(node) == Some(Control::Area) {
            let scrolled = self.scrolled.get(&node).map_or(0.0, |s| s.1);
            seen.y + style.border.top.width + style.padding.top.or_zero(seen.width) + (line - own) / 2.0 - scrolled
        } else {
            seen.y + (seen.height - own) / 2.0
        };
        let mut items: Vec<(usize, Rect)> = Vec::new();
        for (i, t) in self.list.texts.iter().enumerate().filter(|(_, t)| t.node == Some(node)) {
            items.push((i, t.place(self.scroll)));
        }
        items.sort_by_key(|(i, _)| self.list.texts[*i].start);
        let mut rows: Vec<Row> = Vec::new();
        let mut start = 0;
        for part in shown.split('\n') {
            let end = start + part.len();
            let first = rows.len();
            for (i, rect) in items.iter().filter(|(i, _)| (start..end.max(start + 1)).contains(&self.list.texts[*i].start)) {
                let at = self.list.texts[*i].start;
                match rows[first..].last_mut() {
                    Some(row) if (row.y - rect.y).abs() < own / 2.0 => row.items.push(*i),
                    before => {
                        let from = if let Some(row) = before { row.end = at; at } else { start };
                        rows.push(Row { y: rect.y, height: rect.height, start: from, end, items: vec![*i] });
                    }
                }
            }
            if rows.len() == first {
                let y = rows.last().map_or(top, |r| r.y + line);
                rows.push(Row { y, height: own, start, end, items: Vec::new() });
            }
            start = end + 1;
        }
        rows
    }

    /// Where a place in the shown text is across the window.
    fn across(&self, node: NodeId, row: &Row, at: usize) -> f32 {
        let moved = |i: usize| {
            let t = &self.list.texts[i];
            t.place(self.scroll).x
        };
        for &i in &row.items {
            let t = &self.list.texts[i];
            if at > t.start + t.text.len() || !t.text.is_char_boundary(at.saturating_sub(t.start)) {
                continue;
            }
            let at = at.saturating_sub(t.start);
            let edge = |from: usize, to: usize| self.text.ranges(&t.text, &t.font, from..to).first().copied().unwrap_or_default();
            return moved(i)
                + match t.text[at..].chars().next() {
                    Some(c) => {
                        let (x, width) = edge(at, at + c.len_utf8());
                        if is_rtl(c) { x + width } else { x }
                    }
                    None => {
                        let (x, width) = edge(super::fields::before(&t.text, at), at);
                        if t.text.chars().next_back().is_some_and(is_rtl) { x } else { x + width }
                    }
                };
        }
        match row.items.last() {
            // Spaces at the end of a line that layout has left out.
            Some(&i) => {
                let t = &self.list.texts[i];
                let shown = self.doc.shown_value(node);
                let rest = shown.get(t.start + t.text.len()..at).unwrap_or("");
                moved(i) + t.rect.width + self.text.width(rest, &t.font)
            }
            None => {
                let (Some(style), Some(seen)) = (self.style_of(node), self.seen(node)) else { return 0.0 };
                if style.rtl {
                    seen.right() - style.border.right.width - style.padding.right.or_zero(seen.width) - 1.0
                } else {
                    seen.x + style.border.left.width + style.padding.left.or_zero(seen.width)
                }
            }
        }
    }

    /// The place in the shown text of a row that is closest to a place across the window.
    fn nearest(&self, row: &Row, x: f32) -> usize {
        let mut best: Option<(f32, usize)> = None;
        for &i in &row.items {
            let t = &self.list.texts[i];
            let left = t.place(self.scroll).x;
            let away = (left - x).max(x - left - t.rect.width).max(0.0);
            if best.is_none_or(|(d, _)| away < d) {
                best = Some((away, t.start + self.text.offset_at(&t.text, &t.font, x - left)));
            }
        }
        best.map_or(row.start, |(_, at)| at).clamp(row.start, row.end)
    }

    /// The cursor in the window, unless it is out of sight.
    pub fn caret(&self) -> Option<(Rect, Color)> {
        let edit = self.edit.as_ref().filter(|e| e.anchor == e.caret)?;
        let (rect, seen) = (self.caret_place(edit)?, self.seen(edit.node)?);
        let x = rect.x.clamp(seen.x, (seen.right() - 1.0).max(seen.x));
        let inside = rect.y + rect.height / 2.0 > seen.y && rect.y + rect.height / 2.0 < seen.bottom() && (rect.x - x).abs() < 4.0;
        inside.then_some((Rect { x, ..rect }, self.style_of(edit.node)?.color))
    }

    fn caret_place(&self, edit: &Edit) -> Option<Rect> {
        let at = carry(&self.doc.value(edit.node), &self.doc.shown_value(edit.node), edit.caret);
        let rows = self.rows(edit.node);
        let row = rows.iter().rev().find(|r| r.start <= at)?;
        Some(Rect::new(self.across(edit.node, row, at), row.y, 1.0, row.height))
    }

    /// Scrolls the field so that the cursor is in it.
    fn follow_caret(&mut self) {
        self.update();
        let Some(edit) = &self.edit else { return };
        let (node, Some(caret), Some(seen)) = (edit.node, self.caret_place(edit), self.seen(edit.node)) else { return };
        let Some(inner) = self.list.scrollers.iter().find(|s| s.node == node).map(|s| (s.rect.width, s.rect.height)) else { return };
        let past = |from: f32, to: f32, start: f32, room: f32| {
            if from < start + 2.0 { from - start - 2.0 } else { (to - start - room + 2.0).max(0.0) }
        };
        let by = (past(caret.x, caret.right(), seen.x, inner.0), past(caret.y, caret.bottom(), seen.y, inner.1));
        let at = self.scrolled.get(&node).copied().unwrap_or_default();
        if by != (0.0, 0.0) && self.scroll_element(node, (at.0 + by.0, at.1 + by.1)) {
            self.update();
        }
    }

    /// The selected part of the field with the focus, as the display list has it.
    pub(super) fn field_selection(&self) -> Option<Selection> {
        let edit = self.edit.as_ref().filter(|e| e.anchor != e.caret)?;
        let (value, shown) = (self.doc.value(edit.node), self.doc.shown_value(edit.node));
        let place = |at| (edit.node, carry(&value, &shown, at));
        let order = self.order_of(edit.node);
        Some(Selection { start: place(edit.anchor.min(edit.caret)), end: place(edit.anchor.max(edit.caret)), order: (order, order) })
    }

    pub(super) fn edit_range(&self, node: NodeId) -> Option<(usize, usize)> {
        self.edit.as_ref().filter(|e| e.node == node).map(|e| (e.anchor.min(e.caret), e.anchor.max(e.caret)))
    }

    pub(super) fn set_edit_range(&mut self, node: NodeId, from: usize, to: usize) {
        if let Some(edit) = self.edit.as_mut().filter(|e| e.node == node) {
            (edit.anchor, edit.caret, edit.column, edit.typing) = (from, to, None, false);
            self.stale = self.stale.max(Stale::Drawing);
        }
    }

    /// A script put something else into a field; the cursor goes to its end.
    pub(super) fn reset_edit(&mut self, node: NodeId) {
        let end = self.doc.value(node).len();
        if let Some(edit) = self.edit.as_mut().filter(|e| e.node == node) {
            *edit = Edit { node, anchor: end, caret: end, column: None, undo: Vec::new(), redo: Vec::new(), typing: false };
        }
    }

    /// A script may have made something else of the field that is being edited.
    pub(super) fn check_edit(&mut self) {
        let Some(edit) = &self.edit else { return };
        if !self.doc.control(edit.node).is_some_and(Control::is_text) {
            self.edit = None;
            return;
        }
        let value = self.doc.value(edit.node);
        let fits = |at: usize| value.is_char_boundary(at);
        if !fits(edit.anchor) || !fits(edit.caret) {
            self.reset_edit(edit.node);
        }
    }

    /// What is selected in a field; nothing of a password.
    pub(super) fn field_text(&self) -> Option<String> {
        let edit = self.edit.as_ref()?;
        if self.doc.control(edit.node) == Some(Control::Password) {
            return Some(String::new());
        }
        let value = self.doc.value(edit.node);
        Some(value[edit.anchor.min(edit.caret)..edit.anchor.max(edit.caret)].to_string())
    }

    // The mouse in fields

    /// The mouse goes down. Says whether that began to select text in a field; if not, it goes
    /// on as anywhere else on the page.
    pub fn press(&mut self, at: (f32, f32), extend: bool) -> bool {
        let hit = self.list.hit(at.0, at.1, self.scroll).and_then(|h| h.node);
        let target = hit.and_then(|n| self.doc.shown_ancestors(n).find(|&n| self.doc.is_focusable(n)));
        let field = target.filter(|&n| self.doc.control(n).is_some_and(Control::is_text));
        let stays = field.is_some() && self.doc.focus() == field && extend;
        self.focus(target, false);
        let Some(field) = field else { return false };
        self.selection = None;
        self.place_caret(field, at, stays);
        true
    }

    fn place_caret(&mut self, field: NodeId, (x, y): (f32, f32), extend: bool) {
        let rows = self.rows(field);
        let Some(row) = rows.iter().rev().find(|r| r.y <= y).or(rows.first()) else { return };
        let to = carry(&self.doc.shown_value(field), &self.doc.value(field), self.nearest(row, x));
        if let Some(edit) = &mut self.edit {
            (edit.caret, edit.column, edit.typing) = (to, None, false);
            if !extend {
                edit.anchor = to;
            }
        }
    }

    /// The mouse moves while selecting in a field.
    pub fn drag_caret(&mut self, at: (f32, f32)) {
        if let Some(field) = self.edit.as_ref().map(|e| e.node) {
            self.place_caret(field, at, true);
            self.follow_caret();
        }
    }

    /// Selects the word around the cursor.
    pub(super) fn select_field_word(&mut self) {
        let Some(edit) = &mut self.edit else { return };
        let value = self.doc.value(edit.node);
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        edit.anchor = edit.caret - value[..edit.caret].chars().rev().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
        edit.caret += value[edit.caret..].chars().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
    }

    // Typing

    /// Puts text in the place of what is selected.
    pub fn insert(&mut self, text: &str) -> bool {
        let Some(edit) = &self.edit else { return false };
        let node = edit.node;
        if !self.doc.is_editable(node) {
            return false;
        }
        let value = self.doc.value(node);
        let (from, to) = (edit.anchor.min(edit.caret), edit.anchor.max(edit.caret));
        let area = self.doc.control(node) == Some(Control::Area);
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let kept = value[..from].chars().count() + value[to..].chars().count();
        let room = self.doc.max_length(node).saturating_sub(kept);
        let text: String = text.chars().filter(|&c| !c.is_control() || c == '\t' || c == '\n').filter(|&c| area || c != '\n').take(room).collect();
        if text.is_empty() && from == to {
            return false;
        }
        let letter = from == to && text.chars().count() == 1 && !text.starts_with(char::is_whitespace);
        self.replace(from, to, &text, letter);
        true
    }

    fn replace(&mut self, from: usize, to: usize, text: &str, letter: bool) {
        let Some(edit) = &mut self.edit else { return };
        let value = self.doc.value(edit.node);
        if !(letter && edit.typing) {
            edit.undo.push((value.clone(), edit.caret));
            if edit.undo.len() > MAX_UNDO {
                edit.undo.remove(0);
            }
        }
        edit.redo.clear();
        edit.typing = letter;
        edit.column = None;
        edit.caret = from + text.len();
        edit.anchor = edit.caret;
        let new = format!("{}{text}{}", &value[..from], &value[to..]);
        let node = edit.node;
        self.doc.set_value(node, &new);
        self.field_changed();
    }

    pub(super) fn field_changed(&mut self) {
        self.restyle = true;
        self.stale = Stale::Layout;
        self.follow_caret();
    }

    /// Deletes what is selected, or else as far as a move would go.
    pub fn delete(&mut self, how: Move) -> bool {
        let Some(edit) = &self.edit else { return false };
        if !self.doc.is_editable(edit.node) {
            return false;
        }
        let (mut from, mut to) = (edit.anchor.min(edit.caret), edit.anchor.max(edit.caret));
        if from == to {
            let end = self.destination(how);
            (from, to) = (from.min(end), to.max(end));
        }
        if from == to {
            return false;
        }
        self.replace(from, to, "", false);
        true
    }

    /// Takes back the last change, or a taking back.
    pub fn undo(&mut self, again: bool) -> bool {
        let Some(edit) = &mut self.edit else { return false };
        let now = (self.doc.value(edit.node), edit.caret);
        let (from, to) = if again { (&mut edit.redo, &mut edit.undo) } else { (&mut edit.undo, &mut edit.redo) };
        let Some((value, caret)) = from.pop() else { return false };
        to.push(now);
        (edit.caret, edit.anchor, edit.typing) = (caret.min(value.len()), caret.min(value.len()), false);
        let node = edit.node;
        self.doc.set_value(node, &value);
        self.field_changed();
        true
    }

    /// Where a move leads from the cursor.
    fn destination(&self, how: Move) -> usize {
        let Some(edit) = &self.edit else { return 0 };
        let value = self.doc.value(edit.node);
        let hidden = self.doc.control(edit.node) == Some(Control::Password);
        let at = edit.caret;
        match how {
            Move::Left => before(&value, at),
            Move::Right => after(&value, at),
            // The words of a password are nobody's business.
            Move::WordLeft if !hidden => word_before(&value, at),
            Move::WordRight if !hidden => word_after(&value, at),
            Move::Start | Move::WordLeft => 0,
            Move::End | Move::WordRight => value.len(),
            Move::LineStart | Move::LineEnd | Move::Up | Move::Down => {
                let shown = self.doc.shown_value(edit.node);
                let place = carry(&value, &shown, at);
                let rows = self.rows(edit.node);
                let Some(here) = rows.iter().rposition(|r| r.start <= place) else { return at };
                let end_of = |i: usize| {
                    let wrapped = rows.get(i + 1).is_some_and(|next| next.start == rows[i].end);
                    if wrapped { super::fields::before(&shown, rows[i].end).max(rows[i].start) } else { rows[i].end }
                };
                let to = match how {
                    Move::LineStart => rows[here].start,
                    Move::LineEnd => end_of(here),
                    Move::Up if here == 0 => 0,
                    Move::Down if here + 1 == rows.len() => shown.len(),
                    _ => {
                        let x = edit.column.unwrap_or_else(|| self.across(edit.node, &rows[here], place));
                        let next = if how == Move::Up { here - 1 } else { here + 1 };
                        self.nearest(&rows[next], x).min(end_of(next))
                    }
                };
                carry(&shown, &value, to)
            }
        }
    }

    /// Moves the cursor in a field.
    pub fn move_caret(&mut self, how: Move, extend: bool) {
        self.update();
        let Some(edit) = &self.edit else { return };
        let vertical = matches!(how, Move::Up | Move::Down);
        let column = if vertical { edit.column.or_else(|| self.caret_place(edit).map(|r| r.x)) } else { None };
        let selected = edit.anchor != edit.caret;
        let to = match how {
            Move::Left if selected && !extend => edit.anchor.min(edit.caret),
            Move::Right if selected && !extend => edit.anchor.max(edit.caret),
            _ => self.destination(how),
        };
        let edit = self.edit.as_mut().unwrap();
        (edit.caret, edit.column, edit.typing) = (to, column, false);
        if !extend {
            edit.anchor = to;
        }
        self.follow_caret();
    }

    pub(super) fn select_field(&mut self) -> bool {
        let Some(edit) = &mut self.edit else { return false };
        (edit.anchor, edit.caret) = (0, self.doc.value(edit.node).len());
        true
    }

    /// Whether Enter begins a new line where the cursor is.
    pub fn takes_lines(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| self.doc.control(e.node) == Some(Control::Area))
    }

    // Pressing things

    /// What a click at a place in the window is for: the innermost thing that does something.
    pub fn target_at(&self, (x, y): (f32, f32)) -> Option<NodeId> {
        self.target_of(self.list.hit(x, y, self.scroll)?.node?)
    }

    pub(super) fn target_of(&self, node: NodeId) -> Option<NodeId> {
        self.doc.shown_ancestors(node).find(|&n| {
            let element = self.doc.element(n);
            match self.doc.name(n) {
                "a" | "area" => element.is_some_and(|e| e.attr("href").is_some()),
                "label" | "input" | "button" | "select" | "textarea" | "option" => true,
                // Only the first one, and only of its own parent.
                "summary" => self.doc.parent(n).is_some_and(|p| self.doc.name(p) == "details"),
                _ => false,
            }
        })
    }

    /// Does what a click on an element does, or Enter and Space.
    pub fn activate(&mut self, node: NodeId) -> Action {
        if self.doc.is_disabled(node) {
            return Action::Nothing;
        }
        match self.doc.name(node) {
            "a" | "area" => {
                let url = self.doc.attr(node, "href").and_then(|href| self.base.join(href.trim()));
                let to = self.doc.attr(node, "target").or_else(|| self.usual_target()).unwrap_or("").trim().to_string();
                let save = self.doc.attr(node, "download").map(str::to_string);
                return url.map_or(Action::Nothing, |url| {
                    // Others decide themselves what is to be saved of theirs.
                    let save = save.filter(|_| url.scheme == "data" || url.origin() == self.url.origin());
                    Action::Go(Visit { own: to.eq_ignore_ascii_case("_blank"), to, save, ..Visit::to(url) })
                });
            }
            "summary" => {
                if let Some(details) = self.doc.parent(node) {
                    self.toggle_attribute(details, "open");
                }
                return Action::Nothing;
            }
            "label" => {
                let Some(control) = self.doc.labelled(node) else { return Action::Nothing };
                self.focus(Some(control), false);
                return match self.doc.control(control) {
                    Some(c) if c.is_text() || c == Control::Select => Action::Nothing,
                    _ => self.activate(control),
                };
            }
            "option" => {
                let several = self.doc.ancestors(node).any(|n| self.doc.name(n) == "select" && self.doc.attr(n, "multiple").is_some());
                let on = !several || !self.doc.is_checked(node);
                self.choose(node, on);
                return Action::Nothing;
            }
            _ => {}
        }
        match self.doc.control(node) {
            Some(Control::Checkbox) => {
                let on = !self.doc.is_checked(node);
                self.choose(node, on);
            }
            Some(Control::Radio) => self.choose(node, true),
            Some(Control::Select) if !self.doc.is_list(node) => return Action::Menu(node),
            Some(Control::File) => return Action::Files(node),
            Some(Control::Submit) => {
                if let Some(form) = self.doc.form_of(node) {
                    return self.submit(form, Some(node));
                }
            }
            Some(Control::Reset) => {
                if let Some(form) = self.doc.form_of(node) {
                    self.reset_form(form);
                }
            }
            _ => {}
        }
        Action::Nothing
    }

    pub(super) fn reset_form(&mut self, form: NodeId) {
        self.doc.reset(form);
        if let Some(edit) = &mut self.edit {
            let end = self.doc.value(edit.node).len();
            (edit.anchor, edit.caret) = (end, end);
        }
        (self.restyle, self.stale) = (true, Stale::Layout);
    }

    /// Presses an element with the keyboard. With scripts, they decide what comes of it.
    pub fn press_key(&mut self, node: NodeId) -> Action {
        if !self.is_live() {
            return self.activate(node);
        }
        self.hook("press", &[dust_js::Value::Num(node.0 as f64)]);
        Action::Nothing
    }

    /// Someone picked an entry of a menu.
    pub fn pick(&mut self, option: NodeId) {
        self.choose(option, true);
        self.tell_choice(option);
    }

    fn toggle_attribute(&mut self, node: NodeId, name: &str) {
        if let dust_html::NodeData::Element(e) = &mut self.doc.node_mut(node).data {
            match e.attrs.iter().position(|(n, _)| n == name) {
                Some(at) => drop(e.attrs.remove(at)),
                None => e.attrs.push((name.to_string(), String::new())),
            }
        }
        (self.restyle, self.stale) = (true, Stale::Layout);
    }

    /// Ticks a box or selects an option.
    pub fn choose(&mut self, node: NodeId, on: bool) {
        self.doc.set_checked(node, on);
        (self.restyle, self.stale) = (true, Stale::Layout);
    }

    /// The entries of the menu of a `<select>`.
    pub fn choices(&self, select: NodeId) -> Vec<Choice> {
        let chosen = self.doc.selected_options(select);
        let nodes = self.doc.descendants(select).filter(|&n| matches!(self.doc.name(n), "option" | "optgroup") && self.doc.attr(n, "hidden").is_none());
        nodes
            .map(|n| match self.doc.name(n) {
                "option" => Choice { option: Some(n), label: self.doc.option_label(n), enabled: !self.doc.is_disabled(n), selected: chosen.contains(&n) },
                _ => Choice { option: None, label: self.doc.attr(n, "label").unwrap_or("").to_string(), enabled: false, selected: false },
            })
            .collect()
    }

    /// Goes from one option or radio button to the next. Says whether there is anything of the
    /// kind where the focus is.
    pub fn step_choice(&mut self, back: bool) -> bool {
        let Some(node) = self.doc.focus() else { return false };
        let (all, now) = match self.doc.control(node) {
            Some(Control::Select) => (self.doc.options(node), self.doc.selected_options(node).first().copied()),
            Some(Control::Radio) => (self.doc.radio_group(node), Some(node)),
            _ => return false,
        };
        let able: Vec<NodeId> = all.into_iter().filter(|&n| !self.doc.is_disabled(n)).collect();
        let here = now.and_then(|n| able.iter().position(|&a| a == n));
        let radio = self.doc.control(node) == Some(Control::Radio);
        let next = match (here, back) {
            (None, _) => 0,
            (Some(at), false) => if radio { (at + 1) % able.len() } else { (at + 1).min(able.len() - 1) },
            (Some(at), true) => if radio { (at + able.len() - 1) % able.len() } else { at.saturating_sub(1) },
        };
        if let Some(&next) = able.get(next) {
            self.pick(next);
            if radio {
                self.focus(Some(next), true);
            }
        }
        true
    }

    /// Goes to the next option that begins with a letter.
    pub fn find_choice(&mut self, letter: char) {
        let Some(select) = self.doc.focus().filter(|&n| self.doc.control(n) == Some(Control::Select)) else { return };
        let options = self.doc.options(select);
        let here = self.doc.selected_options(select).first().and_then(|n| options.iter().position(|o| o == n)).map_or(0, |i| i + 1);
        let fits = |&&n: &&NodeId| !self.doc.is_disabled(n) && self.doc.option_label(n).to_lowercase().starts_with(&letter.to_lowercase().to_string());
        let (before, after) = options.split_at(here.min(options.len()));
        if let Some(&next) = after.iter().find(fits).or_else(|| before.iter().find(fits)) {
            self.pick(next);
        }
    }

    /// What Enter does where the focus is.
    pub fn enter(&mut self) -> Action {
        let Some(node) = self.doc.focus() else { return Action::Nothing };
        let typed = self.doc.control(node).is_some_and(|c| c.is_text() || matches!(c, Control::Checkbox | Control::Radio));
        if !typed {
            return self.press_key(node);
        }
        let Some(form) = self.doc.form_of(node) else { return Action::Nothing };
        let controls = self.doc.controls(form);
        match controls.iter().copied().find(|&n| self.doc.control(n) == Some(Control::Submit)) {
            Some(button) => self.press_key(button),
            // With several fields and no button, Enter would come as a surprise.
            None if controls.iter().filter(|&&n| self.doc.control(n).is_some_and(Control::is_text)).count() > 1 => Action::Nothing,
            None if self.is_live() => {
                self.hook("submit", &[dust_js::Value::Num(form.0 as f64)]);
                Action::Nothing
            }
            None => self.submit(form, None),
        }
    }

    /// Sends a form, if everything is filled in.
    pub fn submit(&mut self, form: NodeId, by: Option<NodeId>) -> Action {
        if let Some(missing) = self.doc.first_invalid(form, by) {
            self.focus(Some(missing), true);
            return Action::Refused;
        }
        self.send(form, by)
    }

    pub(super) fn send(&mut self, form: NodeId, by: Option<NodeId>) -> Action {
        if !self.limits().forms {
            return Action::Nothing;
        }
        let submission = self.doc.submission(form, by);
        let to = Some(submission.target.as_str()).filter(|t| !t.is_empty()).or_else(|| self.usual_target()).unwrap_or("").to_string();
        let url = if submission.action.is_empty() { Some(Url { fragment: None, ..self.url.clone() }) } else { self.base.join(&submission.action) };
        let Some(mut url) = url.filter(|u| may_load(&self.url, u) && u.scheme != "data") else { return Action::Nothing };
        let mut post = None;
        if submission.post && matches!(url.scheme.as_str(), "http" | "https") {
            match submission.body() {
                Ok(body) => post = Some(body),
                Err(why) => {
                    self.log("error", format!("The form was not sent, since a file could not be read: {why}."));
                    return Action::Refused;
                }
            }
        } else if url.scheme != "about" {
            url.query = Some(submission.query());
        }
        Action::Go(Visit { url, own: to.eq_ignore_ascii_case("_blank"), to, post, save: None })
    }

    /// Where links lead that say nothing about it.
    fn usual_target(&self) -> Option<&str> {
        self.doc.descendants(Document::ROOT).filter(|&n| self.doc.name(n) == "base").find_map(|n| self.doc.attr(n, "target"))
    }
}

#[cfg(test)]
#[path = "fields_tests.rs"]
mod tests;
