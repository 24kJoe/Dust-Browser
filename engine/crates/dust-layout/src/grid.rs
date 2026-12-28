//! Grid.

use dust_css::{Align, Breadth, GridLine, Track, Tracks};

use crate::boxes::BoxId;
use crate::engine::{Engine, Space};
use crate::flex::distribute;

/// Where an item is: its first track and how many it covers, along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: usize,
    count: usize,
}

impl Span {
    fn end(&self) -> usize {
        self.start + self.count
    }

    fn overlaps(&self, other: &Span) -> bool {
        self.start < other.end() && other.start < self.end()
    }
}

struct Item {
    id: BoxId,
    column: Span,
    row: Span,
}

/// What an item needs of the tracks it covers.
struct Need {
    span: Span,
    min: f32,
    max: f32,
}

/// More tracks than this only come from mistakes and malice.
const MAX_TRACKS: usize = 1000;

/// All tracks of an axis that the page describes, with the repeated ones written out.
fn explicit(tracks: &Tracks, room: Option<f32>, gap: f32) -> (Vec<Track>, std::ops::Range<usize>) {
    let mut out = tracks.before.clone();
    let start = out.len();
    if !tracks.repeated.is_empty() {
        let size = |t: &Track| {
            let of = |b: &Breadth| if let Breadth::Length(l) = b { l.resolve_in(room) } else { None };
            of(&t.max).or(of(&t.min)).unwrap_or(0.0)
        };
        let others: f32 = tracks.before.iter().chain(&tracks.after).map(|t| size(t) + gap).sum();
        let once: f32 = tracks.repeated.iter().map(|t| size(t) + gap).sum();
        let count = match room {
            Some(room) if once > 0.0 => ((room + gap - others + 0.01) / once).floor().max(1.0) as usize,
            _ => 1,
        };
        for _ in 0..count.min(MAX_TRACKS / tracks.repeated.len().max(1)).max(1) {
            out.extend(tracks.repeated.iter().cloned());
        }
    }
    let end = out.len();
    out.extend(tracks.after.iter().cloned());
    (out, start..end)
}

