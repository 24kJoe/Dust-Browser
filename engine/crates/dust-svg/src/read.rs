//! Turns elements into nodes of a scene.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use dust_css::{Color, ComputedStyle, Display, Length, Paint, Step, Styles, SvgStyle, parse_transform};
use dust_html::{Document, NodeId};

use crate::geometry::{Bounds, Transform};
use crate::path::{Numbers, Path};
use crate::*;

/// `<use>` can multiply elements, so that a small file asks for billions.
const MAX_ELEMENTS: usize = 100_000;
/// Masks and patterns, each of which is a picture of its own to draw.
const MAX_PICTURES: usize = 200;
const MAX_DEPTH: usize = 64;

/// Makes scenes of the `<svg>` elements of a document.
pub struct Reader<'a> {
    doc: &'a Document,
    styles: &'a Styles,
    /// Makes the addresses of images absolute; those that must not be loaded become empty.
    resolve: &'a dyn Fn(&str) -> String,
    /// The elements with ids, each only for the tree it is in.
    ids: HashMap<(NodeId, &'a str), NodeId>,
    tree: Cell<NodeId>,
}

/// What comes from the elements around. With `<use>`, that is not what the document says.
#[derive(Clone)]
struct Around {
    svg: Rc<SvgStyle>,
    color: Color,
    /// The size that percentages count from.
    view: (f32, f32),
    depth: usize,
}

struct Builder<'a, 'b> {
    reader: &'b Reader<'a>,
    elements: usize,
    pictures: usize,
    /// What is being followed right now, so that nothing goes in circles.
    active: Vec<NodeId>,
    images: Vec<String>,
}

fn view_box(text: &str) -> Option<[f32; 4]> {
    let numbers: Vec<f32> = Numbers::new(text).collect();
    let view: [f32; 4] = numbers.try_into().ok()?;
    (view[2] > 0.0 && view[3] > 0.0).then_some(view)
}

/// A length as attributes have it: with a unit, a percentage of `base`, or just a number.
fn length(text: &str, base: f32, em: f32) -> Option<f32> {
    let text = text.trim();
    let mut numbers = Numbers::new(text);
    let number = numbers.next()?;
    let unit = text.trim_start_matches(|c: char| !c.is_ascii_alphabetic() && c != '%');
    // The "e" of an exponent is not a unit.
    let unit = if unit.starts_with(['e', 'E']) && unit.get(1..2).is_some_and(|c| c.contains(|c: char| c.is_ascii_digit() || c == '-')) { "" } else { unit };
    Some(match unit {
        "" | "px" => number,
        "%" => number / 100.0 * base,
        "em" => number * em,
        "rem" => number * 16.0,
        "ex" => number * em * 0.5,
        "in" => number * 96.0,
        "cm" => number * 96.0 / 2.54,
        "mm" => number * 96.0 / 25.4,
        "pt" => number * 96.0 / 72.0,
        "pc" => number * 16.0,
        _ => return None,
    })
}

fn transform(steps: &[Step], (width, height): (f32, f32)) -> Transform {
    // The last one is applied first.
    steps.iter().rev().fold(Transform::NONE, |all, step| {
        all.then(&match step {
            Step::Move(x, y) => Transform::translate(x.or_zero(width), y.or_zero(height)),
            Step::Scale(x, y) => Transform::scale(*x, *y),
            Step::Rotate(degrees) => Transform::rotate(*degrees),
            Step::Skew(x, y) => Transform::skew(*x, *y),
            Step::Matrix(m) => Transform::new(*m),
        })
    })
}

/// What `transform` does to a box of a size, without where it turns around.
pub fn transform_of(style: &ComputedStyle, size: (f32, f32)) -> Transform {
    transform(&style.transform, size)
}

/// Everything that moves, turns or stretches a box, which is at `x`, `y`.
pub fn turn_of(style: &ComputedStyle, [x, y, width, height]: [f32; 4]) -> Transform {
    let half = Length::Percent(50.0);
    let origin = style.transform_origin.as_ref();
    let (across, down) = (origin.map_or(&half, |o| &o.0), origin.map_or(&half, |o| &o.1));
    let (across, down) = (x + across.or_zero(width), y + down.or_zero(height));
    Transform::translate(-across, -down)
        .then(&transform_of(style, (width, height)))
        .then(&Transform::scale(style.scale.0, style.scale.1))
        .then(&Transform::rotate(style.rotate))
        .then(&Transform::translate(across + style.translate.0.or_zero(width), down + style.translate.1.or_zero(height)))
}

