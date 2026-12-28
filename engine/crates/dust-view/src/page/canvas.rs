//! The functions behind `CanvasRenderingContext2D` in `dom.js`. What a script has set is kept
//! there and comes along with everything that is drawn; only the picture is here.

use std::rc::Rc;

use dust_css::{Color, LineCap, LineJoin};
use dust_html::NodeId;
use dust_js::{NativeFn, Res, Value, Vm};
use dust_layout::{Font, TextMeasure};
use dust_net::Url;
use dust_render::{CanvasShadow, DirectWrite, Easel, Graphic, How, Image, Ink, Mix, Thing, between_circles, encode_image, moved, rasterize};
use dust_svg::{Fill, FillPaint, Gradient, Line, Path, Segment, Spread, Stroke, Transform};

use super::script::page;
use super::{Page, Stale};

type Point = (f32, f32);

const NOTHING: Value = Value::Undefined;
/// No canvas is longer than that on any side, or has more pixels.
const LONGEST: u32 = 16384;
const LARGEST: u64 = 64 << 20;
/// So many bytes may all canvases of a page take. The ones that nobody sees go first.
const ROOM: usize = 512 << 20;

/// What was drawn on one `<canvas>`.
pub(super) struct Drawn {
    easel: Easel,
    /// Something of another site is on it, so that scripts may not look at it.
    tainted: bool,
    used: u64,
}

impl Page {
    /// What the width and the height say.
    fn canvas_size(&self, node: NodeId) -> (u32, u32) {
        dust_layout::canvas_size(&self.doc, node)
    }

    /// Makes one if there is none yet. Without any size, or if it is too large, there is none.
    fn canvas(&mut self, node: NodeId) -> Option<&mut Drawn> {
        if self.doc.name(node) != "canvas" {
            return None;
        }
        self.canvas_clock += 1;
        if !self.canvases.contains_key(&node) {
            let (width, height) = self.canvas_size(node);
            if width == 0 || height == 0 || width > LONGEST || height > LONGEST || width as u64 * height as u64 > LARGEST {
                return None;
            }
            self.make_room(width as usize * height as usize * 4);
            let easel = Easel::new(width, height).ok()?;
            self.canvases.insert(node, Drawn { easel, tainted: false, used: 0 });
            self.stale = self.stale.max(Stale::Drawing);
        }
        let drawn = self.canvases.get_mut(&node)?;
        drawn.used = self.canvas_clock;
        Some(drawn)
    }

    fn make_room(&mut self, more: usize) {
        let size = |d: &Drawn| d.easel.size().0 as usize * d.easel.size().1 as usize * 4;
        let mut all: usize = self.canvases.values().map(size).sum();
        while all + more > ROOM {
            let oldest = self.canvases.iter().min_by_key(|(n, d)| (self.doc.is_attached(**n), d.used)).map(|(n, _)| *n);
            let Some(gone) = oldest.and_then(|n| self.canvases.remove(&n)) else { return };
            all -= size(&gone);
        }
    }

    pub(super) fn canvas_picture(&self, node: NodeId) -> Option<Rc<Image>> {
        self.canvases.get(&node)?.easel.picture().ok()
    }

