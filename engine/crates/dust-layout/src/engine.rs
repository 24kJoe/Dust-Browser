//! Sizes and blocks: what all kinds of boxes have in common, and boxes that lie on top of
//! each other.

use std::collections::HashMap;
use std::rc::Rc;

use dust_css::{Clear, ComputedStyle, ContainerType, Length, Sides};
use dust_html::Control;

use crate::boxes::{BoxId, Joined, Kind, LayoutBox, LayoutTree, Margins, Rect};
use crate::float::Floats;
use crate::inline::{Atom, leading};
use crate::text::Font;
use crate::{Input, Rect as PageRect};

/// The room a box is laid out in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Space {
    /// The content width of the box around it.
    pub width: f32,
    /// Its content height, if that is known already; what percentages count from.
    pub height: Option<f32>,
    /// Set when the container decides the size, with border and padding.
    pub fixed_width: Option<f32>,
    pub fixed_height: Option<f32>,
    /// Only as wide as the content, and not as wide as there is room.
    pub shrink: bool,
}

impl Space {
    pub fn new(width: f32, height: Option<f32>) -> Self {
        Self { width, height, fixed_width: None, fixed_height: None, shrink: false }
    }

    fn key(&self, id: BoxId) -> [u32; 6] {
        // NaN never comes up as a size, so it can stand for "none".
        let bits = |v: Option<f32>| v.unwrap_or(f32::NAN).to_bits();
        [
            id.0 as u32,
            self.width.to_bits(),
            bits(self.height),
            bits(self.fixed_width),
            bits(self.fixed_height),
            self.shrink as u32,
        ]
    }
}

/// How far automatic margins move a block, if this much is free beside it.
fn auto_shift(style: &ComputedStyle, free: f32, rtl: bool) -> f32 {
    match (style.margin.left.is_auto(), style.margin.right.is_auto()) {
        (true, true) => free.max(0.0) / 2.0,
        (true, false) => free.max(0.0),
        (false, false) if rtl => free,
        _ => 0.0,
    }
}

pub(crate) struct Engine<'a> {
    pub input: &'a Input<'a>,
    pub boxes: Vec<LayoutBox>,
    /// What each box was laid out in last; the same again needs no work.
    done: Vec<Option<Space>>,
    /// Heights that were asked for. Flex and grid containers ask before they decide, and
    /// without this, each one inside another would double the work.
    heights: HashMap<[u32; 6], f32>,
    intrinsic: Vec<Option<(f32, f32)>>,
    contents: Vec<Option<(f32, f32)>>,
    pub shaped: HashMap<BoxId, Rc<Vec<Atom>>>,
    /// The floats of the formatting context that is being laid out.
    pub floats: Floats,
    /// Where the border box of the box that is being laid out is in that context.
    pub origin: (f32, f32),
    /// Whether there are floats in a box that reach out of it.
    pub leaks: Vec<bool>,
    /// How often a block may still be laid out once more because its place was not foreseen.
    /// Without an end to it, each block in another could double the work.
    pub second_tries: usize,
}

impl<'a> Engine<'a> {
    pub fn new(input: &'a Input<'a>, boxes: Vec<LayoutBox>) -> Self {
        let count = boxes.len();
        let mut leaks = vec![false; count];
        // Boxes come after everything that is in them.
        for (i, b) in boxes.iter().enumerate() {
            leaks[i] = b.children.iter().any(|c| boxes[c.0].style.is_float() || (leaks[c.0] && !boxes[c.0].begins_context()));
        }
        let (floats, origin, second_tries) = (Floats::default(), (0.0, 0.0), 2000);
        Self { floats, origin, leaks, second_tries, input, boxes, done: vec![None; count], heights: HashMap::new(), intrinsic: vec![None; count], contents: vec![None; count], shaped: HashMap::new() }
    }

    pub fn run(mut self, root: BoxId) -> LayoutTree {
        let (width, height) = self.input.viewport;
        self.layout(root, Space::new(width, Some(height)));
        let margin = self.at(root).margin;
        let r = &mut self.at_mut(root).rect;
        (r.x, r.y) = (margin.left, margin.top);
        self.place(root, 0.0, 0.0, PageRect::new(0.0, 0.0, width, height));
        let (right, bottom) = self.extent(root, 0.0, 0.0);
        LayoutTree { boxes: self.boxes, root, width: right.max(width), height: bottom.max(height) }
    }

