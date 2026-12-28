//! What to draw, and in what order.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use dust_css::{
    BackgroundImage, BackgroundSize, Border, Color, ComputedStyle, Cursor, Decoration, Display, Gradient, Length, ObjectFit, Overflow, Position, Shadow,
    Sides,
};
use dust_html::NodeId;
use dust_layout::{BoxId, Font, LayoutBox, LayoutTree, Rect, TextFragment};
use dust_svg::{Transform, turn_of};

pub type Radii = [f32; 4];

#[derive(Clone, Debug)]
pub enum Command {
    Rect { rect: Rect, radii: Radii, color: Color },
    Gradient { rect: Rect, radii: Radii, gradient: Gradient },
    /// An image in `place`, repeated over `rect` when `tiled`, and cut off at its edges.
    Image { key: String, rect: Rect, radii: Radii, place: Rect, tiled: bool },
    Border { rect: Rect, radii: Radii, border: Sides<Border> },
    Shadow { rect: Rect, radii: Radii, shadow: Shadow },
    /// One of [`DisplayList::texts`].
    Text(usize),
    PushClip { rect: Rect, radii: Radii },
    PopClip,
    /// What follows is drawn as one, within `rect`, and then laid over the rest.
    PushOpacity { rect: Rect, opacity: f32 },
    PopOpacity,
    /// What follows is seen only where these, laid over each other, are not transparent.
    PushMask { rect: Rect, mask: Vec<Command> },
    PopMask,
    /// The page that an element has in it, in its own place.
    Frame { node: NodeId, rect: Rect },
    /// What follows stays in place while the page scrolls.
    PushFixed,
    PopFixed,
    /// What follows is turned or stretched.
    PushTransform(Transform),
    PopTransform,
}

#[derive(Clone, Debug)]
pub struct TextItem {
    pub node: Option<NodeId>,
    /// Where the node comes in the document.
    pub order: usize,
    pub start: usize,
    pub text: String,
    pub rect: Rect,
    pub baseline: f32,
    pub font: Rc<Font>,
    pub color: Color,
    pub decoration: Decoration,
    /// Text with the same number is in one block; between blocks, copied text has a line feed.
    pub block: usize,
    /// How many line breaks the page asks for between this and the text before it.
    pub breaks: usize,
    pub fixed: bool,
    /// From `rect` to the page, if that is not the same.
    pub turn: Turn,
    /// It is what someone typed, and not part of the text of the page.
    pub field: bool,
}

/// A place in the text of the page: a text node, and how many bytes into its shown text.
pub type TextPosition = (NodeId, usize);

/// From one place to a later one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Selection {
    pub start: TextPosition,
    pub end: TextPosition,
    /// Where the two nodes come in the document.
    pub order: (usize, usize),
}

/// The area that a shadow may darken.
pub(crate) fn shadow_reach(rect: &Rect, shadow: &Shadow) -> Rect {
    let reach = shadow.blur + shadow.spread.max(0.0);
    Rect::new(rect.x + shadow.x - reach, rect.y + shadow.y - reach, rect.width + 2.0 * reach, rect.height + 2.0 * reach)
}

impl TextItem {
    /// The area that its letters may be in. They can reach out of their box, slanted ones above all.
    pub(crate) fn reach(&self) -> Rect {
        let r = &self.rect;
        Rect::new(r.x - r.height, r.y - r.height, r.width + 2.0 * r.height, 3.0 * r.height)
    }

    /// The part of this text that is selected.
    pub fn selected(&self, selection: &Selection) -> Option<Range<usize>> {
        let node = self.node?;
        if self.field && (selection.start.0 != node || selection.end.0 != node) {
            return None;
        }
        let cut = |at: usize, offset: usize| match at.cmp(&self.order) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Greater => self.text.len(),
            std::cmp::Ordering::Equal => {
                let mut offset = offset.saturating_sub(self.start).min(self.text.len());
                while !self.text.is_char_boundary(offset) {
                    offset -= 1;
                }
                offset
            }
        };
        let range = cut(selection.order.0, selection.start.1)..cut(selection.order.1, selection.end.1);
        (range.start < range.end).then_some(range)
    }
}

/// Somewhere on the page that the mouse can be over.
#[derive(Clone, Debug)]
pub struct Hit {
    /// Only what can be seen of it.
    pub rect: Rect,
    pub node: Option<NodeId>,
    /// One of [`DisplayList::texts`].
    pub text: Option<usize>,
    pub cursor: Cursor,
    pub fixed: bool,
    pub turn: Turn,
}

