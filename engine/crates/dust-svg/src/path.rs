//! Outlines of shapes, and the language of the `d` attribute.

use crate::geometry::{Bounds, Transform};

type Point = (f32, f32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Segment {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

/// An outline of lines and curves. It always begins with a [`Segment::Move`].
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Path {
    pub segments: Vec<Segment>,
}

/// Reads numbers that may stand together as closely as `1-.5.5`.
pub(crate) struct Numbers<'a> {
    text: &'a [u8],
    at: usize,
}

impl<'a> Numbers<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text: text.as_bytes(), at: 0 }
    }

    fn skip(&mut self) {
        while self.text.get(self.at).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
            self.at += 1;
        }
    }

    /// The 0 or 1 in an arc, which needs nothing after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = match self.text.get(self.at)? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.at += 1;
        Some(flag)
    }

    fn point(&mut self) -> Option<Point> {
        Some((self.next()?, self.next()?))
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let b = *self.text.get(self.at)?;
        if !b.is_ascii_alphabetic() {
            return None;
        }
        self.at += 1;
        Some(b)
    }
}

impl Iterator for Numbers<'_> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        self.skip();
        let start = self.at;
        let mut at = start;
        let get = |at: usize| self.text.get(at).copied().unwrap_or(0);
        if matches!(get(at), b'+' | b'-') {
            at += 1;
        }
        let digits = |at: &mut usize| {
            let from = *at;
            while get(*at).is_ascii_digit() {
                *at += 1;
            }
            *at > from
        };
        let mut any = digits(&mut at);
        if get(at) == b'.' {
            at += 1;
            any |= digits(&mut at);
        }
        if !any {
            return None;
        }
        if matches!(get(at), b'e' | b'E') {
            let mut end = at + 1;
            if matches!(get(end), b'+' | b'-') {
                end += 1;
            }
            // An "e" without digits is a unit, such as "em".
            if digits(&mut end) {
                at = end;
            }
        }
        self.at = at;
        let number: f32 = std::str::from_utf8(&self.text[start..at]).ok()?.parse().ok()?;
        number.is_finite().then_some(number)
    }
}

impl Path {
    /// Reads `d`. Up to the first mistake, everything counts.
    pub fn parse(text: &str) -> Self {
        let mut path = Self::default();
        let mut numbers = Numbers::new(text);
        path.read(&mut numbers);
        path
    }

    fn read(&mut self, n: &mut Numbers) -> Option<()> {
        let (mut here, mut start) = ((0.0, 0.0), (0.0, 0.0));
        // The last control point, for the commands that go on smoothly from it.
        let (mut cubic, mut quadratic): (Option<Point>, Option<Point>) = (None, None);
        let mut command = n.command()?;
        if !matches!(command, b'M' | b'm') {
            return None;
        }
        let mut closed = false;
        loop {
            let relative = command.is_ascii_lowercase();
            let from = here;
            let to = |p: Point| if relative { (from.0 + p.0, from.1 + p.1) } else { p };
            let kind = command.to_ascii_uppercase();
            if closed && !matches!(kind, b'M' | b'Z') {
                // After "z", the next part begins where this one did.
                self.segments.push(Segment::Move(here));
            }
            closed = false;
            let (last_cubic, last_quadratic) = (cubic.take(), quadratic.take());
            let mirror = |p: Option<Point>| p.map_or(from, |p| (2.0 * from.0 - p.0, 2.0 * from.1 - p.1));
            match kind {
                b'M' => {
                    here = to(n.point()?);
                    start = here;
                    self.segments.push(Segment::Move(here));
                }
                b'L' => {
                    here = to(n.point()?);
                    self.segments.push(Segment::Line(here));
                }
                b'H' => {
                    here.0 = n.next()? + if relative { from.0 } else { 0.0 };
                    self.segments.push(Segment::Line(here));
                }
                b'V' => {
                    here.1 = n.next()? + if relative { from.1 } else { 0.0 };
                    self.segments.push(Segment::Line(here));
                }
                b'C' | b'S' => {
                    let a = if kind == b'C' { to(n.point()?) } else { mirror(last_cubic) };
                    let b = to(n.point()?);
                    here = to(n.point()?);
                    cubic = Some(b);
                    self.segments.push(Segment::Curve(a, b, here));
                }
                b'Q' | b'T' => {
                    let control = if kind == b'Q' { to(n.point()?) } else { mirror(last_quadratic) };
                    here = to(n.point()?);
                    quadratic = Some(control);
                    let third = |p: Point| (p.0 + (control.0 - p.0) * 2.0 / 3.0, p.1 + (control.1 - p.1) * 2.0 / 3.0);
                    self.segments.push(Segment::Curve(third(from), third(here), here));
                }
                b'A' => {
                    let (radii, turn) = (n.point()?, n.next()?);
                    let (large, sweep) = (n.flag()?, n.flag()?);
                    here = to(n.point()?);
                    self.arc(from, radii, turn, large, sweep, here);
                }
                b'Z' => {
                    here = start;
                    closed = true;
                    self.segments.push(Segment::Close);
                }
                _ => return None,
            }
            // More numbers mean the same command again.
            n.skip();
            match n.command() {
                Some(next) => command = next,
                None if n.at >= n.text.len() || kind == b'Z' => return Some(()),
                None if kind == b'M' => command = if relative { b'l' } else { b'L' },
                None => {}
            }
        }
    }