    pub fn at(&self, id: BoxId) -> &LayoutBox {
        &self.boxes[id.0]
    }

    pub fn at_mut(&mut self, id: BoxId) -> &mut LayoutBox {
        &mut self.boxes[id.0]
    }

    pub fn style(&self, id: BoxId) -> Rc<ComputedStyle> {
        self.at(id).style.clone()
    }

    /// The children that take up room.
    pub fn in_flow(&self, id: BoxId) -> Vec<BoxId> {
        self.at(id).children.iter().copied().filter(|&c| !self.at(c).style.is_out_of_flow()).collect()
    }

    pub fn move_to(&mut self, id: BoxId, x: f32, y: f32) {
        let r = &mut self.at_mut(id).rect;
        (r.x, r.y) = (x, y);
    }

    /// The box has been changed from outside since its layout, so that has to be done again.
    pub fn forget(&mut self, id: BoxId) {
        self.done[id.0] = None;
    }

    /// Sets margin, border and padding, with percentages of `width`. Automatic margins are zero.
    pub fn resolve_edges(&mut self, id: BoxId, width: f32) {
        let b = self.at_mut(id);
        let style = b.style.clone();
        let read = |s: &Sides<Length>| Sides {
            top: s.top.or_zero(width),
            right: s.right.or_zero(width),
            bottom: s.bottom.or_zero(width),
            left: s.left.or_zero(width),
        };
        b.margin = read(&style.margin);
        b.padding = read(&style.padding);
        for side in [&mut b.padding.top, &mut b.padding.right, &mut b.padding.bottom, &mut b.padding.left] {
            *side = side.max(0.0);
        }
        let border = &style.border;
        b.border = Sides { top: border.top.width, right: border.right.width, bottom: border.bottom.width, left: border.left.width };
    }

    /// The size a property gives, with border and padding.
    fn specified(&self, id: BoxId, value: &Length, base: Option<f32>, edges: f32) -> Option<f32> {
        let size = value.resolve_in(base)?.max(0.0);
        Some(if self.at(id).style.border_box { size.max(edges) } else { size + edges })
    }

    pub fn specified_width(&self, id: BoxId, base: f32) -> Option<f32> {
        self.specified(id, &self.at(id).style.width, Some(base), self.at(id).edges_x())
    }

    pub fn specified_height(&self, id: BoxId, base: Option<f32>) -> Option<f32> {
        self.specified(id, &self.at(id).style.height, base, self.at(id).edges_y())
    }

    /// `min-width` and `max-width`.
    pub fn width_limits(&self, id: BoxId, base: Option<f32>) -> (f32, f32) {
        let (style, edges) = (&self.at(id).style, self.at(id).edges_x());
        let max = self.specified(id, &style.max_width, base, edges).unwrap_or(f32::INFINITY);
        (self.specified(id, &style.min_width, base, edges).unwrap_or(edges), max)
    }

    pub fn height_limits(&self, id: BoxId, base: Option<f32>) -> (f32, f32) {
        let (style, edges) = (&self.at(id).style, self.at(id).edges_y());
        let max = self.specified(id, &style.max_height, base, edges).unwrap_or(f32::INFINITY);
        (self.specified(id, &style.min_height, base, edges).unwrap_or(edges), max)
    }

    fn content_width(&mut self, id: BoxId, value: &Length, fill: f32) -> Option<f32> {
        let (min, max) = match value {
            Length::MinContent | Length::MaxContent | Length::FitContent => self.intrinsic(id),
            _ => return None,
        };
        Some(match value {
            Length::MinContent => min,
            Length::MaxContent => max,
            _ => fill.clamp(min, max.max(min)),
        })
    }