    /// The picture that an element shows, and whether it is another site's. `want` is how large
    /// it is going to be, which matters for drawings.
    fn picture_of(&mut self, node: NodeId, want: (f32, f32)) -> Option<(Rc<Image>, bool)> {
        match self.doc.name(node) {
            "canvas" => {
                let tainted = self.canvas(node)?.tainted;
                Some((self.canvas_picture(node)?, tainted))
            }
            "video" => {
                let media = self.media.get(&node)?;
                Some((media.picture.clone()?, media.is_foreign()))
            }
            _ => {
                let key = self.sources.get(&node)?.clone();
                let foreign = self.is_foreign_image(&key);
                match self.image(&key)? {
                    Graphic::Pixels(image) => Some((image, foreign)),
                    Graphic::Vector(scene) => {
                        let grow = (want.0 / scene.size.0.max(1.0)).max(want.1 / scene.size.1.max(1.0)).clamp(1.0, 8.0);
                        let pixels = |v: f32| (v * grow).ceil().clamp(1.0, 4096.0) as u32;
                        let pixels = (pixels(scene.size.0), pixels(scene.size.1));
                        if let Some((_, _, image)) = self.raster.iter().find(|(k, size, _)| *k == key && *size == pixels) {
                            return Some((image.clone(), foreign));
                        }
                        let text = self.text.clone();
                        let image = Rc::new(rasterize(&scene, direct(&*text)?, scene.size, pixels, &|key| self.image(key)).ok()?);
                        if self.raster.len() >= 32 {
                            self.raster.remove(0);
                        }
                        self.raster.push((key, pixels, image.clone()));
                        Some((image, foreign))
                    }
                }
            }
        }
    }

    /// Whether scripts may not know what is in it.
    fn is_foreign_image(&self, key: &str) -> bool {
        if key.starts_with(super::OPEN) || key.starts_with("data:") {
            return false;
        }
        self.strayed.contains(key) || Url::parse(key).is_none_or(|u| !self.is_own(&u))
    }

    /// The font that `text` stands for, as CSS writes it.
    fn canvas_font(&mut self, text: &str) -> Option<Rc<(Font, String)>> {
        if let Some(known) = self.canvas_fonts.get(text) {
            return Some(known.clone());
        }
        let style = dust_css::read_font(text)?;
        let font = Font::of(&style);
        let mut name = String::new();
        if font.italic {
            name.push_str("italic ");
        }
        match font.weight {
            400 => {}
            700 => name.push_str("bold "),
            w => name.push_str(&format!("{w} ")),
        }
        let family = |f: &String| if f.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { f.clone() } else { format!("\"{f}\"") };
        name.push_str(&format!("{}px {}", (font.size * 1000.0).round() / 1000.0, font.families.iter().map(family).collect::<Vec<_>>().join(", ")));
        if self.canvas_fonts.len() >= 200 {
            self.canvas_fonts.clear();
        }
        let known = Rc::new((font, name));
        self.canvas_fonts.insert(text.into(), known.clone());
        Some(known)
    }
}

fn direct(text: &dyn dust_layout::TextMeasure) -> Option<&DirectWrite> {
    text.as_any()?.downcast_ref()
}

fn node(vm: &mut Vm, v: &Value) -> Option<NodeId> {
    match v {
        Value::Num(n) if *n >= 0.0 && (*n as usize) < page(vm).doc.len() => Some(NodeId(*n as usize)),
        _ => None,
    }
}

/// Scripts have checked that they are numbers, and finite ones.
fn number(v: Option<&Value>) -> f32 {
    match v {
        Some(Value::Num(n)) => *n as f32,
        Some(Value::Bool(true)) => 1.0,
        _ => 0.0,
    }
}

fn list<const N: usize>(v: &[Value], at: usize) -> [f32; N] {
    std::array::from_fn(|i| number(v.get(at + i)))
}

fn color(v: Option<&Value>) -> Color {
    let n = if let Some(Value::Num(n)) = v { *n as u32 } else { 0 };
    let [r, g, b, a] = n.to_be_bytes();
    Color::rgba(r, g, b, a)
}

/// The transform, alpha, way of mixing, clip, smoothing, and the shadow's color, blur and place.
fn how(vm: &mut Vm, v: &Value) -> Res<How> {
    let v = vm.list_from(v)?;
    let shadow = CanvasShadow { color: color(v.get(10)), blur: number(v.get(11)), shift: (number(v.get(12)), number(v.get(13))) };
    Ok(How {
        by: Transform::new(list(&v, 0)),
        alpha: number(v.get(6)),
        mix: Mix::ALL.get(number(v.get(7)) as usize).map_or(Mix::SourceOver, |m| m.1),
        clip: number(v.get(8)) as usize,
        smooth: number(v.get(9)) > 0.0,
        shadow: Some(shadow).filter(|s| s.color.a > 0 && (s.blur > 0.0 || s.shift != (0.0, 0.0))),
    })
}