fn bounds(nodes: &[Node], by: &Transform) -> Option<Bounds> {
    nodes.iter().fold(None, |all, node| {
        Bounds::join(
            all,
            match node {
                Node::Shape(shape) => shape.path.bounds(by),
                Node::Group(group) => bounds(&group.nodes, &group.transform.then(by)),
                Node::Image { place: [x, y, w, h], .. } => Some(Bounds { left: *x, top: *y, right: x + w, bottom: y + h }.moved(by)),
                Node::Text(runs) => runs.iter().fold(None, |all, run| {
                    // Only about as large as it will be; that is known when it is drawn.
                    let (Some(x), Some(y)) = (run.x, run.y) else { return all };
                    let width = run.text.chars().count() as f32 * run.size * 0.5;
                    Bounds::join(all, Some(Bounds { left: x, top: y - run.size * 0.8, right: x + width, bottom: y + run.size * 0.2 }.moved(by)))
                }),
            },
        )
    })
}

impl<'a> Reader<'a> {
    pub fn new(doc: &'a Document, styles: &'a Styles, resolve: &'a dyn Fn(&str) -> String) -> Self {
        let mut ids = HashMap::new();
        let mut trees = vec![Document::ROOT; doc.len()];
        for node in doc.everything(Document::ROOT) {
            if let Some(parent) = doc.parent(node) {
                trees[node.0] = if doc.element(parent).is_some() { trees[parent.0] } else { parent };
            }
            if let Some(id) = doc.attr(node, "id") {
                ids.entry((trees[node.0], id)).or_insert(node);
            }
        }
        Self { doc, styles, resolve, ids, tree: Cell::new(Document::ROOT) }
    }

    fn by_id(&self, id: &str) -> Option<NodeId> {
        self.ids.get(&(self.tree.get(), id)).copied()
    }

    /// Reads one `<svg>`. Inside of a page, it has the size that layout gave it.
    pub fn scene(&self, svg: NodeId, size: Option<(f32, f32)>) -> Option<Scene> {
        self.tree.set(self.doc.root_of(svg));
        let style = self.styles.get(svg)?;
        let view_box = self.doc.attr(svg, "viewbox").and_then(view_box);
        let px = |l: &Length| if let Length::Px(px) = l { Some(*px).filter(|px| *px > 0.0) } else { None };
        let ratio = view_box.map(|v| v[2] / v[3]);
        let own = match (px(&style.width), px(&style.height), ratio) {
            (Some(w), Some(h), _) => Some((w, h)),
            (Some(w), None, Some(ratio)) => Some((w, w / ratio)),
            (None, Some(h), Some(ratio)) => Some((h * ratio, h)),
            (w, h, None) if w.is_some() || h.is_some() => Some((w.unwrap_or(300.0), h.unwrap_or(150.0))),
            _ => None,
        };
        let natural = own.or(view_box.map(|v| (v[2], v[3]))).unwrap_or((300.0, 150.0));
        // In a page, all boxes are turned the same way.
        let turn = if size.is_none() { transform(&style.transform, (0.0, 0.0)) } else { Transform::NONE };
        let size = size.unwrap_or(natural);
        let view = view_box.map_or(size, |v| (v[2], v[3]));
        let around = Around { svg: style.svg.clone(), color: style.color, view, depth: 0 };
        let mut builder = Builder { reader: self, elements: 0, pictures: 0, active: Vec::new(), images: Vec::new() };
        let mut nodes = Vec::new();
        builder.children(svg, &around, &mut nodes);
        Some(Scene {
            size,
            sized: own.is_some(),
            shaped: own.is_some() || view_box.is_some(),
            view_box,
            fit: Fit::parse(self.doc.attr(svg, "preserveaspectratio").unwrap_or("")),
            turn,
            nodes,
            images: builder.images,
        })
    }