    pub fn width_in(&mut self, id: BoxId, space: &Space) -> f32 {
        if let Some(width) = space.fixed_width {
            return width.max(self.at(id).edges_x());
        }
        let style = self.style(id);
        let (margin, edges_x, edges_y) = (self.at(id).margin, self.at(id).edges_x(), self.at(id).edges_y());
        let fill = (space.width - margin.left - margin.right).max(0.0);
        // Without any limit, which is how contents are measured, there are no parts of it either.
        let endless = space.width >= f32::MAX;
        let specified = if endless && style.width.has_percent() { None } else { self.specified_width(id, space.width) };
        let width = if let Some(width) = specified {
            width
        } else if !matches!(self.at(id).kind, Kind::Replaced { .. }) && let Some(width) = self.content_width(id, &style.width, fill) {
            width
        } else if let Kind::Replaced { width, ratio, fills, .. } = self.at(id).kind {
            let width = if fills && !endless { (fill - edges_x).max(0.0) } else { width };
            // From the height by its shape, or as wide as it is.
            let ratio = style.aspect_ratio.or(ratio);
            let (low, high) = self.height_limits(id, space.height);
            let height = space.fixed_height.or_else(|| self.specified_height(id, space.height));
            match (height, ratio) {
                (Some(height), Some(ratio)) => (height - edges_y).max(0.0) * ratio + edges_x,
                (None, Some(ratio)) if width > 0.0 => {
                    let natural = width / ratio + edges_y;
                    if natural > high || natural < low { (natural.min(high).max(low) - edges_y) * ratio + edges_x } else { width + edges_x }
                }
                _ => width + edges_x,
            }
        } else if space.shrink || matches!(self.at(id).kind, Kind::Table { .. }) {
            let height = space.fixed_height.or_else(|| self.specified_height(id, space.height));
            match (height, style.aspect_ratio) {
                (Some(height), Some(ratio)) => (height - edges_y).max(0.0) * ratio + edges_x,
                _ => {
                    let (min, max) = self.intrinsic(id);
                    fill.clamp(min, max.max(min))
                }
            }
        } else {
            fill
        };
        let (min, max) = self.width_limits(id, (!endless).then_some(space.width));
        width.min(max).max(min).max(edges_x)
    }

    /// Gives a box its size, and everything in it that is in the flow its size and place.
    pub fn layout(&mut self, id: BoxId, space: Space) {
        if self.done[id.0] == Some(space) {
            return;
        }
        if self.at(id).begins_context() {
            let outside = (std::mem::take(&mut self.floats), std::mem::replace(&mut self.origin, (0.0, 0.0)));
            self.layout_inside(id, space);
            (self.floats, self.origin) = outside;
            self.done[id.0] = Some(space);
            return;
        }
        let depends = self.leaks[id.0] || !self.floats.is_empty();
        self.layout_inside(id, space);
        // Next to floats, a place makes a difference, and not only the room.
        self.done[id.0] = (!depends).then_some(space);
    }