fn stops(v: &[Value]) -> Vec<(f32, Color)> {
    v.chunks_exact(2).map(|s| (number(Some(&s[0])), color(Some(&s[1])))).collect()
}

/// Either a color, or a list that says what it is by its first number. The other part is whether
/// it shows something of another site.
fn ink(vm: &mut Vm, v: &Value) -> Res<Option<(Ink, bool)>> {
    if let Value::Num(_) = v {
        return Ok(Some((Ink::Plain(FillPaint::Color(color(Some(v)))), false)));
    }
    let v = vm.list_from(v)?;
    let gradient = |line: Line, stops: Vec<(f32, Color)>| {
        Ink::Plain(FillPaint::Gradient(Gradient { line, transform: Transform::NONE, spread: Spread::Pad, stops }))
    };
    let both = |from: usize| {
        let mut s = stops(v.get(from..).unwrap_or(&[]));
        if s.len() == 1 {
            s.push(s[0]);
        }
        s
    };
    Ok(match number(v.first()) as u8 {
        0 => {
            let [x0, y0, x1, y1] = list(&v, 1);
            let stops = both(5);
            ((x0, y0) != (x1, y1) && !stops.is_empty()).then(|| (gradient(Line::Linear { from: (x0, y0), to: (x1, y1) }, stops), false))
        }
        1 => {
            let [x0, y0, r0, x1, y1, r1] = list(&v, 1);
            between_circles((x0, y0), r0, (x1, y1), r1, &both(7)).map(|g| (Ink::Plain(FillPaint::Gradient(g)), false))
        }
        2 => {
            let [angle, x, y] = list(&v, 1);
            let stops = both(4);
            (!stops.is_empty()).then_some((Ink::Conic { angle, center: (x, y), stops }, false))
        }
        _ => {
            let Some(from) = v.get(1).cloned().and_then(|v| node(vm, &v)) else { return Ok(None) };
            let (across, down) = (number(v.get(2)) > 0.0, number(v.get(3)) > 0.0);
            let by = Transform::new(list(&v, 4));
            page(vm).picture_of(from, (0.0, 0.0)).map(|(image, foreign)| (Ink::Tiles { image, across, down, by }, foreign))
        }
    })
}

fn pen(vm: &mut Vm, v: &Value) -> Res<Stroke> {
    let v = vm.list_from(v)?;
    let mut dashes: Vec<f32> = v.iter().skip(5).map(|v| number(Some(v))).collect();
    if dashes.iter().all(|d| *d <= 0.0) {
        dashes.clear();
    }
    Ok(Stroke {
        fill: Fill { paint: FillPaint::Color(Color::rgba(0, 0, 0, 255)), opacity: 1.0 },
        width: number(v.first()),
        cap: [LineCap::Butt, LineCap::Round, LineCap::Square][(number(v.get(1)) as usize).min(2)],
        join: [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel][(number(v.get(2)) as usize).min(2)],
        miter_limit: number(v.get(3)),
        dash_offset: number(v.get(4)),
        dashes,
        fixed: false,
    })
}

/// Puts a path together, as large as it is seen.
#[derive(Default)]
struct Builder {
    path: Path,
    by: Option<Transform>,
    /// Where it is, and where this part of it began; none if there is no part yet.
    here: Option<Point>,
    start: Point,
    /// It was closed just now; if anything comes next, it begins there.
    closed: bool,
}

impl Builder {
    fn to(&self, p: Point) -> Point {
        self.by.map_or(p, |by| by.apply(p))
    }

