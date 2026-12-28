//! Flexbox.

use dust_css::{Align, FlexDirection, FlexWrap, Length};

use crate::boxes::{BoxId, Kind};
use crate::engine::{Engine, Space};

struct Item {
    id: BoxId,
    /// Sizes along the main axis, with border and padding but without margins.
    base: f32,
    min: f32,
    max: f32,
    main: f32,
    /// Both margins along each axis.
    margin_main: f32,
    margin_cross: f32,
    cross: f32,
    stretches: bool,
    frozen: bool,
}

/// Where items begin, and how much more than the gap is between them.
pub(crate) fn distribute(align: Align, free: f32, count: usize) -> (f32, f32) {
    let count = count as f32;
    match align {
        Align::End => (free, 0.0),
        Align::Center => (free / 2.0, 0.0),
        Align::SpaceBetween if free > 0.0 && count > 1.0 => (0.0, free / (count - 1.0)),
        Align::SpaceAround if free > 0.0 => (free / count / 2.0, free / count),
        Align::SpaceEvenly if free > 0.0 => (free / (count + 1.0), free / (count + 1.0)),
        _ => (0.0, 0.0),
    }
}

impl Engine<'_> {
    fn is_row(&self, id: BoxId) -> bool {
        matches!(self.at(id).style.flex_direction, FlexDirection::Row | FlexDirection::RowReverse)
    }

    pub fn intrinsic_flex(&mut self, id: BoxId) -> (f32, f32) {
        let row = self.is_row(id);
        let style = self.style(id);
        let gap = style.column_gap.or_zero(0.0);
        let children = self.in_flow(id);
        let gaps = gap * children.len().saturating_sub(1) as f32;
        let (mut min, mut max) = (0.0f32, 0.0f32);
        for child in children {
            let (low, high) = self.intrinsic_outer(child);
            if row {
                max += high;
                min = if style.flex_wrap == FlexWrap::NoWrap { min + low } else { min.max(low) };
            } else {
                (min, max) = (min.max(low), max.max(high));
            }
        }
        if row {
            max += gaps;
            if style.flex_wrap == FlexWrap::NoWrap {
                min += gaps;
            }
        }
        (min, max)
    }

    /// Lays out a flex container whose content is `inner` wide, and gives back how high it is.
    pub fn flex(&mut self, id: BoxId, inner: f32, known: Option<f32>, least: f32) -> f32 {
        let style = self.style(id);
        let row = self.is_row(id);
        let (left, top) = (self.at(id).content_x(), self.at(id).content_y());
        let (gap_main, gap_cross) = {
            let (across, down) = (style.column_gap.or_zero(inner), style.row_gap.or_zero(known.unwrap_or(0.0)));
            if row { (across, down) } else { (down, across) }
        };
        for &child in &self.at(id).children.clone() {
            if self.at(child).style.is_out_of_flow() {
                self.move_to(child, left, top);
            }
        }
        let mut children = self.in_flow(id);
        children.sort_by_key(|&c| self.at(c).style.order);
        let mut items: Vec<Item> = children.into_iter().map(|c| self.flex_item(c, id, row, inner, known)).collect();

        // Lines.
        let room = if row { Some(inner) } else { known };
        let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
        let mut start = 0;
        let mut used = 0.0;
        for (i, item) in items.iter().enumerate() {
            let size = item.base.min(item.max).max(item.min) + item.margin_main;
            let wraps = style.flex_wrap != FlexWrap::NoWrap && room.is_some_and(|r| used + gap_main + size > r + 0.01);
            if i > start && wraps {
                lines.push(start..i);
                start = i;
                used = 0.0;
            }
            used += size + if i > start { gap_main } else { 0.0 };
        }
        if start < items.len() {
            lines.push(start..items.len());
        }

        // Main sizes.
        let sum = |items: &[Item]| {
            items.iter().map(|i| i.main + i.margin_main).sum::<f32>() + gap_main * items.len().saturating_sub(1) as f32
        };
        let mut main_size = room.unwrap_or(least);
        for line in &lines {
            let items = &mut items[line.clone()];
            for item in items.iter_mut() {
                item.main = item.base.min(item.max).max(item.min);
            }
            if room.is_none() {
                main_size = main_size.max(sum(items));
            }
        }
        for line in &lines {
            let gaps = gap_main * (line.len() - 1) as f32;
            self.flex_line(&mut items[line.clone()], main_size - gaps);
        }

        // Cross sizes.
        let mut crosses: Vec<f32> = Vec::new();
        for line in &lines {
            let mut cross = 0.0f32;
            for item in &mut items[line.clone()] {
                item.cross = if row {
                    self.height_in(item.id, Space { fixed_width: Some(item.main), ..Space::new(inner, known) })
                } else {
                    // The width does not depend on what is inside, so nothing has to be laid out:
                    // doing that here and again below would double the work with every level.
                    let space = Space { shrink: !item.stretches, fixed_height: Some(item.main), ..Space::new(inner, known) };
                    self.resolve_edges(item.id, inner);
                    let width = self.width_in(item.id, &space);
                    self.resolve_edges(item.id, inner);
                    width
                };
                cross = cross.max(item.cross + item.margin_cross);
            }
            crosses.push(cross);
        }
        let cross_room = if row { known } else { Some(inner) };
        let gaps = gap_cross * lines.len().saturating_sub(1) as f32;
        let total = crosses.iter().sum::<f32>() + gaps;
        let cross_size = cross_room.unwrap_or(total.max(if row { least } else { 0.0 }));
        let free = cross_size - total;
        let (mut cross_at, between) = if style.flex_wrap == FlexWrap::NoWrap {
            if let Some(cross) = crosses.first_mut() {
                *cross = cross_size;
            }
            (0.0, 0.0)
        } else if matches!(style.align_content, Align::Auto | Align::Stretch) {
            let count = crosses.len().max(1) as f32;
            crosses.iter_mut().for_each(|c| *c += free.max(0.0) / count);
            (0.0, 0.0)
        } else {
            distribute(style.align_content, free, lines.len())
        };

        // Places.
        let reversed = match style.flex_direction {
            FlexDirection::Row => style.rtl,
            FlexDirection::RowReverse => !style.rtl,
            FlexDirection::Column => false,
            FlexDirection::ColumnReverse => true,
        };
        let mut baseline = None;
        for (line, &cross) in lines.iter().zip(&crosses) {
            let items = &mut items[line.clone()];
            for item in items.iter() {
                let mut space = Space::new(inner, known);
                if row {
                    space.fixed_width = Some(item.main);
                    space.fixed_height = item.stretches.then(|| {
                        let (min, max) = self.height_limits(item.id, known);
                        (cross - item.margin_cross).min(max).max(min)
                    });
                } else {
                    space.fixed_height = Some(item.main);
                    space.fixed_width = item.stretches.then(|| {
                        let (min, max) = self.width_limits(item.id, Some(inner));
                        (cross - item.margin_cross).min(max).max(min)
                    });
                    space.shrink = !item.stretches;
                }
                self.layout(item.id, space);
            }
            let ascent = |engine: &Self, id: BoxId| {
                let b = engine.at(id);
                b.margin.top + b.baseline.unwrap_or(b.rect.height)
            };
            let highest = items.iter().map(|i| ascent(self, i.id)).fold(0.0f32, f32::max);

            let free = main_size - sum(items);
            let autos = |engine: &Self, id: BoxId| {
                let margin = &engine.at(id).style.margin;
                if row { (margin.left.is_auto(), margin.right.is_auto()) } else { (margin.top.is_auto(), margin.bottom.is_auto()) }
            };
            let auto_count: usize = items.iter().map(|i| autos(self, i.id)).map(|(a, b)| a as usize + b as usize).sum();
            let auto = if auto_count > 0 { free.max(0.0) / auto_count as f32 } else { 0.0 };
            let (mut at, between_items) = if auto_count > 0 { (0.0, 0.0) } else { distribute(style.justify_content, free, items.len()) };
            for item in items.iter() {
                let (before, after) = autos(self, item.id);
                let b = self.at(item.id);
                let margin = b.margin;
                let (width, height) = (b.rect.width, b.rect.height);
                let (main, size) = if row { (margin.left, width) } else { (margin.top, height) };
                at += if before != after && reversed { after as u8 as f32 * auto } else { before as u8 as f32 * auto };
                let place = if reversed { main_size - at - (size + item.margin_main) + main } else { at + main };
                at += size + item.margin_main + gap_main + between_items;
                at += if before != after && reversed { before as u8 as f32 * auto } else { after as u8 as f32 * auto };

                let (cross_margin, cross_own) = if row { (margin.top, height) } else { (margin.left, width) };
                let spare = cross - cross_own - item.margin_cross;
                let own = &b.style.margin;
                let cross_autos = if row { (own.top.is_auto(), own.bottom.is_auto()) } else { (own.left.is_auto(), own.right.is_auto()) };
                let offset = match cross_autos {
                    (true, true) => spare / 2.0,
                    (true, false) => spare,
                    (false, true) => 0.0,
                    _ => match self.cross_align(item.id, id) {
                        Align::End => spare,
                        Align::Center => spare / 2.0,
                        Align::Baseline if row => highest - ascent(self, item.id),
                        _ if !row && style.rtl => spare,
                        _ => 0.0,
                    },
                };
                let place_cross = cross_at + offset + cross_margin;
                let place_cross = if style.flex_wrap == FlexWrap::WrapReverse { cross_size - place_cross - cross_own } else { place_cross };
                let (x, y) = if row { (place, place_cross) } else { (place_cross, place) };
                self.move_to(item.id, left + x, top + y);
                if baseline.is_none() {
                    baseline = self.at(item.id).baseline.map(|b| top + y + b);
                }
            }
            cross_at += cross + gap_cross + between;
        }
        self.at_mut(id).baseline = baseline;
        if row { cross_size } else { main_size }
    }

    fn cross_align(&self, item: BoxId, container: BoxId) -> Align {
        match self.at(item).style.align_self {
            Align::Auto => match self.at(container).style.align_items {
                Align::Auto => Align::Stretch,
                other => other,
            },
            other => other,
        }
    }

    fn flex_item(&mut self, id: BoxId, container: BoxId, row: bool, inner: f32, known: Option<f32>) -> Item {
        self.resolve_edges(id, inner);
        let style = self.style(id);
        let margin = self.at(id).margin;
        let (margin_x, margin_y) = (margin.left + margin.right, margin.top + margin.bottom);
        let auto_cross = if row {
            style.height.is_auto() && !style.margin.top.is_auto() && !style.margin.bottom.is_auto()
        } else {
            style.width.is_auto() && !style.margin.left.is_auto() && !style.margin.right.is_auto()
        };
        let replaced = matches!(self.at(id).kind, Kind::Replaced { .. });
        // An image keeps its shape, unless it is told to stretch.
        let stretches = auto_cross
            && self.cross_align(id, container) == Align::Stretch
            && (!replaced || style.align_self == Align::Stretch || self.at(container).style.align_items == Align::Stretch);

        let edges = if row { self.at(id).edges_x() } else { self.at(id).edges_y() };
        let basis = if style.flex_basis.is_auto() { if row { &style.width } else { &style.height } } else { &style.flex_basis };
        let along = if row { Some(inner) } else { known };
        let definite = basis.resolve_in(along).map(|b| if style.border_box { b.max(edges) } else { b.max(0.0) + edges });
        let (base, content_min) = if row {
            let (_, most) = self.intrinsic(id);
            let (least, _) = self.content_sizes(id);
            self.resolve_edges(id, inner);
            // Under its content's size it only gets when it is told to, or when it can scroll.
            let own = self.specified_width(id, inner).unwrap_or(f32::INFINITY);
            (definite.unwrap_or(if *basis == Length::MinContent { least } else { most }), least.min(own))
        } else {
            let space = Space { shrink: !stretches, ..Space::new(inner, None) };
            let natural = self.height_in(id, space);
            let own = self.specified_height(id, known).unwrap_or(f32::INFINITY);
            (definite.unwrap_or(natural), if definite.is_some() && own.is_infinite() { natural } else { natural.min(own) })
        };
        let (mut min, max) = if row { self.width_limits(id, Some(inner)) } else { self.height_limits(id, known) };
        let min_is_auto = if row { style.min_width.is_auto() } else { style.min_height.is_auto() };
        if min_is_auto && !style.clips() {
            min = min.max(content_min.min(max));
        }
        Item {
            id,
            base,
            min,
            max,
            main: base,
            margin_main: if row { margin_x } else { margin_y },
            margin_cross: if row { margin_y } else { margin_x },
            cross: 0.0,
            stretches,
            frozen: false,
        }
    }

    /// Makes the items of a line longer or shorter until they fill it.
    fn flex_line(&self, items: &mut [Item], room: f32) {
        let outer: f32 = items.iter().map(|i| i.main + i.margin_main).sum();
        let grows = outer < room;
        let factor = |engine: &Self, item: &Item| {
            let style = &engine.at(item.id).style;
            if grows { style.flex_grow } else { style.flex_shrink }
        };
        for item in items.iter_mut() {
            let limited = if grows { item.base > item.main } else { item.base < item.main };
            item.frozen = factor(self, item) == 0.0 || limited;
        }
        loop {
            if items.iter().all(|i| i.frozen) {
                return;
            }
            let used: f32 = items.iter().map(|i| if i.frozen { i.main } else { i.base } + i.margin_main).sum();
            let factors: f32 = items.iter().filter(|i| !i.frozen).map(|i| factor(self, i)).sum();
            // Factors that add up to less than one only take that part of the room.
            let free = (room - used) * factors.min(1.0);
            let scaled: f32 = items.iter().filter(|i| !i.frozen).map(|i| factor(self, i) * i.base).sum();
            let mut violation = 0.0;
            for item in items.iter_mut().filter(|i| !i.frozen) {
                let share = if grows {
                    factor(self, item) / factors
                } else if scaled > 0.0 {
                    factor(self, item) * item.base / scaled
                } else {
                    0.0
                };
                let wanted = item.base + free * share;
                item.main = wanted.min(item.max).max(item.min);
                violation += item.main - wanted;
            }
            // Those pushed the furthest in the wrong direction stay, and the others try again.
            for item in items.iter_mut().filter(|i| !i.frozen) {
                item.frozen = if violation.abs() < 0.001 {
                    true
                } else if violation > 0.0 {
                    item.main <= item.min + 0.001
                } else {
                    item.main >= item.max - 0.001
                };
            }
            if violation.abs() >= 0.001 && !items.iter().any(|i| i.frozen) {
                return;
            }
        }
    }
}