/// An element with a scrolling of its own.
#[derive(Clone, Debug)]
pub struct Scroller {
    pub node: NodeId,
    pub rect: Rect,
    pub content: (f32, f32),
    pub fixed: bool,
    pub turn: Turn,
}

/// An element with another page in it.
#[derive(Clone, Debug)]
pub struct Opening {
    pub node: NodeId,
    pub rect: Rect,
    pub fixed: bool,
    pub turn: Turn,
}

/// Some if something is not only moved.
pub type Turn = Option<Rc<Transform>>;

/// The smallest upright rectangle around one that was turned.
pub fn turned(r: &Rect, by: &Transform) -> Rect {
    let corners = [(r.x, r.y), (r.right(), r.y), (r.x, r.bottom()), (r.right(), r.bottom())].map(|p| by.apply(p));
    let (x, y) = corners.iter().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.0), a.1.min(p.1)));
    let (right, bottom) = corners.iter().fold((f32::MIN, f32::MIN), |a, p| (a.0.max(p.0), a.1.max(p.1)));
    Rect::new(x, y, right - x, bottom - y)
}

/// Things in the list know where they are in their own terms. These are for the window, when the
/// page is scrolled.
macro_rules! placed {
    ($($name:ty)*) => { $(
        impl $name {
            /// The area in the window that it is in.
            pub fn place(&self, scroll: (f32, f32)) -> Rect {
                let rect = self.turn.as_ref().map_or(self.rect, |t| turned(&self.rect, t));
                if self.fixed { rect } else { rect.moved(-scroll.0, -scroll.1) }
            }

            /// A place in the window, in the terms of `rect`.
            pub fn inside(&self, (x, y): (f32, f32), scroll: (f32, f32)) -> Option<(f32, f32)> {
                let at = if self.fixed { (x, y) } else { (x + scroll.0, y + scroll.1) };
                match &self.turn {
                    Some(turn) => turn.inverse().map(|t| t.apply(at)),
                    None => Some(at),
                }
            }

            pub fn contains(&self, at: (f32, f32), scroll: (f32, f32)) -> bool {
                self.inside(at, scroll).is_some_and(|(x, y)| self.rect.contains(x, y))
            }
        }
    )* };
}

placed!(TextItem Hit Scroller Opening);

#[derive(Clone, Debug, Default)]
pub struct DisplayList {
    pub commands: Vec<Command>,
    pub texts: Vec<TextItem>,
    /// Later ones lie over earlier ones.
    pub hits: Vec<Hit>,
    pub scrollers: Vec<Scroller>,
    /// Where other pages are seen.
    pub openings: Vec<Opening>,
    /// How far elements with `position: sticky` were moved to stay in view. Those that could be
    /// moved are here too, so that one knows whether scrolling changes the list.
    pub stuck: HashMap<NodeId, (f32, f32)>,
    pub width: f32,
    pub height: f32,
}

/// What drawing depends on besides the layout.
pub struct PaintInput<'a> {
    /// The key of the image an `<img>` shows.
    pub image_of: &'a dyn Fn(NodeId) -> Option<String>,
    /// Whether an element has another page in it.
    pub frame_of: &'a dyn Fn(NodeId) -> bool,
    /// How large the image with a key is, once it is there.
    pub image_size: &'a dyn Fn(&str) -> Option<ImageSize>,
    /// How far elements with a scrolling of their own are scrolled.
    pub scrolled: &'a dyn Fn(NodeId) -> (f32, f32),
    /// The part of the page that can be seen.
    pub view: Rect,
    /// What a ticked box or a menu shows, and whether an element is a field with text in it.
    /// An image that goes over something with an image of its own, for a box of that size.
    pub over: &'a dyn Fn(NodeId, (f32, f32)) -> Option<String>,
    pub mark_of: &'a dyn Fn(NodeId) -> Option<Mark>,
    /// Where a node comes in the document; ids say nothing about that once scripts add nodes.
    pub order_of: &'a dyn Fn(NodeId) -> usize,
}

/// Small drawings that fields are marked with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Check,
    Dot,
    Arrow,
    /// Nothing is drawn, but the text inside can be edited.
    Text,
}

impl Mark {
    /// The key under which the drawing is asked for.
    pub fn key(self) -> &'static str {
        match self {
            Mark::Check => "#mark-check",
            Mark::Dot => "#mark-dot",
            Mark::Arrow => "#mark-arrow",
            Mark::Text => "",
        }
    }
}

/// The size of an image in CSS pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ImageSize {
    pub width: f32,
    pub height: f32,
    /// Not so for drawings that have only a shape; they are as large as there is room.
    pub fixed: bool,
}

impl ImageSize {
    pub fn fixed(width: f32, height: f32) -> Self {
        Self { width, height, fixed: true }
    }
}

