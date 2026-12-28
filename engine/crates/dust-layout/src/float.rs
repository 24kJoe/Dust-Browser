//! Floats: boxes at the left or right edge that text and other blocks make room for.
//!
//! All floats of one formatting context are in one list, in the coordinates of the box that
//! began the context. [`Engine::origin`] says where the box that is being laid out is in there.
//! Blocks therefore have to know their place before they are laid out, and not only after.

use dust_css::{Clear, Float, Length};

use crate::boxes::{BoxId, Joined, Kind};
use crate::engine::{Engine, Space};

/// The margin box of a float that has its place.
#[derive(Clone, Copy, Debug)]
struct Placed {
    side: Float,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Floats {
    placed: Vec<Placed>,
}

/// Sums of sizes are not exact, and a hair too much must not push anything down.
const HAIR: f32 = 0.01;

impl Floats {
    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    pub fn len(&self) -> usize {
        self.placed.len()
    }

    pub fn truncate(&mut self, len: usize) {
        self.placed.truncate(len);
    }

    /// How far down floats reach.
    pub fn bottom(&self) -> f32 {
        self.placed.iter().fold(0.0, |low, f| low.max(f.bottom))
    }

    /// What is free between two edges, from `y` on and for a height.
    pub fn band(&self, y: f32, height: f32, edges: (f32, f32)) -> (f32, f32) {
        let (mut left, mut right) = edges;
        for f in &self.placed {
            if f.bottom > y + HAIR && f.top < y + height.max(2.0 * HAIR) - HAIR && f.right > f.left {
                match f.side {
                    Float::Right => right = right.min(f.left),
                    _ => left = left.max(f.right),
                }
            }
        }
        (left, right)
    }

    /// The next place further down where there may be more room.
    pub fn below(&self, y: f32) -> Option<f32> {
        self.placed.iter().map(|f| f.bottom).filter(|b| *b > y + HAIR).min_by(f32::total_cmp)
    }

    /// Where something goes that has to be below the floats of some side.
    pub fn cleared(&self, clear: Clear) -> Option<f32> {
        let counts = |side: Float| clear == Clear::Both || (clear == Clear::Left && side == Float::Left) || (clear == Clear::Right && side == Float::Right);
        self.placed.iter().filter(|f| counts(f.side)).map(|f| f.bottom).max_by(f32::total_cmp)
    }

    /// Finds the place of a float: as high as it can be, but not above `y` or an earlier one,
    /// and then as far to its side as it can be.
    fn place(&mut self, side: Float, (width, height): (f32, f32), y: f32, edges: (f32, f32)) -> (f32, f32) {
        let mut top = self.placed.last().map_or(y, |last| y.max(last.top));
        let (left, right) = loop {
            let band = self.band(top, height, edges);
            if band == edges || band.1 - band.0 >= width - HAIR {
                break band;
            }
            match self.below(top) {
                Some(next) => top = next,
                None => break band,
            }
        };
        let x = if side == Float::Right { right - width } else { left };
        self.placed.push(Placed { side, left: x, top, right: x + width, bottom: top + height });
        (x, top)
    }
}

impl Engine<'_> {
    /// Lays a float out and gives it its place. `y` is the highest it may be, and `inner` is the
    /// content width of its container; both count from the content of `parent`.
    pub fn float(&mut self, parent: BoxId, id: BoxId, y: f32, inner: f32, known: Option<f32>) {
        self.layout(id, Space { shrink: true, ..Space::new(inner, known) });
        let (left, top) = (self.at(parent).content_x(), self.at(parent).content_y());
        let (x0, y0) = (self.origin.0 + left, self.origin.1 + top);
        let b = self.at(id);
        let (margin, style) = (b.margin, b.style.clone());
        let size = (b.outer_width().max(0.0), b.outer_height().max(0.0));
        let y = self.floats.cleared(style.clear).map_or(y0 + y, |c| c.max(y0 + y));
        let (x, y) = self.floats.place(style.float, size, y, (x0, x0 + inner));
        self.move_to(id, x - self.origin.0 + margin.left, y - self.origin.1 + margin.top);
    }

    /// The margin above a block, joined with those inside that touch it. This is before the
    /// block is laid out, and only a guess where empty blocks come first.
    pub fn margin_above(&self, id: BoxId, inner: f32) -> Joined {
        let b = self.at(id);
        let mut margin = Joined::of(b.style.margin.top.or_zero(inner));
        let open = !b.independent && b.style.border.top.width == 0.0 && b.style.padding.top.or_zero(inner) <= 0.0;
        if open && matches!(b.kind, Kind::Block) {
            let first = b.children.iter().copied().find(|&c| {
                let style = &self.at(c).style;
                !style.is_out_of_flow() && !style.is_float()
            });
            if let Some(first) = first.filter(|&f| self.at(f).style.clear == Clear::None) {
                margin.join(self.margin_above(first, inner));
            }
        }
        margin
    }

    /// Lays out a block that floats must not reach into, such as one that scrolls, beside them
    /// or below. `y` is where it would go, from the content of its container, which is `x0`,
    /// `y0` in the context. Gives back its place in the same way, without its margins.
    pub fn beside_floats(&mut self, id: BoxId, (x0, y0): (f32, f32), y: f32, inner: f32, known: Option<f32>) -> (f32, f32) {
        let space = Space::new(inner, known);
        self.resolve_edges(id, inner);
        let (margin, style, edges) = (self.at(id).margin, self.style(id), (x0, x0 + inner));
        let is_table = matches!(self.at(id).kind, Kind::Table { .. });
        let flexible = matches!(style.width, Length::Auto) && !self.at(id).is_replaced();
        let natural = self.width_in(id, &space);
        let least = if flexible { self.intrinsic(id).0.min(natural) } else { natural };
        self.resolve_edges(id, inner);
        let mut top = y0 + y;
        let mut height = 0.0f32;
        loop {
            let (left, right) = self.floats.band(top, height, edges);
            // Its own margins may lie under the floats.
            let from = if left > edges.0 { left.max(x0 + margin.left) } else { x0 + margin.left };
            let to = if right < edges.1 { right.min(edges.1 - margin.right) } else { edges.1 - margin.right };
            let is_free = (left, right) == edges;
            if !is_free && to - from < least - HAIR
                && let Some(next) = self.floats.below(top)
            {
                top = next;
                continue;
            }
            let width = if flexible && !is_free { natural.min(to - from) } else { natural };
            let fixed = (width != natural || is_table).then_some(width);
            let space = Space { fixed_width: fixed, ..space };
            // Being this high, it may meet floats further down.
            let now = self.height_in(id, space);
            if now > height && self.second_tries > 0 && self.floats.band(top, now, edges) != (left, right) {
                self.second_tries -= 1;
                height = now;
                continue;
            }
            self.layout(id, space);
            let free = to - from - self.at(id).rect.width;
            let auto = (style.margin.left.is_auto(), style.margin.right.is_auto());
            let shift = match auto {
                (true, true) => free.max(0.0) / 2.0,
                (true, false) => free.max(0.0),
                (false, false) if style.rtl => free,
                _ => 0.0,
            };
            return (from - x0 + shift, top - y0);
        }
    }
}