    fn layout_inside(&mut self, id: BoxId, space: Space) {
        self.resolve_edges(id, space.width);
        let width = self.width_in(id, &space);
        // Asking for the size of the content has set them without percentages.
        self.resolve_edges(id, space.width);
        let style = self.style(id);
        let (edges_x, edges_y) = (self.at(id).edges_x(), self.at(id).edges_y());
        let inner = (width - edges_x).max(0.0);
        let (min, max) = self.height_limits(id, space.height);

        let mut height = space.fixed_height.or_else(|| self.specified_height(id, space.height).map(|h| h.min(max).max(min)));
        let ratio = match self.at(id).kind {
            Kind::Replaced { ratio, .. } => style.aspect_ratio.or(ratio),
            _ => style.aspect_ratio,
        };
        if let (None, Some(ratio)) = (height, ratio) {
            height = Some((inner / ratio + edges_y).min(max).max(min));
        }
        let known = height.map(|h| (h - edges_y).max(0.0));
        let least = (min - edges_y).max(0.0);

        self.at_mut(id).rect.width = width;
        self.at_mut(id).baseline = None;
        let margin = self.at(id).margin;
        self.at_mut(id).margins = Margins { top: Joined::of(margin.top), bottom: Joined::of(margin.bottom), through: false };
        let content = match self.at(id).kind.clone() {
            Kind::Block => {
                let height = self.blocks(id, inner, known, least);
                let end = self.style(id).clamped().and_then(|n| self.end_of_line(id, &mut { n }));
                end.map_or(height, |end| end - self.at(id).content_y())
            }
            Kind::Inline(items) => self.lines(id, &items, inner, known),
            Kind::Flex => self.flex(id, inner, known, least),
            Kind::Grid => self.grid(id, inner, known, least),
            Kind::Table { rows, columns } => self.table(id, rows, columns, inner, known),
            Kind::Replaced { height, .. } => height,
        };
        // A box with a context of its own holds all of its floats.
        let content = if self.at(id).begins_context() && matches!(self.at(id).kind, Kind::Block | Kind::Inline(_)) {
            content.max(self.floats.bottom() - self.at(id).content_y())
        } else {
            content
        };
        let height = match height {
            // A table and its cells grow with their content whatever they are told.
            Some(height) if matches!(self.at(id).kind, Kind::Table { .. }) => height.max(content + edges_y),
            Some(height) => height,
            None if style.container == ContainerType::Size && !matches!(self.at(id).kind, Kind::Replaced { .. }) => edges_y.min(max).max(min),
            None => (self.shown_part(id, content) + edges_y).min(max).max(min),
        }
        .max(edges_y);
        self.at_mut(id).rect.height = height;
        // Fields and buttons have their one line in the middle.
        let spare = (height - edges_y - content) / 2.0;
        if spare > 0.0 && matches!(self.at(id).kind, Kind::Block | Kind::Inline(_)) && self.is_centered(id) {
            self.move_content(id, spare);
            let b = self.at_mut(id);
            b.baseline = b.baseline.map(|b| b + spare);
        }
        if self.at(id).begins_context() {
            self.heights.insert(space.key(id), height);
        }

        if matches!(self.at(id).kind, Kind::Inline(_)) && height == 0.0 && !self.at(id).independent {
            self.at_mut(id).margins.through = true;
        }
        self.place_marker(id);
    }

    /// Text areas and lists are as high as so many lines, whatever is in them.
    fn shown_part(&self, id: BoxId, content: f32) -> f32 {
        let doc = self.input.doc;
        let Some(node) = self.at(id).node else { return content };
        let count = |name: &str| doc.attr(node, name).and_then(|v| v.trim().parse::<u32>().ok()).filter(|n| (1..1000).contains(n));
        match doc.control(node) {
            Some(Control::Area) => {
                let style = &self.at(id).style;
                let metrics = self.input.text.metrics(&Font::of(style));
                count("rows").unwrap_or(2) as f32 * {
                    let (above, below) = leading(style, metrics);
                    above + below
                }
            }
            Some(Control::Select) if doc.is_list(node) => {
                let entries = doc.options(node).len().max(1) as f32;
                let line = if content > 0.0 { content / entries } else { self.at(id).style.font_size * 1.4 };
                count("size").unwrap_or(4) as f32 * line
            }
            _ => content,
        }
    }

    fn is_centered(&self, id: BoxId) -> bool {
        let doc = self.input.doc;
        self.at(id).node.is_some_and(|n| match doc.control(n) {
            None | Some(Control::Area) => false,
            Some(Control::Select) => !doc.is_list(n),
            Some(_) => true,
        })
    }

    /// Only the height a box would get.
    pub fn height_in(&mut self, id: BoxId, space: Space) -> f32 {
        if let Some(&height) = self.heights.get(&space.key(id)) {
            // Its margins still have to be those for this space.
            self.resolve_edges(id, space.width);
            return height;
        }
        self.layout(id, space);
        self.at(id).rect.height
    }

    fn place_marker(&mut self, id: BoxId) {
        let Some(mut marker) = self.at_mut(id).marker.take() else { return };
        let metrics = self.input.text.metrics(&marker.font);
        let width = self.input.text.width(&marker.text, &marker.font);
        let b = self.at(id);
        let baseline = b.baseline.unwrap_or(b.content_y() + metrics.ascent);
        let gap = marker.font.size * 0.45;
        let x = if marker.style.rtl { b.rect.width - b.border.right - b.padding.right + gap } else { b.content_x() + b.lines.first().map_or(0.0, |l| l.pushed) - width - gap };
        marker.rect = Rect::new(x, baseline - metrics.ascent, width, metrics.ascent + metrics.descent);
        marker.baseline = metrics.ascent;
        self.at_mut(id).marker = Some(marker);
    }

