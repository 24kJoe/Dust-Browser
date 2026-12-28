//! Tables. Columns get between their least and their greatest width, in proportion.

use dust_css::VerticalAlign;

use crate::boxes::BoxId;
use crate::engine::{Engine, Space};

#[derive(Clone, Copy, Default)]
struct Column {
    min: f32,
    max: f32,
    percent: f32,
    /// A cell in it says how wide it is, so it only gets more when all others do too.
    fixed: bool,
}

impl Engine<'_> {
    fn table_gap(&self, id: BoxId) -> f32 {
        let style = &self.at(id).style;
        if style.border_collapse { 0.0 } else { style.border_spacing }
    }

    fn cells(&self, id: BoxId) -> Vec<BoxId> {
        self.at(id).children.iter().copied().filter(|&c| self.at(c).cell.is_some()).collect()
    }

    fn table_columns(&mut self, id: BoxId, count: usize) -> Vec<Column> {
        let gap = self.table_gap(id);
        let mut columns = vec![Column::default(); count];
        let mut cells = self.cells(id);
        cells.sort_by_key(|&c| self.at(c).cell.as_ref().unwrap().columns);
        for id in cells {
            let cell = self.at(id).cell.clone().unwrap();
            let (min, max) = self.intrinsic(id);
            let width = &self.at(id).style.width;
            let percent = if width.has_percent() { width.or_zero(100.0) } else { 0.0 };
            let fixed = !width.has_percent() && !width.is_auto();
            let covered = &mut columns[cell.column..cell.column + cell.columns];
            let gaps = gap * (cell.columns - 1) as f32;
            let count = cell.columns as f32;
            let missing_min = min - gaps - covered.iter().map(|c| c.min).sum::<f32>();
            let missing_max = max - gaps - covered.iter().map(|c| c.max).sum::<f32>();
            let missing_percent = percent - covered.iter().map(|c| c.percent).sum::<f32>();
            for column in covered {
                column.min += missing_min.max(0.0) / count;
                column.max = (column.max + missing_max.max(0.0) / count).max(column.min);
                column.percent += missing_percent.max(0.0) / count;
                column.fixed |= fixed && cell.columns == 1;
            }
        }
        columns
    }

    pub fn intrinsic_table(&mut self, id: BoxId, count: usize) -> (f32, f32) {
        let gaps = self.table_gap(id) * (count + 1) as f32;
        let columns = self.table_columns(id, count);
        let min = columns.iter().map(|c| c.min).sum::<f32>();
        let mut max = columns.iter().map(|c| c.max).sum::<f32>();
        // "50%" of the table has to be enough for the content of that column.
        for column in columns.iter().filter(|c| c.percent > 0.0) {
            max = max.max((column.max * 100.0 / column.percent).min(100_000.0));
        }
        (min + gaps, max + gaps)
    }

    pub fn table(&mut self, id: BoxId, rows: usize, count: usize, inner: f32, known: Option<f32>) -> f32 {
        let gap = self.table_gap(id);
        let rtl = self.at(id).style.rtl;
        let (left, top) = (self.at(id).content_x(), self.at(id).content_y());
        let mut y = top;
        for child in self.at(id).children.clone() {
            if self.at(child).cell.is_none() {
                self.layout(child, Space::new(inner, None));
                let b = self.at(child);
                let (x, at) = (left + b.margin.left, y + b.margin.top);
                y += b.outer_height();
                self.move_to(child, x, at);
            }
        }
        if rows == 0 || count == 0 {
            return y - top;
        }

        let widths = share_width(self.table_columns(id, count), (inner - gap * (count + 1) as f32).max(0.0));
        let mut xs = vec![gap];
        for width in &widths {
            xs.push(xs.last().unwrap() + width + gap);
        }

        let mut heights = vec![0.0f32; rows];
        let mut cells: Vec<(BoxId, f32, f32)> = Vec::new();
        for id in self.cells(id) {
            let cell = self.at(id).cell.clone().unwrap();
            let width = xs[cell.column + cell.columns] - gap - xs[cell.column];
            let natural = self.height_in(id, Space { fixed_width: Some(width), ..Space::new(width, None) });
            cells.push((id, width, natural));
        }
        cells.sort_by_key(|(id, ..)| self.at(*id).cell.as_ref().unwrap().rows);
        for (id, _, natural) in &cells {
            let cell = self.at(*id).cell.as_ref().unwrap();
            let covered = &mut heights[cell.row..cell.row + cell.rows];
            let missing = natural - covered.iter().sum::<f32>() - gap * (cell.rows - 1) as f32;
            if missing > 0.0 {
                *covered.last_mut().unwrap() += missing;
            }
        }
        // A height for the whole table goes to the rows evenly.
        let used = (y - top) + heights.iter().sum::<f32>() + gap * (rows + 1) as f32;
        if let Some(extra) = known.map(|k| k - used).filter(|e| *e > 0.0) {
            heights.iter_mut().for_each(|h| *h += extra / rows as f32);
        }
        let mut ys = vec![y + gap];
        for height in &heights {
            ys.push(ys.last().unwrap() + height + gap);
        }
        for (id, width, natural) in cells {
            let cell = self.at(id).cell.clone().unwrap();
            let height = ys[cell.row + cell.rows] - gap - ys[cell.row];
            self.layout(id, Space { fixed_width: Some(width), fixed_height: Some(height), ..Space::new(width, None) });
            let x = if rtl { inner - xs[cell.column] - width } else { xs[cell.column] };
            self.move_to(id, left + x, ys[cell.row]);
            let spare = (height - natural).max(0.0);
            let down = match self.at(id).style.vertical_align {
                VerticalAlign::Middle => spare / 2.0,
                VerticalAlign::Bottom => spare,
                _ => 0.0,
            };
            if down > 0.0 {
                self.move_content(id, down);
            }
        }
        ys[rows] - top
    }

    pub(crate) fn move_content(&mut self, id: BoxId, down: f32) {
        for child in self.at(id).children.clone() {
            self.at_mut(child).rect.y += down;
        }
        for line in &mut self.at_mut(id).lines {
            line.y += down;
            line.texts.iter_mut().for_each(|t| t.rect.y += down);
            line.boxes.iter_mut().for_each(|b| b.rect.y += down);
        }
        self.forget(id);
    }
}

fn share_width(mut columns: Vec<Column>, room: f32) -> Vec<f32> {
    for column in columns.iter_mut().filter(|c| c.percent > 0.0) {
        column.max = (room * column.percent / 100.0).max(column.min);
        column.fixed = true;
    }
    let min: f32 = columns.iter().map(|c| c.min).sum();
    let max: f32 = columns.iter().map(|c| c.max).sum();
    if max > room {
        let part = if max > min { ((room - min) / (max - min)).max(0.0) } else { 0.0 };
        return columns.iter().map(|c| c.min + (c.max - c.min) * part).collect();
    }
    let extra = room - max;
    let flexible = columns.iter().any(|c| !c.fixed);
    let takes = |c: &Column| !flexible || !c.fixed;
    let weight: f32 = columns.iter().filter(|c| takes(c)).map(|c| c.max).sum();
    let count = columns.iter().filter(|c| takes(c)).count() as f32;
    columns
        .iter()
        .map(|c| {
            let share = if !takes(c) { 0.0 } else if weight > 0.0 { c.max / weight } else { 1.0 / count };
            c.max + extra * share
        })
        .collect()
}