    fn begin(&mut self, p: Point) {
        (self.here, self.start, self.closed) = (Some(p), p, false);
        self.path.segments.push(Segment::Move(p));
    }

    fn go_on(&mut self) {
        if self.closed {
            self.begin(self.start);
        }
    }

    fn line(&mut self, p: Point) {
        self.go_on();
        match self.here {
            None => self.begin(p),
            Some(_) => {
                self.here = Some(p);
                self.path.segments.push(Segment::Line(p));
            }
        }
    }

    fn curve(&mut self, a: Point, b: Point, c: Point) {
        self.go_on();
        if self.here.is_none() {
            self.begin(a);
        }
        self.here = Some(c);
        self.path.segments.push(Segment::Curve(a, b, c));
    }

    fn close(&mut self) {
        if self.here.is_some() && !self.closed {
            self.path.segments.push(Segment::Close);
            (self.here, self.closed) = (Some(self.start), true);
        }
    }

    fn ellipse(&mut self, center: Point, radii: Point, turn: f32, from: f32, to: f32, back: bool) {
        let full = std::f64::consts::TAU;
        let (from, to) = (from as f64, to as f64);
        let mut angle = if back { from - to } else { to - from };
        angle = if angle >= full - 1e-6 { full } else { angle.rem_euclid(full) };
        if back {
            angle = -angle;
        }
        let (sin, cos) = (turn as f64).sin_cos();
        let at = |x: f64, y: f64| {
            let (x, y) = (x * radii.0 as f64, y * radii.1 as f64);
            ((center.0 as f64 + cos * x - sin * y) as f32, (center.1 as f64 + sin * x + cos * y) as f32)
        };
        let (s, c) = from.sin_cos();
        self.line(self.to(at(c, s)));
        let steps = (angle.abs() / (full / 4.0) - 1e-6).ceil().max(1.0);
        let each = angle / steps;
        if each == 0.0 {
            return;
        }
        let reach = 4.0 / 3.0 * (each / 4.0).tan();
        for i in 0..steps as usize {
            let (s, c) = (from + each * i as f64).sin_cos();
            let (t, d) = (from + each * (i + 1) as f64).sin_cos();
            self.curve(self.to(at(c - reach * s, s + reach * c)), self.to(at(d + reach * t, t - reach * d)), self.to(at(d, t)));
        }
    }

    /// An arc that touches the lines to `a` and from there to `b`.
    fn corner(&mut self, a: Point, b: Point, radius: f32) {
        let back = self.by.map_or(Some(Transform::NONE), |by| by.inverse());
        let (Some(here), Some(back)) = (self.here, back) else { return self.line(self.to(a)) };
        let from = back.apply(here);
        let (u, v) = ((from.0 - a.0, from.1 - a.1), (b.0 - a.0, b.1 - a.1));
        let (long, other) = (u.0.hypot(u.1), v.0.hypot(v.1));
        let cross = u.0 * v.1 - u.1 * v.0;
        if long == 0.0 || other == 0.0 || radius == 0.0 || cross.abs() < 1e-6 * long * other {
            return self.line(self.to(a));
        }
        let half = (((u.0 * v.0 + u.1 * v.1) / (long * other)).clamp(-1.0, 1.0)).acos() / 2.0;
        let along = radius / half.tan();
        let (first, last) = ((a.0 + u.0 / long * along, a.1 + u.1 / long * along), (a.0 + v.0 / other * along, a.1 + v.1 / other * along));
        // From the corner to the middle of the circle.
        let middle = (u.0 / long + v.0 / other, u.1 / long + v.1 / other);
        let far = radius / half.sin() / middle.0.hypot(middle.1);
        let center = (a.0 + middle.0 * far, a.1 + middle.1 * far);
        let angle = |p: Point| (p.1 - center.1).atan2(p.0 - center.0);
        self.ellipse(center, (radius, radius), 0.0, angle(first), angle(last), cross > 0.0);
    }