    fn style(&self, node: NodeId) -> Option<&'a ComputedStyle> {
        self.styles.get(node).map(|s| &**s)
    }

    fn href(&self, node: NodeId) -> Option<&'a str> {
        self.doc.attr(node, "href").or_else(|| self.doc.attr(node, "xlink:href")).map(str::trim)
    }

    /// The element that `href` leads to, if it is in this document.
    fn target(&self, node: NodeId) -> Option<NodeId> {
        self.by_id(self.href(node)?.strip_prefix('#')?)
    }

    /// An element and those it takes attributes from, as gradients and patterns can.
    fn chain(&self, node: NodeId) -> Vec<NodeId> {
        let mut chain = vec![node];
        while let Some(next) = self.target(chain[chain.len() - 1]).filter(|n| !chain.contains(n) && chain.len() < 10) {
            chain.push(next);
        }
        chain
    }

    /// A length from an attribute; `down` for those that count from the height.
    fn length(&self, node: NodeId, name: &str, base: f32) -> Option<f32> {
        let em = self.style(node).map_or(16.0, |s| s.font_size);
        length(self.doc.attr(node, name)?, base, em)
    }
}

/// What percentages that are neither across nor down count from.
fn diagonal((width, height): (f32, f32)) -> f32 {
    ((width * width + height * height) / 2.0).sqrt()
}