impl Engine<'_> {
    /// The line a property names, counted from 0.
    fn grid_line(&self, container: BoxId, line: &GridLine, is_row: bool, is_end: bool, count: usize) -> Option<usize> {
        let style = &self.at(container).style;
        let number = |n: i32| if n > 0 { (n - 1) as usize } else { (count as i32 + 1 + n).max(0) as usize };
        match line {
            GridLine::Line(n) => Some(number(*n)),
            GridLine::Name(name) => {
                let area = style.grid_areas.iter().find(|a| a.name == *name).map(|a| if is_row { a.rows } else { a.columns });
                if let Some((start, end)) = area {
                    return Some(if is_end { end } else { start } as usize);
                }
                let names = if is_row { &style.grid_rows.names } else { &style.grid_columns.names };
                let with_side = format!("{name}{}", if is_end { "-end" } else { "-start" });
                names.iter().find(|(n, _)| n == name || *n == with_side).map(|(_, line)| *line as usize)
            }
            _ => None,
        }
    }

    /// The first track, if the page says so, and how many.
    fn grid_span(&self, container: BoxId, start: &GridLine, end: &GridLine, is_row: bool, count: usize) -> (Option<usize>, usize) {
        let from = self.grid_line(container, start, is_row, false, count);
        let to = self.grid_line(container, end, is_row, true, count);
        let span = match (start, end) {
            (GridLine::Span(n), _) | (_, GridLine::Span(n)) => *n as usize,
            _ => 1,
        };
        match (from, to) {
            (Some(a), Some(b)) if a != b => (Some(a.min(b)), a.abs_diff(b)),
            (Some(a), _) => (Some(a), span),
            (None, Some(b)) => (Some(b.saturating_sub(span)), span),
            (None, None) => (None, span),
        }
    }

    /// Gives every item its tracks, those the page names first and then the others in order.
    fn grid_items(&self, id: BoxId, columns: usize, rows: usize) -> Vec<Item> {
        let style = &self.at(id).style;
        let by_column = style.grid_flow_column;
        let mut children = self.in_flow(id);
        children.sort_by_key(|&c| self.at(c).style.order);
        // In the direction that fills up first, the count is fixed; the other one grows.
        let mut wanted = Vec::new();
        let mut minor_count = if by_column { rows } else { columns }.max(1);
        for child in children {
            let s = &self.at(child).style;
            let column = self.grid_span(id, &s.column_start, &s.column_end, false, columns);
            let row = self.grid_span(id, &s.row_start, &s.row_end, true, rows);
            let (major, minor) = if by_column { (column, row) } else { (row, column) };
            minor_count = minor_count.max(minor.0.unwrap_or(0) + minor.1);
            wanted.push((child, major, minor));
        }

        let mut placed: Vec<(BoxId, Span, Span)> = Vec::new();
        let free = |placed: &[(BoxId, Span, Span)], major: Span, minor: Span| {
            !placed.iter().any(|(_, a, b)| a.overlaps(&major) && b.overlaps(&minor))
        };
        for &(child, major, minor) in &wanted {
            if let (Some(a), Some(b)) = (major.0, minor.0) {
                placed.push((child, Span { start: a, count: major.1 }, Span { start: b, count: minor.1 }));
            }
        }
        let mut cursor = (0, 0);
        for &(child, major, minor) in &wanted {
            let (major_span, minor_span) = (major.1, minor.1);
            let at = match (major.0, minor.0) {
                (Some(_), Some(_)) => continue,
                (Some(a), None) => {
                    let span = Span { start: a, count: major_span };
                    let b = (0..).find(|&b| free(&placed, span, Span { start: b, count: minor_span })).unwrap();
                    (a, b)
                }
                (None, Some(b)) => {
                    let from = if style.grid_dense { 0 } else { cursor.0 + (b < cursor.1) as usize };
                    let span = Span { start: b, count: minor_span };
                    let a = (from..).find(|&a| free(&placed, Span { start: a, count: major_span }, span)).unwrap();
                    cursor = (a, b + minor_span);
                    (a, b)
                }
                (None, None) => {
                    let (mut a, mut b) = if style.grid_dense { (0, 0) } else { cursor };
                    loop {
                        if b + minor_span > minor_count {
                            (a, b) = (a + 1, 0);
                        } else if free(&placed, Span { start: a, count: major_span }, Span { start: b, count: minor_span }) {
                            break;
                        } else {
                            b += 1;
                        }
                    }
                    cursor = (a, b + minor_span);
                    (a, b)
                }
            };
            placed.push((child, Span { start: at.0, count: major_span }, Span { start: at.1, count: minor_span }));
        }
        placed
            .into_iter()
            .map(|(id, major, minor)| if by_column { Item { id, column: major, row: minor } } else { Item { id, column: minor, row: major } })
            .collect()
    }

    /// The tracks of both axes, and the items in them.
    fn grid_tracks(&self, id: BoxId, inner: Option<f32>, known: Option<f32>) -> (Vec<Track>, Vec<Track>, Vec<Item>) {
        let style = self.style(id);
        let (mut columns, repeated) = explicit(&style.grid_columns, inner, style.column_gap.or_zero(inner.unwrap_or(0.0)));
        let (mut rows, _) = explicit(&style.grid_rows, known, style.row_gap.or_zero(known.unwrap_or(0.0)));
        let extend = |tracks: &mut Vec<Track>, auto: &[Track], count: usize| {
            let from = tracks.len();
            for i in from..count {
                tracks.push(if auto.is_empty() { Track::AUTO } else { auto[(i - from) % auto.len()].clone() });
            }
        };
        let area_rows = style.grid_areas.iter().map(|a| a.rows.1 as usize).max().unwrap_or(0);
        let area_columns = style.grid_areas.iter().map(|a| a.columns.1 as usize).max().unwrap_or(0);
        extend(&mut columns, &style.grid_auto_columns, area_columns);
        extend(&mut rows, &style.grid_auto_rows, area_rows);
        let items = self.grid_items(id, columns.len(), rows.len());
        let last = |f: fn(&Item) -> Span| items.iter().map(|i| f(i).end()).max().unwrap_or(0);
        let used = last(|i| i.column);
        if style.grid_columns.fit && style.grid_columns.after.is_empty() {
            columns.truncate(used.max(repeated.start + 1).max(area_columns));
        }
        extend(&mut columns, &style.grid_auto_columns, used);
        extend(&mut rows, &style.grid_auto_rows, last(|i| i.row));
        (columns, rows, items)
    }

    pub fn intrinsic_grid(&mut self, id: BoxId) -> (f32, f32) {
        let gap = self.at(id).style.column_gap.or_zero(0.0);
        let (columns, _, items) = self.grid_tracks(id, None, None);
        let needs: Vec<Need> = items
            .iter()
            .map(|i| {
                let (min, max) = self.intrinsic_outer(i.id);
                Need { span: i.column, min, max }
            })
            .collect();
        let gaps = gap * columns.len().saturating_sub(1) as f32;
        let least: Vec<Need> = needs.iter().map(|n| Need { span: n.span, min: n.min, max: n.min }).collect();
        let min: f32 = size_tracks(&columns, None, gap, &least, false).iter().sum();
        let max: f32 = size_tracks(&columns, None, gap, &needs, false).iter().sum();
        (min + gaps, max + gaps)
    }

    /// Lays out a grid container whose content is `inner` wide, and gives back how high it is.
    pub fn grid(&mut self, id: BoxId, inner: f32, known: Option<f32>, least: f32) -> f32 {
        let style = self.style(id);
        let (left, top) = (self.at(id).content_x(), self.at(id).content_y());
        for &child in &self.at(id).children.clone() {
            if self.at(child).style.is_out_of_flow() {
                self.move_to(child, left, top);
            }
        }
        let (columns, rows, items) = self.grid_tracks(id, Some(inner), known);
        let gap_x = style.column_gap.or_zero(inner);
        let gap_y = style.row_gap.or_zero(known.unwrap_or(0.0));
        let fills = |align: Align| matches!(align, Align::Auto | Align::Stretch);

        let needs: Vec<Need> = items
            .iter()
            .map(|i| {
                let (min, max) = self.intrinsic_outer(i.id);
                let style = self.style(i.id);
                let by_content = columns[i.column.start..i.column.end()].iter().any(|t| matches!(t.min, Breadth::MinContent | Breadth::MaxContent));
                // What can scroll can also be small, and so can what the page says may be.
                let small = !by_content && (style.width.is_auto() || style.width.has_percent()) && (style.clips() || !style.min_width.is_auto());
                let min = if small { min - self.intrinsic(i.id).0 + self.width_limits(i.id, None).0 } else { min };
                Need { span: i.column, min, max }
            })
            .collect();
        let widths = size_tracks(&columns, Some(inner), gap_x, &needs, fills(style.justify_content));
        let xs = track_places(&widths, gap_x, inner, style.justify_content);
        let across = |span: Span| widths[span.start..span.end()].iter().sum::<f32>() + gaps_in(&xs, &widths, span);

        // How each item fills its area.
        let mut spaces = Vec::new();
        for item in &items {
            let room = across(item.column);
            self.resolve_edges(item.id, room);
            let s = self.style(item.id);
            let margin = self.at(item.id).margin;
            let natural = self.at(item.id).is_replaced();
            let pick = |own: Align, container: Align| match (own, container) {
                (Align::Auto, Align::Auto) => if natural { Align::Start } else { Align::Stretch },
                (Align::Auto, container) => container,
                (own, _) => own,
            };
            let align_x = pick(s.justify_self, style.justify_items);
            let align_y = pick(s.align_self, style.align_items);
            let stretch_x = align_x == Align::Stretch && s.width.is_auto() && !s.margin.left.is_auto() && !s.margin.right.is_auto();
            let stretch_y = align_y == Align::Stretch && s.height.is_auto() && !s.margin.top.is_auto() && !s.margin.bottom.is_auto();
            let mut space = Space { shrink: true, ..Space::new(room, None) };
            if stretch_x && s.aspect_ratio.is_none_or(|_| s.height.is_auto()) {
                let (min, max) = self.width_limits(item.id, Some(room));
                space.fixed_width = Some((room - margin.left - margin.right).min(max).max(min));
            }
            spaces.push((space, align_x, align_y, stretch_y));
        }
        let needs: Vec<Need> = items
            .iter()
            .zip(&spaces)
            .map(|(item, (space, ..))| {
                let height = self.height_in(item.id, *space);
                let margin = self.at(item.id).margin;
                let outer = height + margin.top + margin.bottom;
                Need { span: item.row, min: outer, max: outer }
            })
            .collect();
        let mut heights = size_tracks(&rows, known, gap_y, &needs, fills(style.align_content));
        let sum = |heights: &[f32]| heights.iter().sum::<f32>() + gap_y * heights.len().saturating_sub(1) as f32;
        if known.is_none() && sum(&heights) < least {
            heights = size_tracks(&rows, Some(least), gap_y, &needs, fills(style.align_content));
        }
        let total = known.unwrap_or(sum(&heights).max(least));
        let ys = track_places(&heights, gap_y, total, style.align_content);

        let mut baseline = None;
        for (item, (space, align_x, align_y, stretch_y)) in items.iter().zip(spaces) {
            let width = across(item.column);
            let height = heights[item.row.start..item.row.end()].iter().sum::<f32>() + gaps_in(&ys, &heights, item.row);
            let mut space = Space { height: Some(height), ..space };
            let margin = self.at(item.id).margin;
            if stretch_y && self.style(item.id).aspect_ratio.is_none() {
                let (min, max) = self.height_limits(item.id, Some(height));
                space.fixed_height = Some((height - margin.top - margin.bottom).min(max).max(min));
            }
            self.layout(item.id, space);
            let b = self.at(item.id);
            let offset = |align: Align, spare: f32, auto: (bool, bool)| match auto {
                (true, true) => spare / 2.0,
                (true, false) => spare,
                (false, true) => 0.0,
                _ => match align {
                    Align::End => spare,
                    Align::Center => spare / 2.0,
                    _ => 0.0,
                },
            };
            let own = &b.style.margin;
            let x = xs[item.column.start]
                + b.margin.left
                + offset(align_x, width - b.outer_width(), (own.left.is_auto(), own.right.is_auto()));
            let y = ys[item.row.start]
                + b.margin.top
                + offset(align_y, height - b.outer_height(), (own.top.is_auto(), own.bottom.is_auto()));
            let x = if style.rtl { inner - x - b.rect.width } else { x };
            self.move_to(item.id, left + x, top + y);
            if baseline.is_none() {
                baseline = self.at(item.id).baseline.map(|b| top + y + b);
            }
        }
        self.at_mut(id).baseline = baseline;
        sum(&heights).max(least)
    }
}