    fn round(&mut self, [x, y, w, h]: [f32; 4], radii: [f32; 8]) {
        // Too large ones shrink together. In order: left top, right top, right bottom, left bottom.
        let [ax, ay, bx, by, cx, cy, dx, dy] = radii;
        let fit = |size: f32, sum: f32| if sum > size.abs() { size.abs() / sum } else { 1.0 };
        let shrink = fit(w, ax + bx).min(fit(w, cx + dx)).min(fit(h, ay + dy)).min(fit(h, by + cy));
        let (sx, sy) = (w.signum() * shrink, h.signum() * shrink);
        const K: f32 = 0.447_715_2;
        let corner = |b: &mut Self, first: bool, p: Point, (fx, fy): Point, (lx, ly): Point| {
            let (from, to) = ((p.0 + fx, p.1 + fy), (p.0 + lx, p.1 + ly));
            let from = b.to(from);
            if first { b.begin(from) } else { b.line(from) }
            if (fx, fy, lx, ly) != (0.0, 0.0, 0.0, 0.0) {
                b.curve(b.to((p.0 + fx * K, p.1 + fy * K)), b.to((p.0 + lx * K, p.1 + ly * K)), b.to(to));
            }
        };
        corner(self, true, (x, y), (0.0, ay * sy), (ax * sx, 0.0));
        corner(self, false, (x + w, y), (-bx * sx, 0.0), (0.0, by * sy));
        corner(self, false, (x + w, y + h), (0.0, -cy * sy), (-cx * sx, 0.0));
        corner(self, false, (x, y + h), (dx * sx, 0.0), (0.0, -dy * sy));
        self.close();
    }

    fn add(&mut self, path: Path) {
        for s in &path.segments {
            match *s {
                Segment::Move(p) => self.begin(p),
                Segment::Line(p) => self.line(p),
                Segment::Curve(a, b, c) => self.curve(a, b, c),
                Segment::Close => self.close(),
            }
        }
    }
}

/// Reads what `dom.js` has written down: a number for each step, and then what it needs.
fn path(vm: &mut Vm, v: &Value, depth: usize) -> Res<Path> {
    let v = vm.list_from(v)?;
    let mut b = Builder::default();
    let mut at = 0;
    while let Some(step) = v.get(at) {
        let step = number(Some(step)) as u8;
        at += 1;
        let p = |i: usize| (number(v.get(at + i)), number(v.get(at + i + 1)));
        let n = |i: usize| number(v.get(at + i));
        at += match step {
            0 => { b.by = Some(Transform::new(list(&v, at))).filter(|t| *t != Transform::NONE); 6 }
            1 => { b.begin(b.to(p(0))); 2 }
            2 => { b.line(b.to(p(0))); 2 }
            3 => { b.curve(b.to(p(0)), b.to(p(2)), b.to(p(4))); 6 }
            4 => { b.close(); 0 }
            5 => { b.ellipse(p(0), p(2), n(4), n(5), n(6), n(7) > 0.0); 8 }
            6 => { b.corner(p(0), p(2), n(4)); 5 }
            7 => { b.round(list(&v, at), list(&v, at + 4)); 12 }
            8 => {
                // Quadratic curves have one point in the middle, a third of the way from both ends.
                let (control, to) = (b.to(p(0)), b.to(p(2)));
                let from = b.here.unwrap_or(control);
                let third = |p: Point| (p.0 + (control.0 - p.0) * 2.0 / 3.0, p.1 + (control.1 - p.1) * 2.0 / 3.0);
                if b.here.is_none() { b.begin(control) }
                b.curve(third(from), third(to), to);
                4
            }
            // Another path, with a transform of its own.
            9 => {
                let by = Transform::new(list(&v, at));
                let inside = v.get(at + 6).cloned().unwrap_or(NOTHING);
                let inside = match &inside {
                    Value::Obj(_) if depth < 20 => path(vm, &inside, depth + 1)?,
                    Value::Obj(_) => Path::default(),
                    text => Path::parse(&vm.to_text(text)?),
                };
                vm.check_room(b.path.segments.len() * 28)?;
                b.add(moved(&moved(&inside, &by), &b.by.unwrap_or(Transform::NONE)));
                7
            }
            _ => break,
        };
    }
    Ok(b.path)
}