impl DisplayList {
    pub fn new(tree: &LayoutTree, input: &PaintInput) -> Self {
        let list = DisplayList { width: tree.width, height: tree.height, ..DisplayList::default() };
        let mut painter = Painter { tree, input, list, clips: vec![EVERYTHING], turns: vec![None], fixed: 0, canvas: None, block: 0 };
        painter.canvas();
        painter.stack(&Deferred { z: (0, true), id: tree.root, x: 0.0, y: 0.0, clips: Vec::new(), walls: Walls { port: input.view, room: EVERYTHING } }, true);
        painter.list
    }

    /// What is at a place in the window, when the page is scrolled by `scroll`.
    pub fn hit(&self, x: f32, y: f32, scroll: (f32, f32)) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| h.contains((x, y), scroll))
    }

    /// The selected text, as it goes to the clipboard.
    pub fn selected_text(&self, selection: &Selection) -> String {
        let mut parts: Vec<(&TextItem, Range<usize>)> = self.texts.iter().filter_map(|t| Some((t, t.selected(selection)?))).collect();
        parts.sort_by_key(|(t, _)| (t.order, t.start));
        let mut out = String::new();
        let mut last: Option<(&TextItem, usize)> = None;
        for (item, range) in parts {
            if let Some((before, end)) = last {
                let new_line = item.rect.y >= before.rect.bottom() - 1.0;
                if item.block != before.block {
                    out.push('\n');
                } else if item.breaks > 0 {
                    out.extend(std::iter::repeat_n('\n', item.breaks));
                } else if new_line && !out.ends_with(char::is_whitespace) && (item.node, item.start) != (before.node, end) {
                    // The space where the line was wrapped; without one, a long word was cut.
                    out.push(' ');
                }
            }
            out.push_str(&item.text[range]);
            last = Some((item, item.start + item.text.len()));
        }
        out.replace('\u{a0}', " ")
    }
}

pub(crate) const EVERYTHING: Rect = Rect { x: -1e7, y: -1e7, width: 2e7, height: 2e7 };

/// A box that is drawn later than its place in the tree, because it lies above or below.
struct Deferred {
    /// With the same number, floats lie below everything that is positioned.
    z: (i32, bool),
    id: BoxId,
    /// The place of its parent.
    x: f32,
    y: f32,
    /// What cuts it off, since the box that all of this is sorted within.
    clips: Vec<(Rect, Radii)>,
    walls: Walls,
}

/// What keeps something with `position: sticky` in its place.
#[derive(Clone, Copy)]
struct Walls {
    /// The part of the page, or of what scrolls around it, where it wants to stay.
    port: Rect,
    /// The inside of the box around it, which it can't leave.
    room: Rect,
}

/// The images of a background or a mask.
struct Layers<'a> {
    images: &'a [BackgroundImage],
    sizes: &'a [BackgroundSize],
    positions: &'a [(Length, Length)],
    repeats: &'a [(bool, bool)],
}

struct Painter<'a> {
    tree: &'a LayoutTree,
    input: &'a PaintInput<'a>,
    list: DisplayList,
    /// What can be seen at all, innermost last.
    clips: Vec<Rect>,
    turns: Vec<Turn>,
    fixed: usize,
    /// The element whose background went to the whole window.
    canvas: Option<NodeId>,
    block: usize,
}

/// Where the walk is that looks for boxes drawn later.
#[derive(Clone)]
struct Walk {
    clips: Vec<(Rect, Radii)>,
    scrolled: (f32, f32),
    walls: Walls,
}

/// Whether everything inside is sorted within this box, and not among what is outside.
fn is_context(style: &ComputedStyle) -> bool {
    ((style.is_positioned() || style.ranked) && style.z_index.is_some()) || style.is_moved() || style.opacity < 1.0 || style.is_masked() || matches!(style.position, Position::Fixed | Position::Sticky)
}

fn is_deferred(style: &ComputedStyle) -> bool {
    style.is_positioned() || style.ranked || style.is_moved() || style.opacity < 1.0 || style.is_masked() || style.is_float()
}

/// How far a box moves to stay where it can be seen.
fn stick(b: &LayoutBox, at: Rect, walls: &Walls) -> (f32, f32) {
    let (port, room, inset) = (&walls.port, &walls.room, &b.style.inset);
    let axis = |start: Option<f32>, end: Option<f32>, from: f32, to: f32, port: (f32, f32), room: (f32, f32)| {
        let mut by = 0.0f32;
        if let Some(end) = end {
            by = (port.1 - end - to).min(0.0).max((room.0 - from).min(0.0));
        }
        // Where both can't be had, the beginning is what one wants to see.
        if let Some(start) = start {
            by = by.max((port.0 + start - from).min((room.1 - to).max(0.0)));
        }
        by
    };
    let margin = &b.margin;
    (
        axis(inset.left.resolve(port.width), inset.right.resolve(port.width), at.x, at.right(), (port.x, port.right()), (room.x + margin.left, room.right() - margin.right)),
        axis(inset.top.resolve(port.height), inset.bottom.resolve(port.height), at.y, at.bottom(), (port.y, port.bottom()), (room.y + margin.top, room.bottom() - margin.bottom)),
    )
}

