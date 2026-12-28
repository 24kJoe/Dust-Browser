//! Lines of text: collapsing spaces, breaking lines, and putting what is on them in place.

use std::rc::Rc;

use dust_html::Control;
use dust_css::{Clear, ComputedStyle, LineHeight, Overflow, TextAlign, TextTransform, VerticalAlign};
use dust_html::NodeId;

use crate::boxes::{BoxId, InlineBox, Item, Line, Rect, TextFragment};
use crate::engine::{Engine, Space};
use crate::{Font, FontMetrics};

/// The smallest thing a line is made of.
#[derive(Clone, Debug)]
pub(crate) enum Atom {
    /// A word, or a space.
    Text(Word),
    Open { node: Option<NodeId>, style: Rc<ComputedStyle>, font: Rc<Font> },
    Close { style: Rc<ComputedStyle> },
    Box { id: BoxId, wraps: bool },
    OutOfFlow(BoxId),
    Break(Clear),
    MayBreak,
    /// Where a float was that has its place, or waits for the end of the line.
    Done,
}

#[derive(Clone, Debug)]
pub(crate) struct Word {
    node: Option<NodeId>,
    start: usize,
    text: String,
    width: f32,
    is_space: bool,
    style: Rc<ComputedStyle>,
    /// Words of one text share theirs, which is how they are known to belong together.
    font: Rc<Font>,
}

/// Scripts without spaces, where a line can end after any character.
fn breaks_anywhere(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xA000..=0xA4CF
        | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0x20000..=0x3FFFD)
}

/// Punctuation that does not begin a line.
fn stays_behind(c: char) -> bool {
    "、。，．・：；？！）］｝〉》」』】〕ー々".contains(c)
}

fn transform(text: &str, how: TextTransform) -> String {
    match how {
        TextTransform::None => text.to_string(),
        TextTransform::Uppercase => text.to_uppercase(),
        TextTransform::Lowercase => text.to_lowercase(),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(text.len());
            let mut inside = false;
            for c in text.chars() {
                if c.is_alphanumeric() && !inside {
                    out.extend(c.to_uppercase());
                } else {
                    out.push(c);
                }
                inside = c.is_alphanumeric() || c == '\'' || c == '’';
            }
            out
        }
    }
}

/// Above and below the baseline, with the line height in place of the font's own.
pub(crate) fn leading(style: &ComputedStyle, metrics: FontMetrics) -> (f32, f32) {
    let own = metrics.ascent + metrics.descent;
    let height = match style.line_height {
        LineHeight::Normal => own + metrics.line_gap,
        LineHeight::Number(n) => n * style.font_size,
        LineHeight::Px(px) => px,
    };
    let half = (height - own) / 2.0;
    (metrics.ascent + half, metrics.descent + half)
}

/// Margin, border and padding at the start or end of an inline element.
fn edge(style: &ComputedStyle, left: bool) -> (f32, f32) {
    let (margin, border, padding) = if left {
        (&style.margin.left, style.border.left.width, &style.padding.left)
    } else {
        (&style.margin.right, style.border.right.width, &style.padding.right)
    };
    (margin.or_zero(0.0), border + padding.or_zero(0.0))
}