/// Text is one line, without anything that could break it.
fn words(vm: &mut Vm, v: &Value) -> Res<String> {
    Ok(vm.to_text(v)?.replace(['\t', '\n', '\r', '\x0c', '\x0b'], " "))
}

/// The font by its name, the space between letters, and whether it runs from right to left.
fn font(vm: &mut Vm, name: &Value, spacing: &Value, rtl: &Value) -> Res<Option<Font>> {
    let name = vm.to_text(name)?;
    let Some(known) = page(vm).canvas_font(&name) else { return Ok(None) };
    Ok(Some(Font { letter_spacing: number(Some(spacing)), rtl: number(Some(rtl)) > 0.0, ..known.0.clone() }))
}

/// How far down the baseline is from what `textBaseline` names.
fn baseline(text: &DirectWrite, font: &Font, which: f32) -> f32 {
    let m = text.metrics(font);
    match which as u8 {
        1 => m.ascent,
        2 => m.ascent * 0.8,
        3 => (m.ascent - m.descent) / 2.0,
        4 | 5 => -m.descent,
        _ => 0.0,
    }
}

fn done(vm: &mut Vm, n: NodeId, tainted: bool) {
    let page = page(vm);
    if let Some(drawn) = page.canvases.get_mut(&n) {
        drawn.tainted |= tainted;
    }
    if page.doc.is_attached(n) {
        page.new_pictures = true;
    }
}