/// Where each track begins.
fn track_places(sizes: &[f32], gap: f32, room: f32, align: Align) -> Vec<f32> {
    let used = sizes.iter().sum::<f32>() + gap * sizes.len().saturating_sub(1) as f32;
    let (mut at, between) = distribute(align, room - used, sizes.len());
    sizes
        .iter()
        .map(|size| {
            let place = at;
            at += size + gap + between;
            place
        })
        .collect()
}

/// The gaps an item covers together with its tracks.
fn gaps_in(places: &[f32], sizes: &[f32], span: Span) -> f32 {
    let last = span.end() - 1;
    places[last] + sizes[last] - places[span.start] - sizes[span.start..=last].iter().sum::<f32>()
}

/// Decides how long the tracks of one axis are.
fn size_tracks(tracks: &[Track], room: Option<f32>, gap: f32, needs: &[Need], stretch: bool) -> Vec<f32> {
    let gaps = gap * tracks.len().saturating_sub(1) as f32;
    let fixed = |b: &Breadth| if let Breadth::Length(l) = b { l.resolve_in(room) } else { None };
    let fraction = |t: &Track| if let Breadth::Fraction(f) = t.max { Some(f) } else { None };
    let is_intrinsic = |t: &Track| fixed(&t.min).is_none();
    let mut base: Vec<f32> = tracks.iter().map(|t| fixed(&t.min).unwrap_or(0.0)).collect();
    let mut limit: Vec<f32> = tracks.iter().zip(&base).map(|(t, b)| fixed(&t.max).unwrap_or(0.0).max(*b)).collect();

    // From the content: first the items in one track, then those over several.
    let mut order: Vec<&Need> = needs.iter().collect();
    order.sort_by_key(|n| n.span.count);
    for need in order {
        let range = need.span.start..need.span.end();
        let inner_gaps = gap * (need.span.count - 1) as f32;
        // Over several tracks with a flexible one, an item asks for nothing by itself.
        let modest = need.span.count > 1 && tracks[range.clone()].iter().any(|t| fraction(t).is_some());
        for (is_limit, wanted) in [(false, need.min), (true, need.max)] {
            let grows = |i: usize| {
                let t = &tracks[i];
                if is_limit { fixed(&t.max).is_none() && fraction(t).is_none() } else { is_intrinsic(t) && !(modest && t.min == Breadth::Auto) }
            };
            let sizes = if is_limit { &mut limit } else { &mut base };
            let missing = wanted - inner_gaps - sizes[range.clone()].iter().sum::<f32>();
            let targets: Vec<usize> = {
                let all: Vec<usize> = range.clone().filter(|&i| grows(i)).collect();
                // Tracks with a fraction get their share later; they only grow if nothing else can.
                let flexible: Vec<usize> = all.iter().copied().filter(|&i| fraction(&tracks[i]).is_some()).collect();
                if flexible.is_empty() { all } else { flexible }
            };
            if missing > 0.0 && !targets.is_empty() {
                let share = missing / targets.len() as f32;
                targets.iter().for_each(|&i| sizes[i] += share);
            }
        }
        for i in range {
            let t = &tracks[i];
            if t.min == Breadth::MaxContent && need.span.count == 1 {
                base[i] = base[i].max(need.max);
            }
            if t.max == Breadth::MinContent {
                limit[i] = base[i];
            }
            limit[i] = limit[i].max(base[i]);
        }
    }

    let sum = |base: &[f32]| base.iter().sum::<f32>() + gaps;
    match room {
        // Everything grows by the same amount until it has what it wants.
        Some(room) => {
            let mut free = room - sum(&base);
            while free > 0.01 {
                let growing: Vec<usize> = (0..tracks.len()).filter(|&i| limit[i] - base[i] > 0.001).collect();
                if growing.is_empty() {
                    break;
                }
                let step = growing.iter().map(|&i| limit[i] - base[i]).fold(free / growing.len() as f32, f32::min);
                growing.iter().for_each(|&i| base[i] += step);
                free -= step * growing.len() as f32;
            }
        }
        None => base = limit,
    }

    let fractions: Vec<(usize, f32)> = tracks.iter().enumerate().filter_map(|(i, t)| fraction(t).map(|f| (i, f))).collect();
    if !fractions.is_empty() {
        let one = match room {
            Some(room) => {
                let mut flexible = fractions.clone();
                loop {
                    let taken: f32 = (0..tracks.len()).filter(|i| !flexible.iter().any(|(j, _)| j == i)).map(|i| base[i]).sum();
                    let factors: f32 = flexible.iter().map(|(_, f)| f).sum();
                    let one = ((room - gaps - taken) / factors.max(1.0)).max(0.0);
                    // A track that needs more than its share keeps what it has.
                    let before = flexible.len();
                    flexible.retain(|&(i, f)| base[i] <= one * f + 0.001);
                    if flexible.len() == before || flexible.is_empty() {
                        break one;
                    }
                }
            }
            None => {
                let by_track = fractions.iter().map(|&(i, f)| base[i] / f.max(1.0));
                let by_item = needs.iter().filter_map(|n| {
                    let factors: f32 = fractions.iter().filter(|(i, _)| (n.span.start..n.span.end()).contains(i)).map(|(_, f)| f).sum();
                    let others: f32 = (n.span.start..n.span.end()).filter(|i| !fractions.iter().any(|(j, _)| j == i)).map(|i| base[i]).sum();
                    (factors > 0.0).then(|| (n.max - others - gap * (n.span.count - 1) as f32) / factors.max(1.0))
                });
                by_track.chain(by_item).fold(0.0, f32::max)
            }
        };
        for (i, f) in fractions {
            base[i] = base[i].max(one * f);
        }
    } else if let (Some(room), true) = (room, stretch) {
        // Automatic tracks share what is left.
        let automatic: Vec<usize> = (0..tracks.len()).filter(|&i| tracks[i].max == Breadth::Auto).collect();
        let free = room - sum(&base);
        if free > 0.0 && !automatic.is_empty() {
            automatic.iter().for_each(|&i| base[i] += free / automatic.len() as f32);
        }
    }
    base
}