impl Engine<'_> {
    /// Cuts the items of a box into words, once.
    fn atoms(&mut self, id: BoxId, items: &[Item]) -> Rc<Vec<Atom>> {
        if let Some(done) = self.shaped.get(&id) {
            return done.clone();
        }
        let mut out = Vec::new();
        // Spaces at the start of a line and after another space go away.
        let mut after_space = true;
        for item in items {
            match item {
                Item::Text { node, style, text } => self.words(*node, style, text, &mut after_space, &mut out),
                Item::Open { node, style } => {
                    out.push(Atom::Open { node: *node, style: style.clone(), font: Rc::new(Font::of(style)) });
                }
                Item::Close { style } => out.push(Atom::Close { style: style.clone() }),
                Item::Break(clear) => {
                    out.push(Atom::Break(*clear));
                    after_space = true;
                }
                Item::MayBreak => out.push(Atom::MayBreak),
                Item::Box(inner) => {
                    out.push(Atom::Box { id: *inner, wraps: self.at(id).style.white_space.wraps() });
                    after_space = false;
                }
                Item::OutOfFlow(inner) => out.push(Atom::OutOfFlow(*inner)),
                Item::Block(_) => {}
            }
        }
        let out = Rc::new(out);
        self.shaped.insert(id, out.clone());
        out
    }

    fn words(&self, node: Option<NodeId>, style: &Rc<ComputedStyle>, text: &str, after_space: &mut bool, out: &mut Vec<Atom>) {
        let text = transform(text, style.text_transform);
        let font = Rc::new(Font::of(style));
        let space = self.input.text.width(" ", &font);
        let mode = style.white_space;
        let mut offset = 0;
        let mut column = 0;
        let mut word = String::new();
        let atom = |text: String, is_space: bool, offset: &mut usize| {
            let width = if is_space { space * text.len() as f32 } else { self.input.text.width(&text, &font) };
            let start = *offset;
            *offset += text.len();
            Atom::Text(Word { node, start, text, width, is_space, style: style.clone(), font: font.clone() })
        };
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                if !word.is_empty() {
                    out.push(atom(std::mem::take(&mut word), false, &mut offset));
                    *after_space = false;
                }
                if c == '\n' && mode.keeps_newlines() {
                    out.push(Atom::Break(Clear::None));
                    offset += 1;
                    column = 0;
                    *after_space = true;
                } else if mode.collapses() {
                    if !*after_space {
                        out.push(atom(" ".into(), true, &mut offset));
                    }
                    *after_space = true;
                } else if c != '\r' {
                    let count = if c == '\t' { 8 - column % 8 } else { 1 };
                    out.push(atom(" ".repeat(count), true, &mut offset));
                    column += count;
                }
                continue;
            }
            column += 1;
            match c {
                // A place to break a word, which shows nothing by itself.
                '\u{ad}' | '\u{200b}' => {
                    if !word.is_empty() {
                        out.push(atom(std::mem::take(&mut word), false, &mut offset));
                        *after_space = false;
                    }
                    if c == '\u{200b}' {
                        out.push(Atom::MayBreak);
                    }
                    continue;
                }
                _ => word.push(c),
            }
            let next = chars.peek().copied();
            let after_hyphen = matches!(c, '-' | '–' | '—') && word.chars().count() > 1 && next.is_some_and(char::is_alphanumeric);
            let next_free = next.is_some_and(|n| breaks_anywhere(n) && !stays_behind(n));
            let ideographic = breaks_anywhere(c) && next.is_some_and(|n| !stays_behind(n) && !n.is_ascii_punctuation());
            if after_hyphen || next_free || ideographic {
                out.push(atom(std::mem::take(&mut word), false, &mut offset));
                *after_space = false;
                if mode.wraps() {
                    out.push(Atom::MayBreak);
                }
            }
        }
        if !word.is_empty() {
            out.push(atom(word, false, &mut offset));
            *after_space = false;
        }
    }

    fn atom_width(&self, atom: &Atom) -> f32 {
        match atom {
            Atom::Text(word) => word.width,
            Atom::Open { style, .. } => edge(style, true).0 + edge(style, true).1,
            Atom::Close { style } => edge(style, false).0 + edge(style, false).1,
            Atom::Box { id, .. } => self.at(*id).outer_width(),
            _ => 0.0,
        }
    }

    pub fn intrinsic_lines(&mut self, id: BoxId, items: &[Item]) -> (f32, f32) {
        let atoms = self.atoms(id, items);
        let (mut min, mut max) = (0.0f32, 0.0f32);
        // The part without a break, and the whole line; spaces at the end don't count.
        let (mut part, mut line, mut spaces) = (0.0f32, 0.0f32, 0.0f32);
        for atom in atoms.iter() {
            match atom {
                Atom::Text(word) if word.is_space => {
                    spaces += word.width;
                    if word.style.white_space.wraps() {
                        min = min.max(part);
                        part = 0.0;
                    } else {
                        part += word.width;
                    }
                }
                Atom::MayBreak => {
                    min = min.max(part);
                    part = 0.0;
                }
                Atom::Break(_) => {
                    min = min.max(part);
                    max = max.max(line);
                    (part, line, spaces) = (0.0, 0.0, 0.0);
                }
                Atom::Box { id, wraps } => {
                    let (low, high) = self.intrinsic_outer(*id);
                    if *wraps {
                        min = min.max(part).max(low);
                        part = 0.0;
                    } else {
                        part += low;
                    }
                    line += spaces + high;
                    spaces = 0.0;
                }
                Atom::OutOfFlow(id) if self.at(*id).style.is_float() => {
                    let (low, high) = self.intrinsic_outer(*id);
                    min = min.max(low);
                    line += high;
                }
                Atom::Text(word) if word.style.break_all => {
                    min = min.max(word.font.size);
                    line += spaces + word.width;
                    spaces = 0.0;
                }
                other => {
                    let width = self.atom_width(other);
                    part += width;
                    line += spaces + width;
                    spaces = 0.0;
                }
            }
        }
        (min.max(part), max.max(line))
    }

    /// Fills a box with lines, and gives back how high they are together.
    pub fn lines(&mut self, id: BoxId, items: &[Item], inner: f32, known: Option<f32>) -> f32 {
        let mut atoms = (*self.atoms(id, items)).clone();
        for atom in &atoms {
            if let Atom::Box { id, .. } = atom {
                self.layout(*id, Space { shrink: true, ..Space::new(inner, known) });
            }
        }
        let style = self.style(id);
        let indent = style.text_indent.or_zero(inner);
        let mut lines = Vec::new();
        let clamp = style.clamped();
        let mut shown = None;
        let mut y = 0.0;
        let mut open: Vec<OpenElement> = Vec::new();
        let mut start = 0;
        let strut = leading(&style, self.input.text.metrics(&Font::of(&style)));
        let strut = strut.0 + strut.1;
        while start < atoms.len() {
            let indent = if lines.is_empty() { indent } else { 0.0 };
            let (left, top) = (self.at(id).content_x(), self.at(id).content_y());
            let (x0, y0) = (self.origin.0 + left, self.origin.1 + top);
            let edges = (x0, x0 + inner);
            let mut later: Vec<BoxId> = Vec::new();
            let mut height = strut;
            // Usually once; again when a float comes up in the line, or there is no room for it.
            let ((from, to), (end, next, forced)) = loop {
                let band = self.floats.band(y0 + y, height, edges);
                let room = band.1 - band.0 - indent;
                let found = self.break_line(&mut atoms, start, room);
                let mut used = 0.0;
                let mut fits = true;
                let mut float = None;
                let mut tallest = height;
                for (at, atom) in atoms.iter().enumerate().take(found.0).skip(start) {
                    match atom {
                        Atom::OutOfFlow(id) if self.at(*id).style.is_float() => {
                            float = Some((*id, at, used));
                            break;
                        }
                        Atom::Text(word) if word.is_space => used += word.width,
                        atom => {
                            used += self.atom_width(atom);
                            fits &= used <= room + 0.01;
                            if let Atom::Box { id, .. } = atom {
                                tallest = tallest.max(self.at(*id).outer_height());
                            }
                        }
                    }
                }
                if let Some((float, at, before)) = float {
                    atoms[at] = Atom::Done;
                    // Many in a row are not looked at again and again.
                    if at == start {
                        start += 1;
                    }
                    // Beside what is on the line already, or else below it.
                    self.layout(float, Space { shrink: true, ..Space::new(inner, known) });
                    if later.is_empty() && (before <= 0.01 || before + self.at(float).outer_width() <= room + 0.01) {
                        self.float(id, float, y, inner, known);
                    } else {
                        later.push(float);
                    }
                    continue;
                }
                if !fits && band != edges
                    && let Some(below) = self.floats.below(y0 + y)
                {
                    y = below - y0;
                    continue;
                }
                if tallest > height && self.floats.band(y0 + y, tallest, edges) != band {
                    height = tallest;
                    continue;
                }
                break (band, found);
            };
            let ends_paragraph = forced || next >= atoms.len();
            let clear = match atoms.get(end.wrapping_sub(1)) {
                Some(Atom::Break(clear)) if forced => *clear,
                _ => Clear::None,
            };
            let (pushed, room) = (from - x0, (to - from).max(0.0));
            // The last line that is shown of a shortened text says that there is more.
            if Some(lines.len() + 1) == clamp && atoms[next..].iter().any(|a| matches!(a, Atom::Box { .. }) || matches!(a, Atom::Text(w) if !w.is_space)) {
                self.end_with_dots(&mut atoms[start..end], room - indent);
            }
            let line = self.finish_line(&style, &mut atoms[start..end], &mut open, room, indent, forced, ends_paragraph, left + pushed, top + y);
            if let Some(mut line) = line {
                y += line.height;
                line.pushed = pushed;
                lines.push(line);
                if Some(lines.len()) == clamp {
                    shown = Some(y);
                }
            }
            for float in later {
                self.float(id, float, y, inner, known);
            }
            if let Some(cleared) = self.floats.cleared(clear) {
                y = y.max(cleared - y0);
            }
            start = next;
        }
        let first = lines.first().map(|l: &Line| l.y + l.baseline);
        let last = lines.last().map(|l: &Line| l.y + l.baseline);
        let b = self.at_mut(id);
        // An inline block stands on its last line, everything else on its first.
        b.baseline = if b.style.display == dust_css::Display::InlineBlock { last } else { first };
        b.lines = lines;
        // Those after it are still there, but the box ends before them.
        shown.unwrap_or(y)
    }

    /// Finds where the line that begins at `start` ends. Gives back the end, where the next line
    /// begins, and whether a `<br>` or line feed is what ended it.
    fn break_line(&self, atoms: &mut Vec<Atom>, start: usize, room: f32) -> (usize, usize, bool) {
        let mut x = 0.0;
        // The last place where the line could end.
        let mut fallback = None;
        let mut at = start;
        while at < atoms.len() {
            let width = self.atom_width(&atoms[at]);
            // Sums of widths are not exact; a hair too much is no reason for a new line.
            let fits = x + width <= room + 0.01;
            match &atoms[at] {
                Atom::Break(_) => return (at + 1, at + 1, true),
                Atom::MayBreak => fallback = Some(at + 1),
                Atom::Text(word) if word.is_space => {
                    if word.style.white_space.wraps() {
                        fallback = Some(at + 1);
                    }
                }
                Atom::Text(word) if !fits && word.style.white_space.wraps() && (word.style.break_all || (word.style.break_word && fallback.is_none())) => {
                    let mut cut = self.input.text.offset_at(&word.text, &word.font, (room - x).max(0.0));
                    while cut > 0 && x + self.input.text.width(&word.text[..cut], &word.font) > room + 0.01 {
                        cut = word.text[..cut].char_indices().last().map_or(0, |(i, _)| i);
                    }
                    if cut == 0 {
                        let has_content = atoms[start..at].iter().any(|a| matches!(a, Atom::Text(_) | Atom::Box { .. }));
                        if has_content {
                            return (at, at, false);
                        }
                        cut = word.text.chars().next().map_or(0, char::len_utf8);
                    }
                    if cut >= word.text.len() {
                        x += width;
                        at += 1;
                        fallback = Some(at);
                        continue;
                    }
                    let piece = |text: &str, start: usize| {
                        let width = self.input.text.width(text, &word.font);
                        Atom::Text(Word { text: text.to_string(), start, width, ..word.clone() })
                    };
                    let (a, b) = (piece(&word.text[..cut], word.start), piece(&word.text[cut..], word.start + cut));
                    atoms[at] = a;
                    atoms.insert(at + 1, b);
                    return (at + 1, at + 1, false);
                }
                Atom::Box { wraps: true, .. } => {
                    if !fits && at > start {
                        fallback = Some(at);
                    }
                    if !fits && fallback.is_some() {
                        return self.end_at(atoms, fallback.unwrap());
                    }
                    x += width;
                    at += 1;
                    fallback = Some(at);
                    continue;
                }
                Atom::Text(_) | Atom::Box { .. } => {
                    if !fits && let Some(end) = fallback {
                        return self.end_at(atoms, end);
                    }
                }
                _ => {}
            }
            x += width;
            at += 1;
        }
        (atoms.len(), atoms.len(), false)
    }

    /// Ends a line at `end`. Closing tags right after still belong to it, and spaces are dropped.
    fn end_at(&self, atoms: &[Atom], end: usize) -> (usize, usize, bool) {
        let mut next = end;
        while let Some(Atom::Close { .. }) = atoms.get(next) {
            next += 1;
        }
        (next, next, false)
    }

    /// Puts the atoms of one line in place. Nothing if there is nothing on it.
    #[allow(clippy::too_many_arguments)]
    fn finish_line(
        &mut self,
        style: &Rc<ComputedStyle>,
        atoms: &mut [Atom],
        open: &mut Vec<OpenElement>,
        inner: f32,
        indent: f32,
        forced: bool,
        ends_paragraph: bool,
        left: f32,
        top: f32,
    ) -> Option<Line> {
        // Spaces that collapse are not shown at the start and the end of a line.
        for backwards in [false, true] {
            for i in 0..atoms.len() {
                let i = if backwards { atoms.len() - 1 - i } else { i };
                match &mut atoms[i] {
                    Atom::Text(word) if word.is_space && word.style.white_space.collapses() => {
                        word.text.clear();
                        word.width = 0.0;
                    }
                    Atom::Text(_) | Atom::Box { .. } => break,
                    _ => {}
                }
            }
        }
        let mut used: f32 = atoms.iter().map(|a| self.atom_width(a)).sum();
        // Kept spaces hang over the edge.
        let hanging: f32 = atoms
            .iter()
            .rev()
            .map_while(|a| match a {
                Atom::Text(word) if word.is_space => Some(word.width),
                Atom::Close { .. } | Atom::Break(_) => Some(0.0),
                _ => None,
            })
            .sum();
        if style.ellipsis && style.overflow_x != Overflow::Visible && used > inner - indent + 0.5 {
            self.cut_with_ellipsis(atoms, inner - indent);
            used = atoms.iter().map(|a| self.atom_width(a)).sum();
        }

        // How high: everything counts from one baseline.
        let strut = leading(style, self.input.text.metrics(&Font::of(style)));
        let (mut above, mut below) = strut;
        let mut has_content = forced;
        let mut shifts: Vec<f32> = open.iter().map(|o| o.shift).collect();
        let mut to_edges = Vec::new();
        for atom in atoms.iter() {
            let shift = shifts.last().copied().unwrap_or(0.0);
            match atom {
                Atom::Text(word) if word.text.is_empty() => {}
                Atom::Text(word) => {
                    has_content = true;
                    let (a, b) = leading(&word.style, self.input.text.metrics(&word.font));
                    above = above.max(a + shift);
                    below = below.max(b - shift);
                }
                Atom::Open { style, font, .. } => {
                    has_content |= edge(style, true).1 != 0.0;
                    let raise = match style.vertical_align {
                        VerticalAlign::Sub => -0.2 * font.size,
                        VerticalAlign::Super => 0.4 * font.size,
                        VerticalAlign::Px(px) => px,
                        _ => 0.0,
                    };
                    shifts.push(shift + raise);
                }
                Atom::Close { .. } => {
                    shifts.pop();
                }
                Atom::Box { id, .. } => {
                    has_content = true;
                    let (a, b) = self.around_baseline(*id, style, shift);
                    if matches!(self.at(*id).style.vertical_align, VerticalAlign::Top | VerticalAlign::Bottom) {
                        to_edges.push(a + b);
                    } else {
                        above = above.max(a);
                        below = below.max(b);
                    }
                }
                _ => {}
            }
        }
        for height in to_edges {
            below = below.max(height - above);
        }

        let free = inner - indent - (used - hanging);
        let align = match (style.text_align, style.rtl) {
            (TextAlign::Start, false) | (TextAlign::End, true) => TextAlign::Left,
            (TextAlign::Start, true) | (TextAlign::End, false) => TextAlign::Right,
            (TextAlign::Justify, rtl) if ends_paragraph || free <= 0.0 => if rtl { TextAlign::Right } else { TextAlign::Left },
            (other, _) => other,
        };
        let spaces = atoms.iter().filter(|a| matches!(a, Atom::Text(w) if w.is_space && w.width > 0.0)).count();
        let stretch = if align == TextAlign::Justify && spaces > 0 { free / spaces as f32 } else { 0.0 };
        // Counted from where the line begins, which is the right side for right-to-left text.
        let mut x = indent
            + match (align, style.rtl) {
                (TextAlign::Center, _) => (free / 2.0).max(0.0),
                (TextAlign::Right, false) | (TextAlign::Left, true) => free.max(0.0),
                _ => 0.0,
            };
        let mirror = |x: f32, width: f32| left + if style.rtl { inner - x - width } else { x };

        let mut line = Line { y: top, height: above + below, baseline: above, broken: forced, ..Line::default() };
        if has_content {
            for element in open.iter_mut() {
                element.from = x;
                element.first = false;
            }
        }
        for atom in atoms.iter() {
            let width = self.atom_width(atom);
            let shift = open.last().map_or(0.0, |o| o.shift);
            match atom {
                Atom::Text(word) if word.text.is_empty() => {}
                Atom::Text(word) => {
                    let wide = width + if word.is_space { stretch } else { 0.0 };
                    let metrics = self.input.text.metrics(&word.font);
                    let joins = stretch == 0.0
                        && line.texts.last().is_some_and(|t: &TextFragment| {
                            Rc::ptr_eq(&t.font, &word.font) && t.node == word.node && t.start + t.text.len() == word.start
                        });
                    if joins {
                        let last = line.texts.last_mut().unwrap();
                        last.text.push_str(&word.text);
                        last.rect.width += wide;
                        if style.rtl {
                            last.rect.x -= wide;
                        }
                    } else {
                        line.texts.push(TextFragment {
                            node: word.node,
                            start: word.start,
                            text: word.text.clone(),
                            rect: Rect::new(mirror(x, wide), top + above - shift - metrics.ascent, wide, metrics.ascent + metrics.descent),
                            baseline: metrics.ascent,
                            font: word.font.clone(),
                            style: word.style.clone(),
                        });
                    }
                    x += wide;
                    continue;
                }
                Atom::Open { node, style, font } => {
                    let raise = match style.vertical_align {
                        VerticalAlign::Sub => -0.2 * font.size,
                        VerticalAlign::Super => 0.4 * font.size,
                        VerticalAlign::Px(px) => px,
                        _ => 0.0,
                    };
                    open.push(OpenElement {
                        node: *node,
                        style: style.clone(),
                        font: font.clone(),
                        shift: shift + raise,
                        from: x + edge(style, true).0,
                        first: true,
                    });
                }
                Atom::Close { .. } => {
                    if let Some(element) = open.pop() {
                        let to = x + edge(&element.style, false).1;
                        line.boxes.push(self.inline_box(&element, to, true, above, top, &mirror));
                    }
                }
                Atom::Box { id, .. } => {
                    let (a, _) = self.around_baseline(*id, style, shift);
                    let b = self.at(*id);
                    let y = match b.style.vertical_align {
                        VerticalAlign::Top => top,
                        VerticalAlign::Bottom => top + line.height - b.outer_height(),
                        _ => top + above - a,
                    };
                    let (place, margin) = (mirror(x, width), b.margin);
                    self.move_to(*id, place + margin.left, y + margin.top);
                }
                Atom::OutOfFlow(id) => self.move_to(*id, mirror(x, 0.0), top),
                Atom::Break(_) | Atom::MayBreak | Atom::Done => {}
            }
            x += width;
        }
        for element in open.iter().rev() {
            line.boxes.push(self.inline_box(element, x, false, above, top, &mirror));
        }
        // The outer elements are to be painted first.
        line.boxes.reverse();
        has_content.then_some(line)
    }

    fn inline_box(&self, element: &OpenElement, to: f32, last: bool, above: f32, top: f32, mirror: &dyn Fn(f32, f32) -> f32) -> InlineBox {
        let metrics = self.input.text.metrics(&element.font);
        let style = &element.style;
        let over = style.padding.top.or_zero(0.0) + style.border.top.width;
        let under = style.padding.bottom.or_zero(0.0) + style.border.bottom.width;
        let width = (to - element.from).max(0.0);
        InlineBox {
            node: element.node,
            style: style.clone(),
            rect: Rect::new(
                mirror(element.from, width),
                top + above - element.shift - metrics.ascent - over,
                width,
                metrics.ascent + metrics.descent + over + under,
            ),
            first: element.first,
            last,
        }
    }

    /// How far a box in a line reaches above and below the baseline.
    fn around_baseline(&self, id: BoxId, line: &ComputedStyle, shift: f32) -> (f32, f32) {
        let b = self.at(id);
        let height = b.outer_height();
        let above = match b.style.vertical_align {
            VerticalAlign::Middle => height / 2.0 + line.font_size * 0.25,
            VerticalAlign::Top | VerticalAlign::Bottom => return (0.0, height),
            ref other => {
                let raise = match other {
                    VerticalAlign::Sub => -0.2 * line.font_size,
                    VerticalAlign::Super => 0.4 * line.font_size,
                    VerticalAlign::Px(px) => *px,
                    _ => 0.0,
                };
                // Without a line of text in it, it stands on its lower margin edge.
                let baseline = match b.node.and_then(|n| self.input.doc.control(n)) {
                    // Boxes to tick stand on the line themselves, not on their margin.
                    Some(Control::Checkbox | Control::Radio) => height - b.margin.bottom,
                    // Fields scroll, but still belong to the text around them.
                    Some(c) if c != Control::Area => b.baseline.map_or(height, |at| b.margin.top + at),
                    _ => b.baseline.filter(|_| !b.style.clips()).map_or(height, |at| b.margin.top + at),
                };
                baseline + raise + shift
            }
        };
        (above, height - above)
    }

    /// Where the `left`th line in a box and the blocks in it ends, counted from the box.
    pub fn end_of_line(&self, id: BoxId, left: &mut usize) -> Option<f32> {
        let b = self.at(id);
        for line in &b.lines {
            *left -= 1;
            if *left == 0 {
                return Some(line.y + line.height);
            }
        }
        if matches!(b.kind, crate::boxes::Kind::Inline(_)) {
            return None;
        }
        b.children.iter().filter(|&&c| !self.at(c).independent).find_map(|&c| Some(self.at(c).rect.y + self.end_of_line(c, left)?))
    }

    /// Puts "…" at the end of a line, in place of what has no room beside it.
    fn end_with_dots(&self, atoms: &mut [Atom], room: f32) {
        for atom in atoms.iter_mut().rev() {
            match atom {
                Atom::Text(word) if word.is_space => {
                    word.text.clear();
                    word.width = 0.0;
                }
                Atom::Text(_) | Atom::Box { .. } => break,
                _ => {}
            }
        }
        let used: f32 = atoms.iter().map(|a| self.atom_width(a)).sum();
        let Some(Atom::Text(last)) = atoms.iter_mut().rev().find(|a| matches!(a, Atom::Text(w) if !w.is_space)) else { return };
        let mut text = last.text.clone();
        text.push('…');
        let width = self.input.text.width(&text, &last.font);
        if used - last.width + width <= room + 0.5 {
            (last.text, last.width) = (text, width);
        } else {
            self.cut_with_ellipsis(atoms, room);
        }
    }

    /// Cuts a line off where "…" still fits after it.
    fn cut_with_ellipsis(&self, atoms: &mut [Atom], room: f32) {
        let mut x = 0.0;
        let mut done = false;
        for atom in atoms.iter_mut() {
            let Atom::Text(word) = atom else {
                x += self.atom_width(atom);
                continue;
            };
            if done {
                word.text.clear();
                word.width = 0.0;
                continue;
            }
            let dots = self.input.text.width("…", &word.font);
            if x + word.width + dots > room {
                let mut cut = self.input.text.offset_at(&word.text, &word.font, (room - x - dots).max(0.0));
                while cut > 0 && x + self.input.text.width(&word.text[..cut], &word.font) + dots > room {
                    cut = word.text[..cut].char_indices().last().map_or(0, |(i, _)| i);
                }
                word.text.truncate(cut);
                word.text.push('…');
                word.width = self.input.text.width(&word.text, &word.font);
                word.is_space = false;
                done = true;
            }
            x += word.width;
        }
    }
}

/// An inline element that has begun and not ended yet.
struct OpenElement {
    node: Option<NodeId>,
    style: Rc<ComputedStyle>,
    font: Rc<Font>,
    /// How far its baseline is raised, all in all.
    shift: f32,
    from: f32,
    first: bool,
}
