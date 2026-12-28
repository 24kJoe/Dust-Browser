//! Makes boxes out of elements.

use std::rc::Rc;

use dust_css::{ComputedStyle, Display, Float, ListStyle, Overflow, PseudoElement};
use dust_html::{Control, Document, NodeId};

use crate::boxes::{BoxId, Cell, Item, Kind, LayoutBox, Rect, TextFragment};
use crate::{Font, ImageState, Input};

/// How many pixels a `<canvas>` says that it has.
pub fn canvas_size(doc: &Document, node: NodeId) -> (u32, u32) {
    let number = |name: &str, usual: u32| {
        let text = doc.attr(node, name).unwrap_or("").trim();
        let text = text.strip_prefix('+').unwrap_or(text);
        let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
        text[..end].parse().unwrap_or(usual)
    };
    (number("width", 300), number("height", 150))
}

pub(crate) fn build(input: &Input) -> (Vec<LayoutBox>, BoxId) {
    let mut builder = Builder { input, boxes: Vec::new(), open: crate::window_scroller(input.doc, input.styles) };
    let html = input.doc.html().and_then(|n| Some((n, input.styles.get(n)?.clone())));
    let root = match html {
        Some((node, style)) if style.display != Display::None => builder.element(node, &style, true),
        _ => builder.add(LayoutBox::new(None, Rc::new(ComputedStyle::initial()), Kind::Block)),
    };
    builder.boxes[root.0].independent = true;
    (builder.boxes, root)
}

struct Builder<'a> {
    input: &'a Input<'a>,
    /// It is the window that scrolls or cuts off, and not this element.
    open: Option<NodeId>,
    boxes: Vec<LayoutBox>,
}

/// Spans beyond this only come from mistakes and malice.
const MAX_SPAN: usize = 1000;

fn anonymous(parent: &ComputedStyle) -> Rc<ComputedStyle> {
    let mut style = ComputedStyle::inheriting(parent);
    style.display = Display::Block;
    Rc::new(style)
}

/// Whether a run of items shows nothing. In flex boxes and grids (`single`) no white space does.
fn is_blank(items: &[Item], single: bool) -> bool {
    items.iter().all(|item| match item {
        Item::Text { text, style, .. } => (single || style.white_space.collapses()) && text.bytes().all(|b| b.is_ascii_whitespace()),
        Item::Open { style, .. } => {
            let no = |l: &dust_css::Length| l.resolve(0.0) == Some(0.0);
            no(&style.padding.left) && no(&style.padding.right) && style.border.left.width + style.border.right.width == 0.0
        }
        Item::Close { .. } | Item::OutOfFlow(_) => true,
        _ => false,
    })
}