    /// An arc of an ellipse, as curves of a quarter turn at most.
    fn arc(&mut self, from: Point, (rx, ry): Point, turn: f32, large: bool, sweep: bool, to: Point) {
        let (mut rx, mut ry) = (rx.abs() as f64, ry.abs() as f64);
        if from == to {
            return;
        }
        if rx < 1e-9 || ry < 1e-9 {
            return self.segments.push(Segment::Line(to));
        }
        let (sin, cos) = (turn as f64).to_radians().sin_cos();
        let (x1, y1, x2, y2) = (from.0 as f64, from.1 as f64, to.0 as f64, to.1 as f64);
        let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
        let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
        // Radii that are too small grow until they reach.
        let need = (x / rx).powi(2) + (y / ry).powi(2);
        if need > 1.0 {
            (rx, ry) = (rx * need.sqrt(), ry * need.sqrt());
        }
        let below = (rx * y).powi(2) + (ry * x).powi(2);
        let root = (((rx * ry).powi(2) - below) / below).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
        let (cx, cy) = (root * rx * y / ry, -root * ry * x / rx);
        let center = (cos * cx - sin * cy + (x1 + x2) / 2.0, sin * cx + cos * cy + (y1 + y2) / 2.0);
        let begin = ((y - cy) / ry).atan2((x - cx) / rx);
        let mut angle = ((-y - cy) / ry).atan2((-x - cx) / rx) - begin;
        let full = std::f64::consts::TAU;
        if sweep && angle < 0.0 {
            angle += full;
        } else if !sweep && angle > 0.0 {
            angle -= full;
        }
        let steps = (angle.abs() / (full / 4.0) - 1e-6).ceil().max(1.0);
        let each = angle / steps;
        let reach = 4.0 / 3.0 * (each / 4.0).tan();
        let at = |x: f64, y: f64| ((center.0 + cos * rx * x - sin * ry * y) as f32, (center.1 + sin * rx * x + cos * ry * y) as f32);
        for i in 0..steps as usize {
            let (s, c) = (begin + each * i as f64).sin_cos();
            let (t, d) = (begin + each * (i + 1) as f64).sin_cos();
            let end = if i + 1 == steps as usize { to } else { at(d, t) };
            self.segments.push(Segment::Curve(at(c - reach * s, s + reach * c), at(d + reach * t, t - reach * d), end));
        }
    }

    pub fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> Self {
        let mut path = Self { segments: vec![Segment::Move((x + rx, y))] };
        path.arc((x + rx, y), (rx, ry), 0.0, false, true, (x - rx, y));
        path.arc((x - rx, y), (rx, ry), 0.0, false, true, (x + rx, y));
        path.segments.push(Segment::Close);
        path
    }

    pub fn rect(x: f32, y: f32, width: f32, height: f32, rx: f32, ry: f32) -> Self {
        let (right, bottom) = (x + width, y + height);
        let (rx, ry) = (rx.min(width / 2.0), ry.min(height / 2.0));
        if rx <= 0.0 || ry <= 0.0 {
            return Self::polygon(&[(x, y), (right, y), (right, bottom), (x, bottom)], true);
        }
        let mut path = Self { segments: vec![Segment::Move((x + rx, y))] };
        let corners = [
            ((right - rx, y), (right, y + ry)),
            ((right, bottom - ry), (right - rx, bottom)),
            ((x + rx, bottom), (x, bottom - ry)),
            ((x, y + ry), (x + rx, y)),
        ];
        for (from, to) in corners {
            path.segments.push(Segment::Line(from));
            path.arc(from, (rx, ry), 0.0, false, true, to);
        }
        path.segments.push(Segment::Close);
        path
    }

    pub fn polygon(points: &[Point], closed: bool) -> Self {
        let mut segments: Vec<_> = points.iter().enumerate().map(|(i, &p)| if i == 0 { Segment::Move(p) } else { Segment::Line(p) }).collect();
        if closed && !segments.is_empty() {
            segments.push(Segment::Close);
        }
        Self { segments }
    }

    /// Without its outline.
    pub fn bounds(&self, by: &Transform) -> Option<Bounds> {
        let mut all: Option<Bounds> = None;
        let mut here = (0.0, 0.0);
        let mut add = |p: Point| match &mut all {
            Some(all) => all.add(p),
            None => all = Some(Bounds::at(p)),
        };
        for segment in &self.segments {
            match *segment {
                Segment::Move(p) | Segment::Line(p) => {
                    here = by.apply(p);
                    add(here);
                }
                Segment::Curve(a, b, c) => {
                    let (a, b, c) = (by.apply(a), by.apply(b), by.apply(c));
                    let curve = |p: [f32; 4], t: f32| {
                        let u = 1.0 - t;
                        u * u * u * p[0] + 3.0 * u * u * t * p[1] + 3.0 * u * t * t * p[2] + t * t * t * p[3]
                    };
                    let (xs, ys) = ([here.0, a.0, b.0, c.0], [here.1, a.1, b.1, c.1]);
                    for t in turns(xs).into_iter().chain(turns(ys)).flatten() {
                        add((curve(xs, t), curve(ys, t)));
                    }
                    here = c;
                    add(here);
                }
                Segment::Close => {}
            }
        }
        all
    }
}

/// Where a curve turns around in one direction.
fn turns(p: [f32; 4]) -> [Option<f32>; 2] {
    let a = -p[0] + 3.0 * p[1] - 3.0 * p[2] + p[3];
    let b = 2.0 * (p[0] - 2.0 * p[1] + p[2]);
    let c = p[1] - p[0];
    let inside = |t: f32| (t > 0.0 && t < 1.0).then_some(t);
    if a.abs() < 1e-6 {
        return [if b.abs() < 1e-9 { None } else { inside(-c / b) }, None];
    }
    let root = b * b - 4.0 * a * c;
    if root < 0.0 {
        return [None, None];
    }
    let root = root.sqrt();
    [inside((-b + root) / (2.0 * a)), inside((-b - root) / (2.0 * a))]
}