    /// Lays blocks out below each other, and gives back how high they are together.
    fn blocks(&mut self, id: BoxId, inner: f32, known: Option<f32>, least: f32) -> f32 {
        let (rtl, independent) = (self.at(id).style.rtl, self.at(id).independent);
        let (left, top) = (self.at(id).content_x(), self.at(id).content_y());
        let bottom_edge = self.at(id).border.bottom + self.at(id).padding.bottom;
        let mut own = self.at(id).margins;
        // While this holds, margins of children still touch the one of this box.
        let mut touches_top = !independent && top == 0.0;
        let mut y = 0.0;
        let mut pending = Joined::default();
        let mut baseline = None;
        let origin = self.origin;
        for child in self.at(id).children.clone() {
            let below = if touches_top { 0.0 } else { pending.value() };
            if self.at(child).style.is_out_of_flow() {
                self.move_to(child, left, top + y + below);
                continue;
            }
            if self.at(child).style.is_float() {
                self.float(id, child, y + below, inner, known);
                continue;
            }
            if self.leaks[child.0] || !self.floats.is_empty() {
                // Here, the place has to be known first.
                let above = self.margin_above(child, inner);
                let expected = |pending: Joined, above: Joined| {
                    let mut joined = pending;
                    joined.join(above);
                    joined.value()
                };
                let mut at = if touches_top { 0.0 } else { y + expected(pending, above) };
                let clear = self.at(child).style.clear;
                let mut moved = false;
                if let Some(cleared) = self.floats.cleared(clear).map(|c| c - origin.1 - top).filter(|c| *c > at) {
                    (at, moved) = (cleared, true);
                }
                if self.at(child).begins_context() {
                    let (x, beside) = self.beside_floats(child, (origin.0 + left, origin.1 + top), at, inner, known);
                    moved |= beside > at;
                    if touches_top && !moved {
                        own.top.join(self.at(child).margins.top);
                    }
                    touches_top = false;
                    self.move_to(child, left + x, top + beside);
                    let b = self.at(child);
                    baseline = baseline.or(b.baseline.map(|b| top + beside + b));
                    y = beside + b.rect.height;
                    pending = b.margins.bottom;
                    continue;
                }
                let before = self.floats.len();
                let space = Space::new(inner, known);
                self.resolve_edges(child, inner);
                let width = self.width_in(child, &space);
                self.resolve_edges(child, inner);
                let b = self.at(child);
                let free = inner - width - b.margin.left - b.margin.right;
                let x = left + b.margin.left + auto_shift(&b.style, free, rtl);
                self.origin = (origin.0 + x, origin.1 + top + at);
                self.layout(child, space);
                let margins = self.at(child).margins;
                if !moved {
                    // What was joined in the end is what counts.
                    let mut real = if touches_top { 0.0 } else { y + expected(pending, margins.top) };
                    if margins.through && !touches_top {
                        let mut joined = margins.top;
                        joined.join(margins.bottom);
                        real = y + expected(pending, joined);
                    }
                    if (real - at).abs() > 0.01 && self.second_tries > 0 {
                        self.second_tries -= 1;
                        self.floats.truncate(before);
                        self.origin.1 = origin.1 + top + real;
                        self.layout(child, space);
                    }
                }
                self.origin = origin;
                if moved {
                    // Something lies between it and what is above, so no margins touch.
                    touches_top = false;
                    self.move_to(child, x, top + at);
                    let b = self.at(child);
                    baseline = baseline.or(b.baseline.map(|b| top + at + b));
                    y = at + b.rect.height;
                    pending = b.margins.bottom;
                    continue;
                }
            } else {
                self.layout(child, Space::new(inner, known));
            }
            let b = self.at(child);
            let margins = b.margins;
            let free = inner - b.outer_width();
            let x = left + b.margin.left + auto_shift(&b.style, free, rtl);
            if margins.through {
                let joined = if touches_top { &mut own.top } else { &mut pending };
                joined.join(margins.top);
                joined.join(margins.bottom);
                let at = if touches_top { 0.0 } else { y + pending.value() };
                self.move_to(child, x, top + at);
                continue;
            }
            if touches_top {
                own.top.join(margins.top);
                touches_top = false;
            } else {
                pending.join(margins.top);
                y += pending.value();
            }
            self.move_to(child, x, top + y);
            if baseline.is_none() {
                baseline = self.at(child).baseline.map(|b| top + y + b);
            }
            y += self.at(child).rect.height;
            pending = margins.bottom;
        }
        if touches_top && y == 0.0 && known.is_none_or(|h| h == 0.0) && least == 0.0 && bottom_edge == 0.0 {
            own.top.join(own.bottom);
            own.bottom = own.top;
            own.through = true;
        } else if !independent && bottom_edge == 0.0 && known.is_none() && least <= y {
            own.bottom.join(pending);
        } else {
            y += pending.value();
        }
        self.at_mut(id).margins = own;
        self.at_mut(id).baseline = baseline;
        y.max(0.0)
    }