pub(super) const CANVAS: &[(&str, usize, NativeFn)] = &[
    // [red, green, blue and alpha in one number, how CSS writes it]
    ("canvasColor", 1, |vm, a| {
        let v = a.get(vm, 0);
        let text = vm.to_text(&v)?;
        let Some(c) = Color::read(&text) else { return Ok(Value::Null) };
        let name = if c.a == 255 { format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b) } else { super::computed::color(c) };
        Ok(vm.array(vec![Value::Num(u32::from_be_bytes([c.r, c.g, c.b, c.a]) as f64), name.into()]).into())
    }),
    ("canvasFont", 1, |vm, a| {
        let v = a.get(vm, 0);
        let text = vm.to_text(&v)?;
        Ok(page(vm).canvas_font(&text).map_or(Value::Null, |f| f.1.as_str().into()))
    }),
    ("canvasSize", 1, |vm, a| {
        let v = a.get(vm, 0);
        let (width, height) = node(vm, &v).map_or((0, 0), |n| page(vm).canvas_size(n));
        Ok(vm.array(vec![Value::Num(width as f64), Value::Num(height as f64)]).into())
    }),
    // Empties it. Its size may be another one now.
    ("canvasReset", 1, |vm, a| {
        let v = a.get(vm, 0);
        if let Some(n) = node(vm, &v) && page(vm).canvases.remove(&n).is_some() {
            page(vm).stale = page(vm).stale.max(Stale::Drawing);
        }
        Ok(NOTHING)
    }),
    // The canvas, how, what, and then what that needs. Says whether that was possible.
    ("canvasDraw", 4, |vm, a| {
        let v = a.all(vm);
        let get = |i: usize| v.get(i).cloned().unwrap_or(NOTHING);
        let Some(n) = node(vm, &get(0)) else { return Ok(false.into()) };
        let how = how(vm, &get(1))?;
        let what = number(v.get(2)) as u8;
        let words_text = page(vm).text.clone();
        let text = direct(&*words_text);
        if what == 3 {
            let Some(from) = node(vm, &get(3)) else { return Ok(false.into()) };
            let (part, to): ([f32; 4], [f32; 4]) = (list(&v, 5), list(&v, 9));
            let page = page(vm);
            let grow = how.by.factor();
            let Some((image, foreign)) = page.picture_of(from, (to[2].abs() * grow, to[3].abs() * grow)) else { return Ok(false.into()) };
            // Drawings can have more pixels than they say.
            let natural = (number(v.get(4)), image.width as f32);
            let scale = if natural.0 > 0.0 { natural.1 / natural.0 } else { 1.0 };
            let part = part.map(|v| v * scale);
            let Some(drawn) = page.canvas(n) else { return Ok(true.into()) };
            let _ = drawn.easel.draw(text, &how, &Thing::Picture { image: &image, from: part, to });
            done(vm, n, foreign);
            return Ok(true.into());
        }
        let Some((ink, foreign)) = ink(vm, &get(3))? else { return Ok(true.into()) };
        match what {
            0 | 1 => {
                let path = path(vm, &get(4), 0)?;
                let stroke = if what == 1 { Some(pen(vm, &get(5))?) } else { None };
                let thing = match &stroke {
                    Some(stroke) => Thing::Stroke { path: &path, ink: &ink, stroke },
                    None => Thing::Fill { path: &path, even_odd: number(v.get(5)) > 0.0, ink: &ink },
                };
                let Some(drawn) = page(vm).canvas(n) else { return Ok(true.into()) };
                let _ = drawn.easel.draw(text, &how, &thing);
            }
            _ => {
                let words = words(vm, &get(4))?;
                let (Some(font), Some(text)) = (font(vm, &get(5), &get(6), &get(7))?, text) else { return Ok(true.into()) };
                let [x, y, most, align, base] = list(&v, 8);
                let stroke = if matches!(get(13), Value::Obj(_)) { Some(pen(vm, &get(13))?) } else { None };
                let width = text.width(&words, &font);
                let stretch = if most > 0.0 && width > most { most / width } else { 1.0 };
                let at = (x - width * stretch * align, y + baseline(text, &font, base));
                let Some(drawn) = page(vm).canvas(n) else { return Ok(true.into()) };
                let _ = drawn.easel.draw(Some(text), &how, &Thing::Text { text: &words, font: &font, at, stretch, ink: &ink, stroke: stroke.as_ref() });
            }
        }
        done(vm, n, foreign);
        Ok(true.into())
    }),
    ("canvasClear", 6, |vm, a| {
        let v = a.all(vm);
        let (Some(n), how) = (node(vm, &v[0]), how(vm, &v[1])?) else { return Ok(NOTHING) };
        if let Some(drawn) = page(vm).canvas(n) {
            let _ = drawn.easel.erase(list(&v, 2), &how);
            done(vm, n, false);
        }
        Ok(NOTHING)
    }),
    ("canvasClip", 4, |vm, a| {
        let (n, shape, even_odd, within) = (a.get(vm, 0), a.get(vm, 1), a.get(vm, 2), a.get(vm, 3));
        let shape = path(vm, &shape, 0)?;
        let Some(n) = node(vm, &n) else { return Ok(Value::Num(0.0)) };
        let within = number(Some(&within)) as usize;
        let clip = page(vm).canvas(n).and_then(|d| d.easel.clip(&shape, number(Some(&even_odd)) > 0.0, within).ok());
        Ok(Value::Num(clip.unwrap_or(within) as f64))
    }),
    // The canvas, the path, whether it is even-odd, the place, and the pen with its transform.
    ("canvasInside", 7, |vm, a| {
        let v = a.all(vm);
        let shape = path(vm, &v[1], 0)?;
        let stroke = if matches!(v.get(5), Some(Value::Obj(_))) { Some(pen(vm, &v[5])?) } else { None };
        let by = v.get(6).cloned().map_or(Ok(Vec::new()), |v| vm.list_from(&v))?;
        let by = Transform::new(list(&by, 0));
        let at = (number(v.get(3)), number(v.get(4)));
        let Some(n) = node(vm, &v[0]) else { return Ok(false.into()) };
        Ok(page(vm).canvas(n).is_some_and(|d| d.easel.is_inside(&shape, number(v.get(2)) > 0.0, stroke.as_ref().map(|s| (s, &by)), at)).into())
    }),
    // [width, left, right, up and down of what is drawn, up and down of the font, the baseline]
    ("canvasMeasure", 5, |vm, a| {
        let v = a.all(vm);
        let get = |i: usize| v.get(i).cloned().unwrap_or(NOTHING);
        let words = words(vm, &get(0))?;
        let font = font(vm, &get(1), &get(2), &get(3))?;
        let text = page(vm).text.clone();
        let all = match (font, direct(&*text)) {
            (Some(font), Some(text)) => {
                let m = text.measure(&words, &font);
                let base = baseline(text, &font, number(v.get(4)));
                [m.width, m.ink[0], m.ink[2], -base - m.ink[1], m.ink[3] + base, m.ascent, m.descent, base]
            }
            _ => [0.0; 8],
        };
        let all = all.iter().map(|n| Value::Num(*n as f64)).collect();
        Ok(vm.array(all).into())
    }),
    // None if it is not allowed.
    ("canvasRead", 5, |vm, a| {
        let v = a.all(vm);
        let Some(n) = node(vm, &v[0]) else { return Ok(Value::Null) };
        let [x, y, width, height] = [1, 2, 3, 4].map(|i| if let Some(Value::Num(n)) = v.get(i) { *n as i32 } else { 0 });
        let size = (width.max(0) as u32, height.max(0) as u32);
        vm.check_room(size.0 as usize * size.1 as usize * 4)?;
        let pixels = match page(vm).canvas(n) {
            Some(d) if d.tainted => return Ok(Value::Null),
            Some(d) => d.easel.read((x, y), size).ok(),
            None => None,
        };
        let pixels = pixels.unwrap_or_else(|| vec![0; size.0 as usize * size.1 as usize * 4]);
        Ok(vm.bytes_array(pixels).into())
    }),
    ("canvasWrite", 10, |vm, a| {
        let v = a.all(vm);
        let whole = |i: usize| if let Some(Value::Num(n)) = v.get(i) { *n as i32 } else { 0 };
        let size = (whole(2).max(0) as u32, whole(3).max(0) as u32);
        let (Some(n), Some(pixels)) = (node(vm, &v[0]), vm.bytes_of(&v[1]).map(<[u8]>::to_vec)) else { return Ok(NOTHING) };
        if pixels.len() as u64 == size.0 as u64 * size.1 as u64 * 4
            && let Some(drawn) = page(vm).canvas(n)
        {
            let _ = drawn.easel.write(&pixels, size, (whole(4), whole(5)), [whole(6), whole(7), whole(8), whole(9)]);
            done(vm, n, false);
        }
        Ok(NOTHING)
    }),
    // The bytes of a file, `false` if that is not allowed, and nothing if there is no picture.
    ("canvasFile", 3, |vm, a| {
        let v = a.all(vm);
        let Some(n) = node(vm, &v[0]) else { return Ok(Value::Null) };
        let quality = if number(v.get(1)) > 0.0 { Some(number(v.get(2))) } else { None };
        let image = match page(vm).canvas(n) {
            Some(d) if d.tainted => return Ok(false.into()),
            Some(d) => d.easel.picture().ok(),
            None => None,
        };
        let Some(bytes) = image.and_then(|i| encode_image(&i, quality).ok()) else { return Ok(Value::Null) };
        vm.check_room(bytes.len())?;
        Ok(vm.bytes_array(bytes).into())
    }),
];

#[cfg(test)]
#[path = "canvas_tests.rs"]
mod tests;
