//! The tree of boxes that layout works on and gives back.

use std::rc::Rc;

use dust_css::{Clear, ComputedStyle, Sides};
use dust_html::NodeId;

use crate::Font;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BoxId(pub usize);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn intersect(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }

    pub fn moved(&self, x: f32, y: f32) -> Rect {
        Rect::new(self.x + x, self.y + y, self.width, self.height)
    }

    /// Smaller by these sides.
    pub fn inside(&self, sides: &Sides<f32>) -> Rect {
        Rect::new(
            self.x + sides.left,
            self.y + sides.top,
            (self.width - sides.left - sides.right).max(0.0),
            (self.height - sides.top - sides.bottom).max(0.0),
        )
    }
}

/// A piece of a line of text.
#[derive(Clone, Debug)]
pub(crate) enum Item {
    Text { node: Option<NodeId>, style: Rc<ComputedStyle>, text: String },
    Open { node: Option<NodeId>, style: Rc<ComputedStyle> },
    Close { style: Rc<ComputedStyle> },
    Break(Clear),
    /// `<wbr>`
    MayBreak,
    Box(BoxId),
    /// Also floats.
    OutOfFlow(BoxId),
    /// Only while the tree is built; a line has no blocks in it.
    Block(BoxId),
}

/// Where a cell is in its table.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    /// Holds other blocks.
    Block,
    /// Holds lines of text.
    Inline(Rc<Vec<Item>>),
    Flex,
    Grid,
    /// Its children are the captions and then the cells.
    Table { rows: usize, columns: usize },
    /// An image or something else with a size of its own.
    /// With `fills`, it is as wide as there is room.
    Replaced { width: f32, height: f32, ratio: Option<f32>, fills: bool },
}

#[derive(Clone, Debug)]
pub struct TextFragment {
    /// The text node it is from; none for list markers and generated text.
    pub node: Option<NodeId>,
    /// Where it starts in the text of the node as it is shown, after spaces have collapsed.
    pub start: usize,
    pub text: String,
    /// The area of the text, relative to its box.
    pub rect: Rect,
    /// From the top of `rect`.
    pub baseline: f32,
    pub font: Rc<Font>,
    pub style: Rc<ComputedStyle>,
}

/// The part of an inline element, such as a link, that is on one line.
#[derive(Clone, Debug)]
pub struct InlineBox {
    pub node: Option<NodeId>,
    pub style: Rc<ComputedStyle>,
    /// With padding and border, relative to the box of the line.
    pub rect: Rect,
    /// Whether the element begins and ends on this line, and so has those borders here.
    pub first: bool,
    pub last: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub y: f32,
    pub height: f32,
    /// From the top of the line.
    pub baseline: f32,
    /// Whether it ends because of a `<br>` or a line feed that counts, and not for lack of room.
    pub broken: bool,
    /// How far floats push it to the right.
    pub(crate) pushed: f32,
    pub texts: Vec<TextFragment>,
    pub boxes: Vec<InlineBox>,
}

#[derive(Clone, Debug)]
pub struct LayoutBox {
    /// None for the boxes that layout adds, such as around loose text next to blocks.
    pub node: Option<NodeId>,
    pub style: Rc<ComputedStyle>,
    pub children: Vec<BoxId>,
    /// The border box, relative to the border box of the parent.
    pub rect: Rect,
    pub margin: Sides<f32>,
    pub border: Sides<f32>,
    pub padding: Sides<f32>,
    pub lines: Vec<Line>,
    /// The bullet or number of a list item, as text or, after layout, with its place.
    pub marker: Option<TextFragment>,
    /// How far the content reaches, from the top left of the padding box; for scrolling.
    pub content_size: (f32, f32),
    /// The styles of the table row and row group behind this cell.
    pub behind: Vec<Rc<ComputedStyle>>,

    pub(crate) kind: Kind,
    pub(crate) cell: Option<Cell>,
    /// Margins inside do not reach outside.
    pub(crate) independent: bool,
    /// The first baseline, from the top of the border box.
    pub(crate) baseline: Option<f32>,
    pub(crate) margins: Margins,
}

impl LayoutBox {
    pub(crate) fn new(node: Option<NodeId>, style: Rc<ComputedStyle>, kind: Kind) -> Self {
        Self {
            node,
            style,
            children: Vec::new(),
            rect: Rect::default(),
            margin: Sides::default(),
            border: Sides::default(),
            padding: Sides::default(),
            lines: Vec::new(),
            marker: None,
            content_size: (0.0, 0.0),
            behind: Vec::new(),
            kind,
            cell: None,
            independent: false,
            baseline: None,
            margins: Margins::default(),
        }
    }

    pub fn is_replaced(&self) -> bool {
        matches!(self.kind, Kind::Replaced { .. })
    }

    /// Whether floats inside stay inside, and those outside stay outside.
    pub(crate) fn begins_context(&self) -> bool {
        self.independent || !matches!(self.kind, Kind::Block | Kind::Inline(_))
    }