impl<'a> Builder<'a, '_> {
    /// Whether one more element is still within the limits.
    fn count(&mut self, around: &Around) -> bool {
        self.elements += 1;
        self.elements <= MAX_ELEMENTS && around.depth <= MAX_DEPTH
    }

    fn enter(&self, node: NodeId, around: &Around) -> Option<(&'a ComputedStyle, Around)> {
        let style = self.reader.style(node)?;
        let mut inner = around.clone();
        inner.depth += 1;
        if !style.given.is_empty() {
            Rc::make_mut(&mut inner.svg).take(&style.svg, style.given);
            if style.given.color() {
                inner.color = style.color;
            }
        }
        Some((style, inner))
    }

    /// How things are around the content of something that is only ever referred to.
    fn own(&self, node: NodeId, around: &Around) -> Option<Around> {
        let style = self.reader.style(node)?;
        Some(Around { svg: style.svg.clone(), color: style.color, view: around.view, depth: around.depth + 1 })
    }

    fn children(&mut self, node: NodeId, around: &Around, out: &mut Vec<Node>) {
        for &child in self.reader.doc.children(node) {
            self.element(child, around, out);
        }
    }

    fn placed(&self, node: NodeId, style: &ComputedStyle, view: (f32, f32)) -> Transform {
        let own = if style.transform.is_empty() {
            match self.reader.doc.attr(node, "transform") {
                Some(text) => transform(&parse_transform(text), view),
                None => return Transform::NONE,
            }
        } else {
            transform(&style.transform, view)
        };
        match &style.transform_origin {
            Some((x, y)) => {
                let (x, y) = (x.or_zero(view.0), y.or_zero(view.1));
                Transform::translate(-x, -y).then(&own).then(&Transform::translate(x, y))
            }
            None => own,
        }
    }

    fn element(&mut self, node: NodeId, around: &Around, out: &mut Vec<Node>) {
        let doc = self.reader.doc;
        let name = doc.name(node);
        if name.is_empty() || !self.count(around) {
            return;
        }
        let Some((style, inner)) = self.enter(node, around) else { return };
        if style.display == Display::None {
            return;
        }
        let place = self.placed(node, style, around.view);
        let (opacity, visible) = (style.opacity, style.visible);
        let (clip, mask) = (style.clip_path.clone(), style.mask_id());
        let mut nodes = Vec::new();
        match name {
            "g" | "a" => self.children(node, &inner, &mut nodes),
            "switch" => {
                if let Some(&first) = doc.children(node).iter().find(|&&c| doc.element(c).is_some() && doc.name(c) != "foreignobject") {
                    self.element(first, &inner, &mut nodes);
                }
            }
            "svg" => self.viewport(node, node, &inner, &mut nodes),
            "use" => self.instance(node, &inner, &mut nodes),
            "text" if visible => self.text(node, &inner, &mut nodes),
            "image" if visible => self.image(node, &inner, &mut nodes),
            _ if visible => {
                let Some(path) = self.shape(node, name, &inner) else { return };
                let area = path.bounds(&Transform::NONE);
                let svg = inner.svg.clone();
                // Lines have no inside.
                let fill = if name == "line" { None } else { self.fill(&svg.fill, svg.fill_opacity, &inner, area) };
                let stroke = self.stroke(style.fixed_stroke, &inner, area);
                // Even if nothing is seen of it, it counts for the size of a group around it.
                nodes.push(Node::Shape(Shape { path, even_odd: svg.fill_even_odd, fill, stroke }));
            }
            _ => return,
        }
        if nodes.is_empty() {
            return;
        }
        if place == Transform::NONE && opacity >= 1.0 && clip.is_none() && mask.is_none() {
            return out.append(&mut nodes);
        }
        let area = bounds(&nodes, &Transform::NONE);
        let mut clips = Vec::new();
        if let Some(id) = clip {
            self.clip(&id, &inner, area, &mut clips);
        }
        let mask = mask.and_then(|id| self.mask(&id, &inner, area));
        out.push(Node::Group(Box::new(Group { transform: place, opacity, clips, mask, nodes })));
    }

    /// `<svg>` in `<svg>`, or a `<symbol>`. `sizer` is what has the size: the `<use>`, if there is one.
    fn viewport(&mut self, node: NodeId, sizer: NodeId, around: &Around, out: &mut Vec<Node>) {
        let reader = self.reader;
        let size = |name: &str, base: f32| {
            reader.length(sizer, name, base).or_else(|| if reader.doc.name(node) == "svg" { reader.length(node, name, base) } else { None }).unwrap_or(base)
        };
        let (width, height) = (size("width", around.view.0), size("height", around.view.1));
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let at = |name: &str, base: f32| if reader.doc.name(node) == "svg" { reader.length(node, name, base).unwrap_or(0.0) } else { 0.0 };
        let (x, y) = (at("x", around.view.0), at("y", around.view.1));
        let view = reader.doc.attr(node, "viewbox").and_then(view_box);
        let fit = Fit::parse(reader.doc.attr(node, "preserveaspectratio").unwrap_or(""));
        let transform = view.map_or(Transform::translate(x, y), |v| fit.transform(v, [x, y, width, height]));
        let inner = Around { view: view.map_or((width, height), |v| (v[2], v[3])), ..around.clone() };
        let mut nodes = Vec::new();
        self.children(node, &inner, &mut nodes);
        if nodes.is_empty() {
            return;
        }
        let content = Group { transform, opacity: 1.0, clips: Vec::new(), mask: None, nodes };
        let clip = Clip { shapes: vec![(Path::rect(x, y, width, height, 0.0, 0.0), Transform::NONE, false)] };
        let nodes = vec![Node::Group(Box::new(content))];
        out.push(Node::Group(Box::new(Group { transform: Transform::NONE, opacity: 1.0, clips: vec![clip], mask: None, nodes })));
    }

    fn instance(&mut self, node: NodeId, around: &Around, out: &mut Vec<Node>) {
        let reader = self.reader;
        let Some(target) = reader.target(node).filter(|t| !self.active.contains(t)) else { return };
        let x = reader.length(node, "x", around.view.0).unwrap_or(0.0);
        let y = reader.length(node, "y", around.view.1).unwrap_or(0.0);
        self.active.push(target);
        let mut nodes = Vec::new();
        if matches!(reader.doc.name(target), "symbol" | "svg") {
            if let Some((_, inner)) = self.enter(target, around) {
                self.viewport(target, node, &inner, &mut nodes);
            }
        } else {
            self.element(target, around, &mut nodes);
        }
        self.active.pop();
        if (x, y) == (0.0, 0.0) {
            out.append(&mut nodes);
        } else if !nodes.is_empty() {
            let transform = Transform::translate(x, y);
            out.push(Node::Group(Box::new(Group { transform, opacity: 1.0, clips: Vec::new(), mask: None, nodes })));
        }
    }

    fn shape(&self, node: NodeId, name: &str, around: &Around) -> Option<Path> {
        let (doc, view) = (self.reader.doc, around.view);
        let across = |name| self.reader.length(node, name, view.0);
        let down = |name| self.reader.length(node, name, view.1);
        let path = match name {
            "path" => Path::parse(doc.attr(node, "d")?),
            "rect" => {
                let (width, height) = (across("width")?, down("height")?);
                if width <= 0.0 || height <= 0.0 {
                    return None;
                }
                let (rx, ry) = (across("rx"), down("ry"));
                let round = (rx.or(ry).unwrap_or(0.0), ry.or(rx).unwrap_or(0.0));
                Path::rect(across("x").unwrap_or(0.0), down("y").unwrap_or(0.0), width, height, round.0, round.1)
            }
            "circle" | "ellipse" => {
                let (rx, ry) = if name == "circle" {
                    let r = self.reader.length(node, "r", diagonal(view))?;
                    (r, r)
                } else {
                    let (rx, ry) = (across("rx"), down("ry"));
                    (rx.or(ry)?, ry.or(rx)?)
                };
                if rx <= 0.0 || ry <= 0.0 {
                    return None;
                }
                Path::ellipse(across("cx").unwrap_or(0.0), down("cy").unwrap_or(0.0), rx, ry)
            }
            "line" => {
                let (from, to) = ((across("x1"), down("y1")), (across("x2"), down("y2")));
                let point = |p: (Option<f32>, Option<f32>)| (p.0.unwrap_or(0.0), p.1.unwrap_or(0.0));
                Path::polygon(&[point(from), point(to)], false)
            }
            "polyline" | "polygon" => {
                let numbers: Vec<f32> = Numbers::new(doc.attr(node, "points")?).collect();
                let points: Vec<_> = numbers.chunks_exact(2).map(|p| (p[0], p[1])).collect();
                Path::polygon(&points, name == "polygon")
            }
            _ => return None,
        };
        (!path.segments.is_empty()).then_some(path)
    }

    fn stroke(&mut self, fixed: bool, around: &Around, area: Option<Bounds>) -> Option<Stroke> {
        let svg = around.svg.clone();
        let base = diagonal(around.view);
        let width = svg.stroke_width.or_zero(base);
        if width <= 0.0 {
            return None;
        }
        let fill = self.fill(&svg.stroke, svg.stroke_opacity, around, area)?;
        let mut dashes: Vec<f32> = svg.dashes.iter().map(|d| d.or_zero(base)).collect();
        if dashes.iter().any(|d| *d < 0.0) || dashes.iter().sum::<f32>() <= 0.0 {
            dashes.clear();
        }
        if dashes.len() % 2 == 1 {
            dashes.extend_from_within(..);
        }
        Some(Stroke { fill, width, cap: svg.cap, join: svg.join, miter_limit: svg.miter_limit, dashes, dash_offset: svg.dash_offset.or_zero(base), fixed })
    }

    fn fill(&mut self, paint: &Paint, opacity: f32, around: &Around, area: Option<Bounds>) -> Option<Fill> {
        let paint = match paint {
            Paint::None => return None,
            Paint::Color(color) => FillPaint::Color(*color),
            Paint::Current => FillPaint::Color(around.color),
            Paint::Server(id, or) => {
                let server = self.reader.by_id(id.as_str());
                match server.map(|n| (n, self.reader.doc.name(n))) {
                    Some((node, "lineargradient" | "radialgradient")) => self.gradient(node, around, area)?,
                    Some((node, "pattern")) => FillPaint::Pattern(Box::new(self.pattern(node, around, area)?)),
                    _ => return self.fill(or.as_deref()?, opacity, around, area),
                }
            }
        };
        (opacity > 0.0).then_some(Fill { paint, opacity })
    }

    fn gradient(&mut self, node: NodeId, around: &Around, area: Option<Bounds>) -> Option<FillPaint> {
        let reader = self.reader;
        let doc = reader.doc;
        let chain = reader.chain(node);
        let find = |name: &str| chain.iter().find(|&&n| doc.attr(n, name).is_some()).copied();
        let text = |name: &str| find(name).and_then(|n| doc.attr(n, name)).map(str::trim);

        let mut stops: Vec<(f32, Color)> = Vec::new();
        let is_stop = |n: &&NodeId| doc.name(**n) == "stop";
        if let Some(&from) = chain.iter().find(|&&n| doc.children(n).iter().any(|c| is_stop(&c))) {
            for &stop in doc.children(from).iter().filter(is_stop).take(1000) {
                let Some(style) = reader.style(stop) else { continue };
                let offset = length(doc.attr(stop, "offset").unwrap_or("0"), 1.0, 0.0).unwrap_or(0.0).clamp(0.0, 1.0);
                let offset = offset.max(stops.last().map_or(0.0, |s| s.0));
                let mut color = style.stop_color;
                color.a = (color.a as f32 * style.stop_opacity).round() as u8;
                stops.push((offset, color));
            }
        }
        let last = stops.last()?.1;
        if stops.len() == 1 {
            return Some(FillPaint::Color(last));
        }

        let user = text("gradientunits") == Some("userSpaceOnUse");
        let base = if user { around.view } else { (1.0, 1.0) };
        let get = |name: &str, base: f32, or: f32| find(name).and_then(|n| reader.length(n, name, base)).unwrap_or(or * base);
        let line = if doc.name(node) == "lineargradient" {
            let from = (get("x1", base.0, 0.0), get("y1", base.1, 0.0));
            let to = (get("x2", base.0, 1.0), get("y2", base.1, 0.0));
            if from == to {
                return Some(FillPaint::Color(last));
            }
            Line::Linear { from, to }
        } else {
            let center = (get("cx", base.0, 0.5), get("cy", base.1, 0.5));
            let radius = get("r", diagonal(base), 0.5);
            if radius <= 0.0 {
                return Some(FillPaint::Color(last));
            }
            let focus = |name: &str, base: f32, or: f32| find(name).and_then(|n| reader.length(n, name, base)).unwrap_or(or);
            let (x, y) = (focus("fx", base.0, center.0) - center.0, focus("fy", base.1, center.1) - center.1);
            // It has to be within the circle.
            let shrink = (radius * 0.99 / (x * x + y * y).sqrt().max(1e-6)).min(1.0);
            Line::Radial { center, radius, focus: (center.0 + x * shrink, center.1 + y * shrink) }
        };
        let mut transform = text("gradienttransform").map_or(Transform::NONE, |t| self::transform(&parse_transform(t), around.view));
        if !user {
            transform = transform.then(&area?.unit()?);
        }
        let spread = match text("spreadmethod") {
            Some("reflect") => Spread::Reflect,
            Some("repeat") => Spread::Repeat,
            _ => Spread::Pad,
        };
        Some(FillPaint::Gradient(Gradient { line, transform, spread, stops }))
    }

    /// Lets `make` draw something that shapes refer to, unless it is part of itself.
    fn picture<T>(&mut self, node: NodeId, make: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        self.pictures += 1;
        if self.pictures > MAX_PICTURES || self.active.contains(&node) {
            return None;
        }
        self.active.push(node);
        let made = make(self);
        self.active.pop();
        made
    }

    /// x, y, width and height of a mask or a tile.
    fn region(&self, chain: &[NodeId], units: &str, or: [f32; 4], around: &Around, area: Option<Bounds>) -> Option<[f32; 4]> {
        let doc = self.reader.doc;
        let find = |name: &str| chain.iter().find(|&&n| doc.attr(n, name).is_some()).copied();
        let user = find(units).and_then(|n| doc.attr(n, units)) == Some("userSpaceOnUse");
        let base = if user { around.view } else { (1.0, 1.0) };
        let get = |name: &str, base: f32, or: f32| find(name).and_then(|n| self.reader.length(n, name, base)).unwrap_or(or * base);
        let [x, y, w, h] = [get("x", base.0, or[0]), get("y", base.1, or[1]), get("width", base.0, or[2]), get("height", base.1, or[3])];
        if user {
            return Some([x, y, w, h]);
        }
        let area = area?;
        Some([area.left + x * area.width(), area.top + y * area.height(), w * area.width(), h * area.height()])
    }

    fn pattern(&mut self, node: NodeId, around: &Around, area: Option<Bounds>) -> Option<Pattern> {
        let reader = self.reader;
        let doc = reader.doc;
        let chain = reader.chain(node);
        let text = |name: &str| chain.iter().find_map(|&n| doc.attr(n, name)).map(str::trim);
        let tile = self.region(&chain, "patternunits", [0.0; 4], around, area)?;
        if tile[2] <= 0.0 || tile[3] <= 0.0 {
            return None;
        }
        let transform = text("patterntransform").map_or(Transform::NONE, |t| self::transform(&parse_transform(t), around.view));
        let content = if let Some(view) = text("viewbox").and_then(view_box) {
            Fit::parse(text("preserveaspectratio").unwrap_or("")).transform(view, tile)
        } else {
            let origin = Transform::translate(tile[0], tile[1]);
            if text("patterncontentunits") == Some("objectBoundingBox") {
                Transform::scale(area?.width(), area?.height()).then(&origin)
            } else {
                origin
            }
        };
        let from = chain.iter().copied().find(|&n| doc.children(n).iter().any(|&c| doc.element(c).is_some()))?;
        let inner = self.own(from, around)?;
        self.picture(node, |b| {
            let mut nodes = Vec::new();
            b.children(from, &inner, &mut nodes);
            Some(Pattern { tile, transform, content, nodes })
        })
    }

    fn mask(&mut self, id: &str, around: &Around, area: Option<Bounds>) -> Option<Mask> {
        let reader = self.reader;
        let doc = reader.doc;
        let node = reader.by_id(id).filter(|&n| doc.name(n) == "mask")?;
        let region = self.region(&[node], "maskunits", [-0.1, -0.1, 1.2, 1.2], around, area)?;
        let boxed = doc.attr(node, "maskcontentunits") == Some("objectBoundingBox");
        let transform = if boxed { area?.unit()? } else { Transform::NONE };
        // Nothing else has this property, so it is not worth a place in the style of everything.
        let is_alpha = doc.attr(node, "mask-type") == Some("alpha")
            || doc.attr(node, "style").is_some_and(|s| s.replace(' ', "").contains("mask-type:alpha"));
        let inner = self.own(node, around)?;
        self.picture(node, |b| {
            let mut nodes = Vec::new();
            b.children(node, &inner, &mut nodes);
            Some(Mask { region, transform, luminance: !is_alpha, nodes })
        })
    }

    fn clip(&mut self, id: &str, around: &Around, area: Option<Bounds>, out: &mut Vec<Clip>) {
        let reader = self.reader;
        let doc = reader.doc;
        let Some(node) = reader.by_id(id).filter(|&n| doc.name(n) == "clippath") else { return };
        let (Some(style), Some(inner)) = (reader.style(node), self.own(node, around)) else { return };
        let mut by = self.placed(node, style, around.view);
        if doc.attr(node, "clippathunits") == Some("objectBoundingBox") {
            match area.and_then(|a| a.unit()) {
                Some(unit) => by = by.then(&unit),
                None => return out.push(Clip { shapes: Vec::new() }),
            }
        }
        let mut shapes = Vec::new();
        for &child in doc.children(node) {
            self.clip_shape(child, &inner, &by, &mut shapes);
        }
        out.push(Clip { shapes });
        // A clip can be cut off by another one.
        if let Some(next) = style.clip_path.as_deref().filter(|_| out.len() < 10) {
            self.clip(next, around, area, out);
        }
    }

    fn clip_shape(&mut self, node: NodeId, around: &Around, by: &Transform, out: &mut Vec<(Path, Transform, bool)>) {
        let reader = self.reader;
        let name = reader.doc.name(node);
        if name.is_empty() || !self.count(around) {
            return;
        }
        let Some((style, inner)) = self.enter(node, around) else { return };
        if style.display == Display::None || !style.visible {
            return;
        }
        let by = self.placed(node, style, around.view).then(by);
        if name == "use" {
            let Some(target) = reader.target(node).filter(|&t| t != node && reader.doc.name(t) != "use") else { return };
            let x = reader.length(node, "x", around.view.0).unwrap_or(0.0);
            let y = reader.length(node, "y", around.view.1).unwrap_or(0.0);
            return self.clip_shape(target, &inner, &Transform::translate(x, y).then(&by), out);
        }
        if let Some(path) = self.shape(node, name, &inner) {
            out.push((path, by, inner.svg.clip_even_odd));
        }
    }

    fn image(&mut self, node: NodeId, around: &Around, out: &mut Vec<Node>) {
        let reader = self.reader;
        let url = reader.href(node).map(|href| (reader.resolve)(href)).unwrap_or_default();
        let width = reader.length(node, "width", around.view.0);
        let height = reader.length(node, "height", around.view.1);
        // Without a size, it would have its own, which is not known here.
        let (Some(width), Some(height)) = (width.or(height), height.or(width)) else { return };
        if url.is_empty() || url.starts_with('#') || width <= 0.0 || height <= 0.0 {
            return;
        }
        if !self.images.contains(&url) {
            self.images.push(url.clone());
        }
        let x = reader.length(node, "x", around.view.0).unwrap_or(0.0);
        let y = reader.length(node, "y", around.view.1).unwrap_or(0.0);
        let fit = Fit::parse(reader.doc.attr(node, "preserveaspectratio").unwrap_or(""));
        out.push(Node::Image { url, place: [x, y, width, height], fit });
    }

    fn text(&mut self, node: NodeId, around: &Around, out: &mut Vec<Node>) {
        let mut runs: Vec<Run> = Vec::new();
        let mut place = Place { x: Some(0.0), y: Some(0.0), shift: (0.0, 0.0) };
        self.runs(node, around, &mut place, &mut runs);
        if let Some(last) = runs.last_mut() {
            last.text.truncate(last.text.trim_end().len());
        }
        runs.retain(|r| !r.text.is_empty());
        if !runs.is_empty() {
            out.push(Node::Text(runs));
        }
    }

    fn runs(&mut self, node: NodeId, around: &Around, place: &mut Place, out: &mut Vec<Run>) {
        let reader = self.reader;
        let doc = reader.doc;
        let Some(style) = reader.style(node) else { return };
        let list = |name: &str, base: f32| -> Vec<f32> {
            let text = doc.attr(node, name).unwrap_or("");
            text.split(|c: char| c == ',' || c.is_ascii_whitespace()).filter_map(|t| length(t, base, style.font_size)).collect()
        };
        let (view, svg) = (around.view, around.svg.clone());
        let (xs, ys, dx, dy) = (list("x", view.0), list("y", view.1), list("dx", view.0), list("dy", view.1));
        place.x = xs.first().copied().or(place.x);
        place.y = ys.first().copied().or(place.y);
        place.shift.0 += dx.first().unwrap_or(&0.0);
        place.shift.1 += dy.first().unwrap_or(&0.0);
        // Letters that each have a place are drawn one by one.
        let single = [&xs, &ys, &dx, &dy].iter().any(|l| l.len() > 1);
        let mut index = 0;
        for &child in doc.children(node) {
            if let Some(text) = doc.text(child) {
                let mut clean = String::new();
                for c in text.chars() {
                    let after_space = clean.chars().last().or_else(|| out.last()?.text.chars().last()).is_none_or(char::is_whitespace);
                    if !c.is_whitespace() {
                        clean.push(c);
                    } else if !after_space {
                        clean.push(' ');
                    }
                }
                let parts: Vec<String> = if single { clean.chars().map(String::from).collect() } else { vec![clean] };
                for text in parts.into_iter().filter(|t| !t.is_empty()) {
                    if index > 0 {
                        place.x = xs.get(index).copied();
                        place.y = ys.get(index).copied();
                        place.shift = (dx.get(index).copied().unwrap_or(0.0), dy.get(index).copied().unwrap_or(0.0));
                    }
                    index += single as usize;
                    let (x, y) = (place.x.unwrap_or(0.0), place.y.unwrap_or(0.0));
                    let area = Bounds { left: x, top: y - style.font_size, right: x + style.font_size * 0.5 * text.chars().count() as f32, bottom: y };
                    let Some(fill) = self.fill(&svg.fill, svg.fill_opacity, around, Some(area)) else { continue };
                    if !style.visible || self.elements > MAX_ELEMENTS {
                        continue;
                    }
                    self.elements += 1;
                    out.push(Run {
                        text,
                        x: place.x.take(),
                        y: place.y.take(),
                        shift: std::mem::take(&mut place.shift),
                        anchor: svg.anchor,
                        baseline: svg.baseline,
                        families: style.font_family.to_vec(),
                        size: style.font_size,
                        weight: style.font_weight,
                        italic: style.italic,
                        letter_spacing: style.letter_spacing,
                        fill,
                    });
                }
            } else if matches!(doc.name(child), "tspan" | "a" | "textpath")
                && self.count(around)
                && let Some((style, inner)) = self.enter(child, around)
                && style.display != Display::None
            {
                self.runs(child, &inner, place, out);
            }
        }
    }
}

/// Where the next piece of text goes.
struct Place {
    x: Option<f32>,
    y: Option<f32>,
    shift: (f32, f32),
}