impl Builder<'_> {
    fn doc(&self) -> &Document {
        self.input.doc
    }

    fn add(&mut self, new: LayoutBox) -> BoxId {
        self.boxes.push(new);
        BoxId(self.boxes.len() - 1)
    }

    /// The box of an element. `block` makes a block even of an inline one.
    fn element(&mut self, node: NodeId, style: &Rc<ComputedStyle>, block: bool) -> BoxId {
        let mut style = style.clone();
        if block && style.display != style.display.blockified() {
            let display = style.display.blockified();
            Rc::make_mut(&mut style).display = display;
        }
        if self.open == Some(node) && style.clips() {
            let new = Rc::make_mut(&mut style);
            (new.overflow_x, new.overflow_y) = (Overflow::Visible, Overflow::Visible);
        }
        if style.clamped().is_some() {
            let new = Rc::make_mut(&mut style);
            new.display = if new.display == Display::InlineFlex { Display::InlineBlock } else { Display::Block };
            new.flow_root = true;
        }
        if let Some(kind) = self.replaced(node) {
            let mut new = LayoutBox::new(Some(node), style, kind);
            new.independent = true;
            return self.add(new);
        }
        if matches!(style.display, Display::Table | Display::InlineTable) {
            return self.table(node, &style);
        }
        let single = matches!(style.display, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid);
        let mut items = Vec::new();
        let marker = if style.list_item { self.marker(node, &style) } else { None };
        if let Some(text) = marker.as_ref().filter(|_| style.list_inside) {
            items.push(Item::Text { node: None, style: style.clone(), text: text.clone() });
        }
        self.content(node, &style, single, &mut items);
        let independent = style.clips() || style.flow_root || style.container != dust_css::ContainerType::Normal || !matches!(style.display, Display::Block) || style.is_out_of_flow() || style.is_float();
        let id = self.container(Some(node), &style, single, items);
        self.boxes[id.0].independent = independent;
        if let Some(text) = marker.filter(|_| !style.list_inside) {
            let font = Rc::new(Font::of(&style));
            let fragment = TextFragment { node: None, start: 0, text, rect: Rect::default(), baseline: 0.0, font, style };
            self.boxes[id.0].marker = Some(fragment);
        }
        id
    }

    /// Images, and whatever else is not made of boxes.
    fn replaced(&self, node: NodeId) -> Option<Kind> {
        let element = self.doc().element(node)?;
        let sized = |width: f32, height: f32| Kind::Replaced {
            width,
            height,
            ratio: (width > 0.0 && height > 0.0).then_some(width / height),
            fills: false,
        };
        // Only a shape, but no size; such pictures are as wide as there is room.
        let shaped = |width: f32, height: f32| Kind::Replaced { width: 300.0, height: 150.0, ratio: Some(width / height), fills: true };
        match element.name.as_str() {
            "img" => match (self.input.images)(node) {
                ImageState::Ready(width, height) => Some(sized(width, height)),
                ImageState::Shape(width, height) => Some(shaped(width, height)),
                ImageState::Loading | ImageState::Failed => {
                    // The two attributes give the shape before the image is there.
                    let number = |name| element.attr(name).and_then(|v| v.trim().parse::<f32>().ok());
                    let ratio = number("width").zip(number("height")).map(|(w, h)| w / h).filter(|r| r.is_finite() && *r > 0.0);
                    Some(Kind::Replaced { width: 0.0, height: 0.0, ratio, fills: false })
                }
            },
            "svg" => {
                let numbers: Vec<f32> =
                    element.attr("viewbox").unwrap_or("").split(|c: char| c == ',' || c.is_ascii_whitespace()).filter_map(|n| n.parse().ok()).collect();
                Some(match numbers.as_slice() {
                    [_, _, width, height] if *width > 0.0 && *height > 0.0 => shaped(*width, *height),
                    _ => sized(300.0, 150.0),
                })
            }
            "canvas" => {
                let (width, height) = canvas_size(self.doc(), node);
                Some(sized(width as f32, height as f32))
            }
            "video" => match (self.input.images)(node) {
                ImageState::Ready(width, height) if width > 0.0 && height > 0.0 => Some(sized(width, height)),
                _ => Some(sized(300.0, 150.0)),
            },
            "audio" => Some(sized(300.0, 40.0)),
            "iframe" | "embed" | "object" => Some(sized(300.0, 150.0)),
            _ => None,
        }
    }

    /// Collects what is in an element. `single` is for flex and grid containers, where every
    /// element is an item of its own.
    fn content(&mut self, node: NodeId, style: &Rc<ComputedStyle>, single: bool, out: &mut Vec<Item>) {
        self.pseudo(node, PseudoElement::Before, single, out);
        if self.field(node, style, out) {
            return;
        }
        for &child in self.input.doc.shown_children(node) {
            if let Some(text) = self.doc().text(child) {
                out.push(Item::Text { node: Some(child), style: style.clone(), text: text.to_string() });
                continue;
            }
            let Some(style) = self.input.styles.get(child).cloned() else { continue };
            self.child(child, style, single, out);
        }
        self.pseudo(node, PseudoElement::After, single, out);
    }

    /// What a field shows. Its text belongs to the field itself, which is how the cursor finds
    /// its place in it.
    fn field(&mut self, node: NodeId, style: &Rc<ComputedStyle>, out: &mut Vec<Item>) -> bool {
        let doc = self.doc();
        let Some(control) = doc.control(node) else { return false };
        let fixed = |text: String| Item::Text { node: None, style: style.clone(), text };
        let label = |or: &str| fixed(doc.attr(node, "value").unwrap_or(or).to_string());
        match control {
            _ if doc.name(node) == "button" => return false,
            Control::Text | Control::Password | Control::Area => {
                let text = doc.shown_value(node);
                if text.is_empty() {
                    if let Some(hint) = doc.attr(node, "placeholder").filter(|p| !p.is_empty()) {
                        let mut style = style.clone();
                        let color = &mut Rc::make_mut(&mut style).color;
                        color.a = (color.a as f32 * 0.55) as u8;
                        out.push(Item::Text { node: None, style, text: hint.to_string() });
                    } else {
                        // The field is as high as a line all the same.
                        out.push(fixed(" ".into()));
                    }
                } else {
                    // An empty line at the end has a height too.
                    let open = text.ends_with('\n');
                    out.push(Item::Text { node: Some(node), style: style.clone(), text });
                    out.extend(open.then(|| fixed(" ".into())));
                }
            }
            Control::Submit if doc.attr(node, "type").is_some_and(|t| t.eq_ignore_ascii_case("image")) => {
                out.push(fixed(doc.attr(node, "alt").unwrap_or("Submit").to_string()));
            }
            Control::Submit => out.push(label("Submit")),
            Control::Reset => out.push(label("Reset")),
            Control::Button => out.push(label("")),
            Control::Select if doc.is_list(node) => return false,
            Control::Select => {
                let chosen = doc.selected_options(node).first().map_or(String::new(), |&o| doc.option_label(o));
                out.push(fixed(if chosen.is_empty() { " ".into() } else { chosen }));
            }
            Control::File => out.push(fixed(match doc.files(node) {
                [] => "Choose a file…".into(),
                [one] => one.name.clone(),
                all => format!("{} files", all.len()),
            })),
            Control::Checkbox | Control::Radio | Control::Hidden | Control::Other => {}
        }
        true
    }

    fn child(&mut self, node: NodeId, style: Rc<ComputedStyle>, single: bool, out: &mut Vec<Item>) {
        match self.doc().name(node) {
            "br" => return out.push(Item::Break(style.clear)),
            "wbr" => return out.push(Item::MayBreak),
            _ => {}
        }
        match style.display {
            Display::None | Display::TableColumn => {}
            Display::Contents => self.content(node, &style, single, out),
            _ if style.is_out_of_flow() => {
                let id = self.element(node, &style, true);
                out.push(Item::OutOfFlow(id));
            }
            _ if single => {
                let mut style = style;
                if style.is_float() {
                    // The items of these containers don't float.
                    Rc::make_mut(&mut style).float = Float::None;
                }
                if style.z_index.is_some() {
                    Rc::make_mut(&mut style).ranked = true;
                }
                let id = self.element(node, &style, true);
                self.boxes[id.0].independent = true;
                out.push(Item::Block(id));
            }
            _ if style.is_float() => {
                let id = self.element(node, &style, true);
                self.boxes[id.0].independent = true;
                out.push(Item::OutOfFlow(id));
            }
            Display::Inline if self.alt_text(node).is_some() => {
                let text = self.alt_text(node).unwrap();
                out.push(Item::Open { node: Some(node), style: style.clone() });
                out.push(Item::Text { node: None, style: style.clone(), text });
                out.push(Item::Close { style });
            }
            Display::Inline if self.replaced(node).is_none() => {
                out.push(Item::Open { node: Some(node), style: style.clone() });
                self.content(node, &style, false, out);
                out.push(Item::Close { style });
            }
            display if display.is_inline_level() => {
                let auto = style.width.is_auto() || style.height.is_auto();
                if let Some(text) = self.alt_text(node).filter(|_| auto) {
                    return out.push(Item::Text { node: None, style, text });
                }
                let id = self.element(node, &style, false);
                self.boxes[id.0].independent = true;
                out.push(Item::Box(id));
            }
            _ => {
                let id = self.element(node, &style, false);
                out.push(Item::Block(id));
            }
        }
    }

    /// What stands in for an image that could not be loaded and has no size.
    fn alt_text(&self, node: NodeId) -> Option<String> {
        let element = self.doc().element(node).filter(|e| e.name == "img")?;
        let sized = element.attr("width").is_some() && element.attr("height").is_some();
        let alt = element.attr("alt").filter(|a| !a.trim().is_empty() && !sized)?;
        ((self.input.images)(node) == ImageState::Failed).then(|| alt.to_string())
    }

    fn pseudo(&mut self, node: NodeId, which: PseudoElement, single: bool, out: &mut Vec<Item>) {
        let Some(mut style) = self.input.styles.pseudo(node, which).cloned() else { return };
        if single && style.is_float() {
            Rc::make_mut(&mut style).float = Float::None;
        }
        let leaves = style.is_out_of_flow() || style.is_float();
        let text = style.content.clone().unwrap_or_default();
        let inner = (!text.is_empty()).then(|| Item::Text { node: None, style: style.clone(), text });
        if style.display == Display::Inline && !single && !leaves {
            out.push(Item::Open { node: None, style: style.clone() });
            out.extend(inner);
            out.push(Item::Close { style });
            return;
        }
        let id = self.container(None, &style, false, inner.into_iter().collect());
        self.boxes[id.0].independent = true;
        out.push(if leaves {
            Item::OutOfFlow(id)
        } else if style.display.is_inline_level() && !single {
            Item::Box(id)
        } else {
            Item::Block(id)
        });
    }

    /// A box with these items: lines if there are no blocks in it, and otherwise blocks,
    /// with the loose text between them in blocks without an element.
    fn container(&mut self, node: Option<NodeId>, style: &Rc<ComputedStyle>, single: bool, items: Vec<Item>) -> BoxId {
        let kind = match style.display {
            Display::Flex | Display::InlineFlex => Kind::Flex,
            Display::Grid | Display::InlineGrid => Kind::Grid,
            _ => Kind::Block,
        };
        if !single && !matches!(kind, Kind::Flex | Kind::Grid) && !items.iter().any(|i| matches!(i, Item::Block(_))) {
            return self.lines(node, style, items);
        }
        let mut children = Vec::new();
        let mut run: Vec<Item> = Vec::new();
        // The inline elements around the current place; a block inside them cuts them in two.
        let mut open: Vec<Item> = Vec::new();
        for item in items {
            match item {
                Item::Block(id) => {
                    run.extend(open.iter().rev().filter_map(|o| match o {
                        Item::Open { style, .. } => Some(Item::Close { style: style.clone() }),
                        _ => None,
                    }));
                    self.finish_run(style, std::mem::replace(&mut run, open.clone()), &mut children);
                    children.push(id);
                }
                Item::OutOfFlow(id) if single => children.push(id),
                other => {
                    match &other {
                        Item::Open { .. } => open.push(other.clone()),
                        Item::Close { .. } => {
                            open.pop();
                        }
                        _ => {}
                    }
                    run.push(other);
                }
            }
        }
        self.finish_run(style, run, &mut children);
        let mut new = LayoutBox::new(node, style.clone(), kind);
        new.children = children;
        self.add(new)
    }

    fn finish_run(&mut self, parent: &Rc<ComputedStyle>, run: Vec<Item>, children: &mut Vec<BoxId>) {
        if is_blank(&run, matches!(parent.display, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid)) {
            children.extend(run.iter().filter_map(|i| if let Item::OutOfFlow(id) = i { Some(*id) } else { None }));
            return;
        }
        let id = self.lines(None, &anonymous(parent), run);
        children.push(id);
    }

    fn lines(&mut self, node: Option<NodeId>, style: &Rc<ComputedStyle>, items: Vec<Item>) -> BoxId {
        let children = items.iter().filter_map(|i| if let Item::Box(id) | Item::OutOfFlow(id) = i { Some(*id) } else { None });
        let mut new = LayoutBox::new(node, style.clone(), Kind::Block);
        new.children = children.collect();
        new.kind = Kind::Inline(Rc::new(items));
        self.add(new)
    }

    /// The bullet or the number in front of a list item.
    fn marker(&self, node: NodeId, style: &ComputedStyle) -> Option<String> {
        Some(match &style.list_style {
            ListStyle::None => return None,
            ListStyle::Disc => "•".into(),
            ListStyle::Circle => "◦".into(),
            ListStyle::Square => "▪".into(),
            ListStyle::Text(text) => text.clone(),
            numbered => {
                let number = self.ordinal(node);
                let text = match numbered {
                    ListStyle::LowerAlpha => letters(number),
                    ListStyle::UpperAlpha => letters(number).to_uppercase(),
                    ListStyle::LowerRoman => roman(number),
                    ListStyle::UpperRoman => roman(number).to_uppercase(),
                    _ => number.to_string(),
                };
                format!("{text}.")
            }
        })
    }

    fn ordinal(&self, node: NodeId) -> i32 {
        let doc = self.doc();
        let Some(list) = doc.parent(node) else { return 1 };
        let mut number = doc.attr(list, "start").and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(1).saturating_sub(1);
        for &item in doc.children(list).iter().filter(|&&c| doc.name(c) == "li") {
            number = doc.attr(item, "value").and_then(|v| v.trim().parse().ok()).unwrap_or(number.saturating_add(1));
            if item == node {
                break;
            }
        }
        number
    }

    /// A table: its rows and row groups have no boxes, only the cells do.
    fn table(&mut self, node: NodeId, style: &Rc<ComputedStyle>) -> BoxId {
        let mut rows: Vec<(Vec<Rc<ComputedStyle>>, Vec<BoxId>)> = Vec::new();
        let mut captions = Vec::new();
        self.table_rows(node, &[], &mut rows, &mut captions);

        // Cells that reach down take places in the rows after theirs.
        let mut taken: Vec<Vec<bool>> = vec![Vec::new(); rows.len()];
        let mut children = captions;
        let mut columns = 0;
        for row in 0..rows.len() {
            let mut column = 0;
            for id in std::mem::take(&mut rows[row].1) {
                let span = |name| {
                    let node = self.boxes[id.0].node;
                    node.and_then(|n| self.doc().attr(n, name)?.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_SPAN)
                };
                let (wide, high) = (span("colspan"), span("rowspan").min(rows.len() - row));
                while taken[row].get(column) == Some(&true) {
                    column += 1;
                }
                for line in &mut taken[row..row + high] {
                    if line.len() < column + wide {
                        line.resize(column + wide, false);
                    }
                    line[column..column + wide].fill(true);
                }
                let new = &mut self.boxes[id.0];
                new.cell = Some(Cell { row, column, rows: high, columns: wide });
                new.behind = rows[row].0.clone();
                new.independent = true;
                children.push(id);
                column += wide;
                columns = columns.max(column);
            }
        }
        let mut new = LayoutBox::new(Some(node), style.clone(), Kind::Table { rows: rows.len(), columns });
        new.children = children;
        new.independent = true;
        self.add(new)
    }

    #[allow(clippy::type_complexity)]
    fn table_rows(
        &mut self,
        node: NodeId,
        behind: &[Rc<ComputedStyle>],
        rows: &mut Vec<(Vec<Rc<ComputedStyle>>, Vec<BoxId>)>,
        captions: &mut Vec<BoxId>,
    ) {
        // Cells and other content right in the table or in a row group share a row.
        let mut loose = false;
        for &child in self.input.doc.shown_children(node) {
            let Some(style) = self.input.styles.get(child).cloned() else { continue };
            match style.display {
                Display::None | Display::TableColumn => continue,
                Display::TableRowGroup | Display::Contents => {
                    let inner: Vec<_> = behind.iter().cloned().chain([style]).collect();
                    self.table_rows(child, &inner, rows, captions);
                    loose = false;
                }
                Display::TableRow => {
                    let mut cells = Vec::new();
                    for &cell in self.input.doc.shown_children(child) {
                        let Some(cell_style) = self.input.styles.get(cell).cloned() else { continue };
                        if !matches!(cell_style.display, Display::None | Display::TableColumn) && !cell_style.is_out_of_flow() {
                            cells.push(self.element(cell, &cell_style, true));
                        }
                    }
                    rows.push((behind.iter().cloned().chain([style]).collect(), cells));
                    loose = false;
                }
                Display::TableCaption => captions.push(self.element(child, &style, true)),
                _ => {
                    let id = self.element(child, &style, true);
                    if !loose {
                        rows.push((behind.to_vec(), Vec::new()));
                        loose = true;
                    }
                    rows.last_mut().unwrap().1.push(id);
                }
            }
        }
    }
}

fn letters(number: i32) -> String {
    if number < 1 {
        return number.to_string();
    }
    let mut left = number;
    let mut out = Vec::new();
    while left > 0 {
        left -= 1;
        out.push((b'a' + (left % 26) as u8) as char);
        left /= 26;
    }
    out.iter().rev().collect()
}

fn roman(number: i32) -> String {
    if !(1..4000).contains(&number) {
        return number.to_string();
    }
    const DIGITS: [(i32, &str); 13] = [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"),
        (9, "ix"), (5, "v"), (4, "iv"), (1, "i"),
    ];
    let mut left = number;
    let mut out = String::new();
    for (value, digit) in DIGITS {
        while left >= value {
            out.push_str(digit);
            left -= value;
        }
    }
    out
}