/// Corners in pixels, made smaller together when they would overlap.
fn radii(style: &ComputedStyle, rect: &Rect) -> Radii {
    let base = rect.width.min(rect.height);
    let r: Radii = std::array::from_fn(|i| style.radius[i].or_zero(if style.radius[i].has_percent() { base } else { rect.width }).max(0.0));
    let fit = |sum: f32, side: f32| if sum > side { side / sum } else { 1.0 };
    let scale = fit(r[0] + r[1], rect.width).min(fit(r[2] + r[3], rect.width)).min(fit(r[1] + r[2], rect.height)).min(fit(r[3] + r[0], rect.height));
    r.map(|r| r * scale)
}

fn inner_radii(outer: Radii, border: &Sides<f32>) -> Radii {
    [
        (outer[0] - border.left.max(border.top)).max(0.0),
        (outer[1] - border.right.max(border.top)).max(0.0),
        (outer[2] - border.right.max(border.bottom)).max(0.0),
        (outer[3] - border.left.max(border.bottom)).max(0.0),
    ]
}

impl Painter<'_> {
    fn push(&mut self, command: Command) {
        self.list.commands.push(command);
    }

    fn push_clip(&mut self, rect: Rect, radii: Radii) {
        self.clips.push(self.clips.last().unwrap().intersect(&rect));
        self.push(Command::PushClip { rect, radii });
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
        self.push(Command::PopClip);
    }

    fn turn(&self) -> Turn {
        self.turns.last().unwrap().clone()
    }

    fn hit(&mut self, rect: Rect, node: Option<NodeId>, text: Option<usize>, style: &ComputedStyle) {
        let rect = rect.intersect(self.clips.last().unwrap());
        if rect.width > 0.0 && rect.height > 0.0 && !style.untouchable {
            self.list.hits.push(Hit { rect, node, text, cursor: style.cursor, fixed: self.fixed > 0, turn: self.turn() });
        }
    }

    /// The background of `<html>`, or else that of `<body>`, fills all of the window.
    fn canvas(&mut self) {
        let tree = self.tree;
        let root = tree.get(tree.root);
        let has_background = |b: &LayoutBox| b.style.background_color.a > 0 || !b.style.background_image.is_empty();
        let from = std::iter::once(root).chain(root.children.iter().map(|&c| tree.get(c))).find(|b| has_background(b));
        if let Some(b) = from {
            let (rect, style) = (Rect::new(0.0, 0.0, tree.width, tree.height), b.style.clone());
            self.background(&style, rect, rect, [0.0; 4]);
            self.canvas = b.node;
        }
    }

    /// Draws a box together with everything that is sorted within it.
    fn stack(&mut self, item: &Deferred, context: bool) {
        let b = self.tree.get(item.id);
        let style = b.style.clone();
        let page = b.rect.moved(item.x, item.y);
        let turns = style.is_moved() && style.shift(page.width, page.height).is_none();
        let turn = turns.then(|| turn_of(&style, [page.x, page.y, page.width, page.height]));
        // What is made infinitely thin can't be seen.
        let back = turn.map(|t| t.inverse());
        if back == Some(None) {
            return;
        }
        for (rect, radii) in &item.clips {
            self.push_clip(*rect, *radii);
        }
        let fixed = style.position == Position::Fixed;
        if fixed {
            self.fixed += 1;
            self.push(Command::PushFixed);
            self.clips.push(EVERYTHING);
            self.turns.push(None);
        }
        if let (Some(turn), Some(Some(back))) = (turn, back) {
            self.push(Command::PushTransform(turn));
            self.clips.push(turned(self.clips.last().unwrap(), &back));
            let all = self.turn().map_or(turn, |t| turn.then(&t));
            self.turns.push(Some(Rc::new(all)));
        }
        let group = self.list.commands.len();
        if style.opacity < 1.0 {
            self.push(Command::PushOpacity { rect: EVERYTHING, opacity: style.opacity });
        }
        let masked = style.is_masked();
        if masked {
            let mask = self.mask(&style, page);
            self.push(Command::PushMask { rect: page, mask });
        }
        self.decorate(b, page);
        if context {
            let mut found = Vec::new();
            let here = Walk { clips: Vec::new(), scrolled: (0.0, 0.0), walls: item.walls };
            self.collect(item.id, page, &here, &here, &mut found);
            found.sort_by_key(|d| d.z);
            let above = found.partition_point(|d| d.z.0 < 0);
            for d in &found[..above] {
                self.deferred(d);
            }
            self.content(item.id, page);
            for d in &found[above..] {
                self.deferred(d);
            }
        } else {
            self.content(item.id, page);
        }
        if masked {
            self.push(Command::PopMask);
        }
        if style.opacity < 1.0 {
            let rect = self.reach(group + 1);
            self.list.commands[group] = Command::PushOpacity { rect, opacity: style.opacity };
            self.push(Command::PopOpacity);
        }
        if turn.is_some() {
            self.turns.pop();
            self.clips.pop();
            self.push(Command::PopTransform);
        }
        if fixed {
            self.clips.pop();
            self.turns.pop();
            self.push(Command::PopFixed);
            self.fixed -= 1;
        }
        for _ in &item.clips {
            self.pop_clip();
        }
    }

    /// The area that the commands from one on draw in.
    fn reach(&self, from: usize) -> Rect {
        let mut all: Option<Rect> = None;
        for command in &self.list.commands[from..] {
            let rect = match command {
                Command::PushFixed | Command::PushTransform(_) => return EVERYTHING,
                Command::Text(index) => self.list.texts[*index].reach(),
                Command::Shadow { rect, shadow, .. } => shadow_reach(rect, shadow),
                Command::Rect { rect, .. } | Command::Gradient { rect, .. } | Command::Image { rect, .. } | Command::Border { rect, .. } | Command::Frame { rect, .. } => *rect,
                _ => continue,
            };
            all = Some(all.map_or(rect, |a| {
                let (x, y) = (a.x.min(rect.x), a.y.min(rect.y));
                Rect::new(x, y, a.right().max(rect.right()) - x, a.bottom().max(rect.bottom()) - y)
            }));
        }
        all.unwrap_or_default()
    }

    fn deferred(&mut self, item: &Deferred) {
        self.stack(item, is_context(&self.tree.get(item.id).style));
    }

    /// Finds the boxes in `id` that are drawn before or after everything else. `around` is how
    /// things were at the nearest positioned box, since that is what absolute ones hang on.
    fn collect(&mut self, id: BoxId, page: Rect, here: &Walk, around: &Walk, out: &mut Vec<Deferred>) {
        let tree = self.tree;
        let b = tree.get(id);
        let mut inner = here.clone();
        let mut origin = page;
        if b.style.clips() {
            inner.clips.push((page.inside(&b.border), inner_radii(radii(&b.style, &page), &b.border)));
            let (x, y) = self.scroll_of(b);
            origin = page.moved(-x, -y);
            inner.scrolled = (inner.scrolled.0 + x, inner.scrolled.1 + y);
            // What the page and its body cut off is cut off by the window.
            let whole = id == tree.root || tree.get(tree.root).children.contains(&id);
            if !whole || b.content_size.1 > page.height + 1.0 && b.style.overflow_y == Overflow::Scroll {
                inner.walls.port = page.inside(&b.border).inside(&b.padding);
            }
        }
        // Cells of a table move in the table, not in their row.
        if !matches!(b.style.display, Display::TableRow | Display::TableRowGroup) {
            let (width, height) = (b.content_size.0.max(page.width - b.border.left - b.border.right), b.content_size.1.max(page.height - b.border.top - b.border.bottom));
            let all = if b.style.clips() { Rect::new(origin.x + b.border.left, origin.y + b.border.top, width, height) } else { page.inside(&b.border) };
            inner.walls.room = all.inside(&b.padding);
        }
        let around = if b.style.is_positioned() || b.style.is_moved() { &inner } else { around };
        for &child in &b.children {
            let c = self.tree.get(child);
            let mut place = origin;
            let mut walk = inner.clone();
            if c.style.position == Position::Absolute {
                // Boxes in between don't scroll it or cut it off.
                place = origin.moved(inner.scrolled.0 - around.scrolled.0, inner.scrolled.1 - around.scrolled.1);
                walk = around.clone();
            } else if c.style.position == Position::Fixed {
                place = origin.moved(inner.scrolled.0, inner.scrolled.1);
                let view = Rect::new(0.0, 0.0, self.input.view.width, self.input.view.height);
                walk = Walk { clips: Vec::new(), scrolled: (0.0, 0.0), walls: Walls { port: view, ..inner.walls } };
            } else if c.style.position == Position::Sticky {
                let (x, y) = stick(c, c.rect.moved(place.x, place.y), &inner.walls);
                place = place.moved(x, y);
                if let Some(node) = c.node {
                    self.list.stuck.insert(node, (x, y));
                }
            }
            if is_deferred(&c.style) {
                let z = if c.style.is_positioned() || c.style.ranked || c.style.is_moved() { c.style.z_index.unwrap_or(0) } else { 0 };
                let raised = c.style.is_positioned() || c.style.ranked || c.style.is_moved() || c.style.opacity < 1.0 || c.style.is_masked();
                out.push(Deferred { z: (z, raised), id: child, x: place.x, y: place.y, clips: walk.clips.clone(), walls: walk.walls });
                if is_context(&c.style) {
                    continue;
                }
            }
            self.collect(child, c.rect.moved(place.x, place.y), &walk, around, out);
        }
    }

    fn scroll_of(&self, b: &LayoutBox) -> (f32, f32) {
        match b.node {
            Some(node) if b.style.overflow_x == Overflow::Scroll || b.style.overflow_y == Overflow::Scroll => (self.input.scrolled)(node),
            _ => (0.0, 0.0),
        }
    }

    /// The box itself: shadow, background, border.
    fn decorate(&mut self, b: &LayoutBox, page: Rect) {
        if !b.style.visible {
            return;
        }
        let style = &b.style;
        for behind in &b.behind {
            self.background(behind, page, page, [0.0; 4]);
        }
        self.hit(page, b.node, None, style);
        let corners = radii(style, &page);
        for shadow in style.shadows.iter().rev() {
            self.push(Command::Shadow { rect: page, radii: corners, shadow: *shadow });
        }
        if b.node.is_none() || b.node != self.canvas {
            self.background(style, page, page.inside(&b.border), corners);
        }
        self.border(style, page, corners);
        self.mark(b, page);
        if b.is_replaced() {
            self.replaced(b, page);
        }
    }

    fn mark(&mut self, b: &LayoutBox, page: Rect) {
        let Some(mark) = b.node.and_then(|n| (self.input.mark_of)(n)).filter(|m| *m != Mark::Text && !b.style.plain) else { return };
        let place = match mark {
            Mark::Arrow => Rect::new(page.right() - b.border.right - 16.0, page.y + (page.height - 10.0) / 2.0, 10.0, 10.0),
            _ => {
                let side = page.width.min(page.height);
                Rect::new(page.x + (page.width - side) / 2.0, page.y + (page.height - side) / 2.0, side, side)
            }
        };
        self.push(Command::Image { key: mark.key().into(), rect: place, radii: [0.0; 4], place, tiled: false });
    }

    fn border(&mut self, style: &ComputedStyle, rect: Rect, radii: Radii) {
        let b = &style.border;
        if [b.top, b.right, b.bottom, b.left].iter().any(|s| s.width > 0.0 && s.color.a > 0) {
            self.push(Command::Border { rect, radii, border: *b });
        }
    }

    fn background(&mut self, style: &ComputedStyle, rect: Rect, origin: Rect, radii: Radii) {
        if style.background_color.a > 0 {
            self.push(Command::Rect { rect, radii, color: style.background_color });
        }
        let layers = Layers { images: &style.background_image, sizes: &style.background_size, positions: &style.background_position, repeats: &style.background_repeat };
        self.layers(&layers, rect, origin, radii);
    }

    /// What a mask is made of.
    fn mask(&mut self, style: &ComputedStyle, rect: Rect) -> Vec<Command> {
        let from = self.list.commands.len();
        let layers = Layers { images: &style.mask_image, sizes: &style.mask_size, positions: &style.mask_position, repeats: &style.mask_repeat };
        self.layers(&layers, rect, rect, [0.0; 4]);
        self.list.commands.split_off(from)
    }

    /// Images on top of each other, the first one uppermost.
    fn layers(&mut self, layers: &Layers, rect: Rect, origin: Rect, radii: Radii) {
        fn nth<T: Clone>(list: &[T], i: usize, or: T) -> T {
            if list.is_empty() { or } else { list[i % list.len()].clone() }
        }
        for (i, image) in layers.images.iter().enumerate().rev() {
            let own = match image {
                BackgroundImage::None => continue,
                BackgroundImage::Gradient(_) => None,
                BackgroundImage::Url(url) => match (self.input.image_size)(url) {
                    Some(size) if size.width > 0.0 && size.height > 0.0 => {
                        let grow = if size.fixed { 1.0 } else { (origin.width / size.width).min(origin.height / size.height) };
                        Some((size.width * grow, size.height * grow))
                    }
                    _ => continue,
                },
            };
            let (width, height) = match nth(layers.sizes, i, BackgroundSize::Size(Length::Auto, Length::Auto)) {
                BackgroundSize::Cover | BackgroundSize::Contain if own.is_none() => (origin.width, origin.height),
                size @ (BackgroundSize::Cover | BackgroundSize::Contain) => {
                    let (w, h) = own.unwrap();
                    let (a, b) = (origin.width / w, origin.height / h);
                    let scale = if size == BackgroundSize::Cover { a.max(b) } else { a.min(b) };
                    (w * scale, h * scale)
                }
                BackgroundSize::Size(w, h) => {
                    let (natural_w, natural_h) = own.unwrap_or((origin.width, origin.height));
                    match (w.resolve(origin.width), h.resolve(origin.height)) {
                        (Some(w), Some(h)) => (w, h),
                        (Some(w), None) => (w, if own.is_some() { w * natural_h / natural_w } else { natural_h }),
                        (None, Some(h)) => (if own.is_some() { h * natural_w / natural_h } else { natural_w }, h),
                        (None, None) => (natural_w, natural_h),
                    }
                }
            };
            if width < 0.5 || height < 0.5 {
                continue;
            }
            let (x, y) = nth(layers.positions, i, (Length::ZERO, Length::ZERO));
            let place = Rect::new(origin.x + x.or_zero(origin.width - width), origin.y + y.or_zero(origin.height - height), width, height);
            let (across, down) = nth(layers.repeats, i, (true, true));
            // Without repeating in a direction, it is cut off at its own edges there.
            let mut area = rect;
            if !across {
                (area.x, area.width) = { let r = area.intersect(&Rect { y: area.y, height: area.height, ..place }); (r.x, r.width) };
            }
            if !down {
                (area.y, area.height) = { let r = area.intersect(&Rect { x: area.x, width: area.width, ..place }); (r.y, r.height) };
            }
            if area.width <= 0.0 || area.height <= 0.0 {
                continue;
            }
            let radii = if area == rect { radii } else { [0.0; 4] };
            match image {
                BackgroundImage::Gradient(gradient) => {
                    // Small gradients are repeated by hand, within reason.
                    let columns = if across { ((area.width / width).ceil() as usize + 1).min(100) } else { 1 };
                    let rows = if down { ((area.height / height).ceil() as usize + 1).min(100) } else { 1 };
                    let covers = place.x <= area.x && place.y <= area.y && place.right() >= area.right() - 0.5 && place.bottom() >= area.bottom() - 0.5;
                    if covers {
                        self.push(Command::Gradient { rect: area, radii, gradient: gradient.clone() });
                        continue;
                    }
                    self.push_clip(area, radii);
                    let first_x = if across { place.x - ((place.x - area.x) / width).ceil() * width } else { place.x };
                    let first_y = if down { place.y - ((place.y - area.y) / height).ceil() * height } else { place.y };
                    for row in 0..rows {
                        for column in 0..columns {
                            let rect = Rect::new(first_x + column as f32 * width, first_y + row as f32 * height, width, height);
                            self.push(Command::Gradient { rect, radii: [0.0; 4], gradient: gradient.clone() });
                        }
                    }
                    self.pop_clip();
                }
                BackgroundImage::Url(url) => self.push(Command::Image { key: url.clone(), rect: area, radii, place, tiled: across || down }),
                BackgroundImage::None => {}
            }
        }
    }

    fn replaced(&mut self, b: &LayoutBox, page: Rect) {
        let edges = Sides {
            top: b.border.top + b.padding.top,
            right: b.border.right + b.padding.right,
            bottom: b.border.bottom + b.padding.bottom,
            left: b.border.left + b.padding.left,
        };
        let rect = page.inside(&edges);
        if let Some(node) = b.node.filter(|&n| (self.input.frame_of)(n)) {
            self.list.openings.push(Opening { node, rect, fixed: self.fixed > 0, turn: self.turn() });
            self.push_clip(rect, inner_radii(radii(&b.style, &page), &edges));
            self.push(Command::Frame { node, rect });
            return self.pop_clip();
        }
        self.picture(b, page, rect, &edges);
        if let Some(key) = b.node.and_then(|n| (self.input.over)(n, (rect.width, rect.height))) {
            self.push(Command::Image { key, rect, radii: [0.0; 4], place: rect, tiled: false });
        }
    }

    fn picture(&mut self, b: &LayoutBox, page: Rect, rect: Rect, edges: &Sides<f32>) {
        let Some(key) = b.node.and_then(|n| (self.input.image_of)(n)) else { return };
        let Some(ImageSize { width, height, .. }) = (self.input.image_size)(&key).filter(|s| s.width > 0.0 && s.height > 0.0) else {
            // A quiet frame stands for what is not there yet, or never comes.
            if rect.width > 8.0 && rect.height > 8.0 {
                self.push(Command::Rect { rect, radii: [0.0; 4], color: Color::rgba(128, 128, 128, 28) });
            }
            return;
        };
        let (a, c) = (rect.width / width, rect.height / height);
        let scale = match b.style.object_fit {
            ObjectFit::Fill => None,
            ObjectFit::Contain => Some(a.min(c)),
            ObjectFit::Cover => Some(a.max(c)),
            ObjectFit::None => Some(1.0),
            ObjectFit::ScaleDown => Some(a.min(c).min(1.0)),
        };
        let place = match scale {
            None => rect,
            Some(scale) => {
                let (w, h) = (width * scale, height * scale);
                Rect::new(rect.x + (rect.width - w) / 2.0, rect.y + (rect.height - h) / 2.0, w, h)
            }
        };
        let radii = inner_radii(radii(&b.style, &page), edges);
        self.push(Command::Image { key, rect, radii, place, tiled: false });
    }

    /// Everything in a box that is not drawn earlier or later.
    fn content(&mut self, id: BoxId, page: Rect) {
        let tree = self.tree;
        let b = tree.get(id);
        if let Some(marker) = b.marker.as_ref().filter(|_| b.style.visible) {
            self.text(marker, page, 0);
        }
        let clips = b.style.clips();
        let mut origin = page;
        if clips {
            let inside = page.inside(&b.border);
            self.push_clip(inside, inner_radii(radii(&b.style, &page), &b.border));
            let (x, y) = self.scroll_of(b);
            origin = page.moved(-x, -y);
            let more = (b.style.overflow_x == Overflow::Scroll && b.content_size.0 > inside.width + 1.0)
                || (b.style.overflow_y == Overflow::Scroll && b.content_size.1 > inside.height + 1.0);
            if let Some(node) = b.node.filter(|_| more && b.style.visible) {
                self.list.scrollers.push(Scroller { node, rect: inside, content: b.content_size, fixed: self.fixed > 0, turn: self.turn() });
            }
        }
        if !b.lines.is_empty() {
            self.block += 1;
        }
        for line in &b.lines {
            for part in line.boxes.iter().filter(|p| p.style.visible) {
                let rect = part.rect.moved(origin.x, origin.y);
                let mut style = part.style.clone();
                if !(part.first && part.last) && style.border.left.width + style.border.right.width > 0.0 {
                    let style = Rc::make_mut(&mut style);
                    let (starts, ends) = if style.rtl { (part.last, part.first) } else { (part.first, part.last) };
                    if !starts {
                        style.border.left.width = 0.0;
                    }
                    if !ends {
                        style.border.right.width = 0.0;
                    }
                }
                let corners = radii(&style, &rect);
                // Pieces of a line are not masked; without it, icons would be solid squares.
                if !style.is_masked() {
                    self.background(&style, rect, rect, corners);
                }
                self.border(&style, rect, corners);
                if rect.width > 0.0 {
                    self.hit(rect, part.node, None, &style);
                }
            }
        }
        for &child in &b.children {
            let c = tree.get(child);
            if is_deferred(&c.style) {
                continue;
            }
            let page = c.rect.moved(origin.x, origin.y);
            let block = self.block;
            self.decorate(c, page);
            self.content(child, page);
            if c.style.display.is_inline_level() {
                self.block = block;
            }
        }
        let mut breaks = 0;
        for line in &b.lines {
            for text in line.texts.iter().filter(|t| t.style.visible) {
                self.text(text, origin, std::mem::take(&mut breaks));
            }
            breaks += line.broken as usize;
        }
        if clips {
            self.pop_clip();
        }
    }

    fn text(&mut self, text: &TextFragment, origin: Rect, breaks: usize) {
        let rect = text.rect.moved(origin.x, origin.y);
        let index = self.list.texts.len();
        self.list.texts.push(TextItem {
            node: text.node,
            order: text.node.map_or(usize::MAX, |n| (self.input.order_of)(n)),
            start: text.start,
            text: text.text.clone(),
            rect,
            baseline: text.baseline,
            font: text.font.clone(),
            color: text.style.color,
            decoration: text.style.decoration,
            block: self.block,
            breaks,
            fixed: self.fixed > 0,
            turn: self.turn(),
            field: text.node.is_some_and(|n| (self.input.mark_of)(n) == Some(Mark::Text)),
        });
        self.push(Command::Text(index));
        if text.node.is_some() {
            self.hit(rect, text.node, Some(index), &text.style);
        }
    }
}