    /// The least width without anything sticking out, and the width without any line breaks;
    /// both with border and padding.
    pub fn intrinsic(&mut self, id: BoxId) -> (f32, f32) {
        if let Some(known) = self.intrinsic[id.0] {
            return known;
        }
        self.resolve_edges(id, 0.0);
        let style = self.style(id);
        let fixed = if style.width.has_percent() { None } else { self.specified_width(id, 0.0) };
        let (mut min, mut max) = if let Some(width) = fixed { (width, width) } else { self.content_sizes(id) };
        let (low, high) = self.width_limits(id, None);
        min = min.min(high).max(low);
        max = max.min(high).max(low).max(min);
        self.intrinsic[id.0] = Some((min, max));
        (min, max)
    }

    /// The same, whatever the page says about its width.
    pub fn content_sizes(&mut self, id: BoxId) -> (f32, f32) {
        if let Some(known) = self.contents[id.0] {
            return known;
        }
        self.resolve_edges(id, 0.0);
        let edges = self.at(id).edges_x();
        let contained = self.at(id).style.container != ContainerType::Normal && !matches!(self.at(id).kind, Kind::Replaced { .. } | Kind::Table { .. });
        let (min, max) = match self.at(id).kind.clone() {
                // As if it were empty.
                _ if contained => (0.0, 0.0),
                Kind::Block => {
                    let (mut min, mut max) = (0.0f32, 0.0f32);
                    // Floats are beside each other, and beside what keeps clear of them.
                    let mut beside = 0.0;
                    for child in self.in_flow(id) {
                        let (low, high) = self.intrinsic_outer(child);
                        let b = self.at(child);
                        min = min.max(low);
                        if b.style.is_float() {
                            beside = if b.style.clear == Clear::None { beside + high } else { high };
                            max = max.max(beside);
                        } else {
                            let next_to = b.begins_context() && b.style.clear == Clear::None;
                            max = max.max(if next_to { beside + high } else { high });
                            beside = 0.0;
                        }
                    }
                    (min, max)
                }
                Kind::Inline(items) => self.intrinsic_lines(id, &items),
                Kind::Flex => self.intrinsic_flex(id),
                Kind::Grid => self.intrinsic_grid(id),
                Kind::Table { columns, .. } => self.intrinsic_table(id, columns),
                Kind::Replaced { .. } => {
                    let width = self.width_in(id, &Space { shrink: true, ..Space::new(f32::MAX, None) }) - edges;
                    // "max-width: 100%" lets an image get as small as its container.
                    let style = &self.at(id).style;
                    let fills = matches!(self.at(id).kind, Kind::Replaced { fills: true, .. }) && style.width.is_auto() && style.height.is_auto();
                    let gives_way = fills || style.width.has_percent() || style.max_width.has_percent();
                    (if gives_way { 0.0 } else { width }, width)
                }
            };
        self.contents[id.0] = Some((min + edges, max + edges));
        (min + edges, max + edges)
    }

    pub fn intrinsic_outer(&mut self, id: BoxId) -> (f32, f32) {
        let (min, max) = self.intrinsic(id);
        self.resolve_edges(id, 0.0);
        let margin = self.at(id).margin;
        (min + margin.left + margin.right, max + margin.left + margin.right)
    }
}