    /// Border and padding, left and right together.
    pub(crate) fn edges_x(&self) -> f32 {
        self.border.left + self.border.right + self.padding.left + self.padding.right
    }

    pub(crate) fn edges_y(&self) -> f32 {
        self.border.top + self.border.bottom + self.padding.top + self.padding.bottom
    }

    pub(crate) fn content_x(&self) -> f32 {
        self.border.left + self.padding.left
    }

    pub(crate) fn content_y(&self) -> f32 {
        self.border.top + self.padding.top
    }

    /// The width with its margins.
    pub(crate) fn outer_width(&self) -> f32 {
        self.rect.width + self.margin.left + self.margin.right
    }

    pub(crate) fn outer_height(&self) -> f32 {
        self.rect.height + self.margin.top + self.margin.bottom
    }
}

/// Margins that touch and become one: the greatest, plus the most negative.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Joined {
    above: f32,
    below: f32,
}

impl Joined {
    pub fn of(margin: f32) -> Self {
        Self { above: margin.max(0.0), below: margin.min(0.0) }
    }

    pub fn join(&mut self, other: Joined) {
        self.above = self.above.max(other.above);
        self.below = self.below.min(other.below);
    }

    pub fn value(&self) -> f32 {
        self.above + self.below
    }
}

/// The margins of a block together with those of its children that they touch.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Margins {
    pub top: Joined,
    pub bottom: Joined,
    /// There is nothing between the two.
    pub through: bool,
}

/// The result of a layout.
#[derive(Clone, Debug)]
pub struct LayoutTree {
    pub(crate) boxes: Vec<LayoutBox>,
    pub root: BoxId,
    /// How far the page reaches; at least the viewport.
    pub width: f32,
    pub height: f32,
}

impl LayoutTree {
    pub fn get(&self, id: BoxId) -> &LayoutBox {
        &self.boxes[id.0]
    }

    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    /// Calls `visit` with every box and its place on the page.
    pub fn walk(&self, visit: &mut dyn FnMut(&LayoutBox, Rect)) {
        let mut stack = vec![(self.root, 0.0, 0.0)];
        while let Some((id, x, y)) = stack.pop() {
            let b = self.get(id);
            let rect = b.rect.moved(x, y);
            visit(b, rect);
            stack.extend(b.children.iter().rev().map(|&c| (c, rect.x, rect.y)));
        }
    }

    /// Puts styles in the place of others that take up the same room. Says whether all of them
    /// were found.
    pub fn restyle(&mut self, new: &[(Rc<ComputedStyle>, Rc<ComputedStyle>)]) -> bool {
        let mut wanted: std::collections::HashMap<_, _> = new.iter().map(|(old, new)| (Rc::as_ptr(old), (new, false))).collect();
        let mut put = |style: &mut Rc<ComputedStyle>| {
            if let Some((new, found)) = wanted.get_mut(&Rc::as_ptr(style)) {
                (*style, *found) = (new.clone(), true);
            }
        };
        for b in &mut self.boxes {
            put(&mut b.style);
            b.behind.iter_mut().for_each(&mut put);
            for line in &mut b.lines {
                line.texts.iter_mut().for_each(|t| put(&mut t.style));
                line.boxes.iter_mut().for_each(|i| put(&mut i.style));
            }
        }
        wanted.values().all(|w| w.1)
    }

    /// Where all elements are: their first box, or everything that their inline parts cover.
    pub fn places(&self) -> std::collections::HashMap<NodeId, (Rect, Option<BoxId>)> {
        let mut out = std::collections::HashMap::new();
        let mut stack = vec![(self.root, 0.0, 0.0)];
        while let Some((id, x, y)) = stack.pop() {
            let b = self.get(id);
            let rect = b.rect.moved(x, y);
            if let Some(node) = b.node {
                out.entry(node).or_insert((rect, Some(id)));
            }
            for part in b.lines.iter().flat_map(|l| &l.boxes) {
                let Some(node) = part.node else { continue };
                let part = part.rect.moved(rect.x, rect.y);
                let known = out.entry(node).or_insert((part, None));
                if known.1.is_none() {
                    let (x, y) = (known.0.x.min(part.x), known.0.y.min(part.y));
                    known.0 = Rect::new(x, y, known.0.right().max(part.right()) - x, known.0.bottom().max(part.bottom()) - y);
                }
            }
            stack.extend(b.children.iter().rev().map(|&c| (c, rect.x, rect.y)));
        }
        out
    }

    /// Where an element is on the page: its box, or its first part when it is inline.
    pub fn rect_of(&self, node: NodeId) -> Option<Rect> {
        let mut found = None;
        self.walk(&mut |b, rect| {
            if found.is_some() {
                return;
            }
            if b.node == Some(node) {
                found = Some(rect);
                return;
            }
            let inline = b.lines.iter().flat_map(|l| &l.boxes).find(|i| i.node == Some(node));
            found = inline.map(|i| i.rect.moved(rect.x, rect.y));
        });
        found
    }
}
