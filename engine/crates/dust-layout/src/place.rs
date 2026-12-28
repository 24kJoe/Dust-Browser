//! The last step: boxes that are moved from their place, or have one outside the flow.

use dust_css::Position;

use crate::boxes::{BoxId, Rect};
use crate::engine::{Engine, Space};

impl Engine<'_> {
    /// Goes through everything in `id`, whose parent is at `x`, `y` on the page.
    /// `around` is the padding box that absolute boxes in here count from.
    pub fn place(&mut self, id: BoxId, x: f32, y: f32, around: Rect) {
        self.shift(id, around);
        let b = self.at(id);
        let page = b.rect.moved(x, y);
        let inside = if b.style.is_positioned() || b.style.is_moved() { page.inside(&b.border) } else { around };
        for child in self.at(id).children.clone() {
            match self.at(child).style.position {
                Position::Absolute => self.absolute(child, page, inside),
                Position::Fixed => {
                    let (width, height) = self.input.viewport;
                    self.absolute(child, page, Rect::new(0.0, 0.0, width, height));
                }
                _ => {}
            }
            self.place(child, page.x, page.y, inside);
        }
    }

    /// Applies `position: relative`, and `transform` where it only moves things.
    fn shift(&mut self, id: BoxId, around: Rect) {
        let style = self.style(id);
        let rect = self.at(id).rect;
        let (mut x, mut y) = style.shift(rect.width, rect.height).unwrap_or_default();
        if style.position == Position::Relative {
            let (left, right) = (style.inset.left.resolve(around.width), style.inset.right.resolve(around.width));
            let (top, bottom) = (style.inset.top.resolve(around.height), style.inset.bottom.resolve(around.height));
            x += left.or(right.map(|r| -r)).unwrap_or(0.0);
            y += top.or(bottom.map(|b| -b)).unwrap_or(0.0);
        }
        self.move_to(id, rect.x + x, rect.y + y);
    }

    /// Sizes an absolute box and puts it into `around`. Where nothing says where it goes, it
    /// stays where the flow would have had it, which is in its place already.
    fn absolute(&mut self, id: BoxId, parent: Rect, around: Rect) {
        let style = self.style(id);
        let stay = self.at(id).rect;
        let (left, right) = (style.inset.left.resolve(around.width), style.inset.right.resolve(around.width));
        let (top, bottom) = (style.inset.top.resolve(around.height), style.inset.bottom.resolve(around.height));
        self.resolve_edges(id, around.width);
        let margin = self.at(id).margin;
        let replaced = self.at(id).is_replaced();

        let mut space = Space { shrink: true, ..Space::new(around.width, Some(around.height)) };
        if let (Some(left), Some(right), true, false) = (left, right, style.width.is_auto(), replaced) {
            let (min, max) = self.width_limits(id, Some(around.width));
            let width = around.width - left - right - margin.left - margin.right;
            space.fixed_width = Some(width.min(max).max(min));
        }
        if let (Some(top), Some(bottom), true, false) = (top, bottom, style.height.is_auto(), replaced) {
            let (min, max) = self.height_limits(id, Some(around.height));
            let height = around.height - top - bottom - margin.top - margin.bottom;
            space.fixed_height = Some(height.min(max).max(min));
        }
        if space.fixed_width.is_none() && style.width.is_auto() {
            let used = left.unwrap_or(0.0) + right.unwrap_or(0.0) + margin.left + margin.right;
            let (min, max) = self.width_limits(id, Some(around.width));
            if !replaced {
                let (least, most) = self.intrinsic(id);
                space.fixed_width = Some((around.width - used).clamp(least, most.max(least)).min(max).max(min));
            }
            self.resolve_edges(id, around.width);
        }
        self.layout(id, space);

        let (width, height) = (self.at(id).rect.width, self.at(id).rect.height);
        let axis = |start: Option<f32>, end: Option<f32>, size: f32, before: f32, after: f32, auto: (bool, bool), from: f32, room: f32| {
            match (start, end) {
                (Some(start), Some(end)) if auto.0 || auto.1 => {
                    let free = (room - start - end - size - before - after).max(0.0);
                    Some(from + start + before + if auto == (true, true) { free / 2.0 } else if auto.0 { free } else { 0.0 })
                }
                (Some(start), _) => Some(from + start + before),
                (None, Some(end)) => Some(from + room - end - after - size),
                (None, None) => None,
            }
        };
        let auto_x = (style.margin.left.is_auto(), style.margin.right.is_auto());
        let auto_y = (style.margin.top.is_auto(), style.margin.bottom.is_auto());
        // Of two sides that contradict each other, the one where text begins wins.
        let left = if style.rtl && right.is_some() && space.fixed_width.is_none() && auto_x == (false, false) { None } else { left };
        let x = axis(left, right, width, margin.left, margin.right, auto_x, around.x, around.width);
        let y = axis(top, bottom, height, margin.top, margin.bottom, auto_y, around.y, around.height);
        self.move_to(id, x.map_or(stay.x + margin.left, |x| x - parent.x), y.map_or(stay.y + margin.top, |y| y - parent.y));
    }

    /// How far to the right and down anything in a box reaches on the page.
    pub fn extent(&mut self, id: BoxId, x: f32, y: f32) -> (f32, f32) {
        let b = self.at(id);
        let page = b.rect.moved(x, y);
        let (mut right, mut bottom) = (0.0f32, 0.0f32);
        for text in b.lines.iter().flat_map(|l| &l.texts) {
            right = right.max(page.x + text.rect.right());
        }
        for line in &b.lines {
            bottom = bottom.max(page.y + line.y + line.height);
        }
        for child in b.children.clone() {
            if self.at(child).style.position == Position::Fixed {
                // Still needed for the scrolling inside of it.
                self.extent(child, page.x, page.y);
                continue;
            }
            let (r, b) = self.extent(child, page.x, page.y);
            (right, bottom) = (right.max(r), bottom.max(b));
        }
        let b = self.at_mut(id);
        let padding_box = page.inside(&b.border);
        b.content_size = (
            (right + b.padding.right - padding_box.x).max(padding_box.width),
            (bottom + b.padding.bottom - padding_box.y).max(padding_box.height),
        );
        if right <= padding_box.right() {
            b.content_size.0 = padding_box.width;
        }
        if bottom <= padding_box.bottom() {
            b.content_size.1 = padding_box.height;
        }
        if b.style.clips() {
            return (page.right(), page.bottom());
        }
        (right.max(page.right()), bottom.max(page.bottom()))
    }
}
