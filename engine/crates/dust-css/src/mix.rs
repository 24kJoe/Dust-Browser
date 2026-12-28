//! What lies between two styles.

use std::rc::Rc;

use crate::color::Color;
use crate::properties::copy;
use crate::style::*;
use crate::svg::{Paint, Step};
use crate::value::{Calc, Length};

pub(crate) fn one_of(name: &str, list: &[&str]) -> bool {
    list.contains(&name)
}

/// Whether a round of an animation goes backwards.
pub(crate) fn back_and_forth((reverse, alternate): (bool, bool), round: f64) -> bool {
    reverse != (alternate && round % 2.0 == 1.0)
}

/// Something that has values in between.
trait Mix: Sized {
    /// None if there is nothing in between these two.
    fn mix(&self, to: &Self, t: f32) -> Option<Self>;
}

impl Mix for f32 {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        Some(self + (to - self) * t)
    }
}

impl Mix for u16 {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        Some((*self as f32).mix(&(*to as f32), t)?.round().clamp(1.0, 1000.0) as u16)
    }
}

/// Seen for as long as there is anything of it to see.
impl Mix for bool {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        Some(if t <= 0.0 { *self } else if t >= 1.0 { *to } else { *self || *to })
    }
}

impl Mix for Color {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        let a = (self.a as f32).mix(&(to.a as f32), t)?.clamp(0.0, 255.0);
        // What is hardly there hardly counts.
        let part = |x: u8, y: u8| {
            let sum = (x as f32 * self.a as f32).mix(&(y as f32 * to.a as f32), t).unwrap_or(0.0);
            if a < 0.5 { 0 } else { (sum / a).round().clamp(0.0, 255.0) as u8 }
        };
        Some(Color { r: part(self.r, to.r), g: part(self.g, to.g), b: part(self.b, to.b), a: a.round() as u8 })
    }
}

impl Calc {
    /// In pixels and percent, if it is no more than that.
    fn flat(&self) -> Option<(f32, f32)> {
        match self {
            Calc::Sum { px, percent } => Some((*px, *percent)),
            Calc::Add(a, b) => a.flat().zip(b.flat()).map(|(a, b)| (a.0 + b.0, a.1 + b.1)),
            Calc::Scale(a, by) => a.flat().map(|a| (a.0 * by, a.1 * by)),
            Calc::Min(_) | Calc::Max(_) | Calc::Round(..) | Calc::Abs(_) => None,
        }
    }
}

impl Mix for Length {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        let flat = |l: &Length| match l {
            Length::Px(px) => Some((*px, 0.0)),
            Length::Percent(p) => Some((0.0, *p)),
            Length::Calc(calc) => calc.flat(),
            _ => None,
        };
        let (a, b) = (flat(self)?, flat(to)?);
        let (px, percent) = (a.0.mix(&b.0, t)?, a.1.mix(&b.1, t)?);
        Some(match (px, percent) {
            (px, 0.0) => Length::Px(px),
            (0.0, percent) => Length::Percent(percent),
            (px, percent) => Length::Calc(Rc::new(Calc::Sum { px, percent })),
        })
    }
}

impl<A: Mix, B: Mix> Mix for (A, B) {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        Some((self.0.mix(&to.0, t)?, self.1.mix(&to.1, t)?))
    }
}

impl<T: Mix> Mix for Vec<T> {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        if self.len() != to.len() {
            return None;
        }
        self.iter().zip(to).map(|(a, b)| a.mix(b, t)).collect()
    }
}

impl Mix for Option<(Length, Length)> {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        let half = (Length::Percent(50.0), Length::Percent(50.0));
        Some(Some(self.as_ref().unwrap_or(&half).mix(to.as_ref().unwrap_or(&half), t)?))
    }
}

impl Mix for LineHeight {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        Some(match (self, to) {
            (LineHeight::Number(a), LineHeight::Number(b)) => LineHeight::Number(a.mix(b, t)?),
            (LineHeight::Px(a), LineHeight::Px(b)) => LineHeight::Px(a.mix(b, t)?),
            _ => return None,
        })
    }
}

impl Mix for Paint {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        match (self, to) {
            (Paint::Color(a), Paint::Color(b)) => Some(Paint::Color(a.mix(b, t)?)),
            _ => None,
        }
    }
}

impl Mix for Breadth {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        Some(match (self, to) {
            (Breadth::Length(a), Breadth::Length(b)) => Breadth::Length(a.mix(b, t)?),
            (Breadth::Fraction(a), Breadth::Fraction(b)) => Breadth::Fraction(a.mix(b, t)?.max(0.0)),
            (a, b) if a == b => a.clone(),
            _ => return None,
        })
    }
}

impl Mix for Tracks {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        let all = |a: &[Track], b: &[Track]| -> Option<Vec<Track>> {
            let one = |(a, b): (&Track, &Track)| Some(Track { min: a.min.mix(&b.min, t)?, max: a.max.mix(&b.max, t)? });
            (a.len() == b.len()).then(|| a.iter().zip(b).map(one).collect())?
        };
        if self.is_none() || self.fit != to.fit || self.repeated != to.repeated {
            return None;
        }
        Some(Tracks { before: all(&self.before, &to.before)?, after: all(&self.after, &to.after)?, ..to.clone() })
    }
}

/// A list of shadows, where those that only one has come out of nothing.
struct Shadows<'a>(&'a [Shadow]);

impl Shadows<'_> {
    fn mix(&self, to: &Self, t: f32) -> Vec<Shadow> {
        let none = Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 0.0, color: Color { r: 0, g: 0, b: 0, a: 0 } };
        let between = |a: f32, b: f32| a + (b - a) * t;
        (0..self.0.len().max(to.0.len()))
            .map(|i| {
                let (a, b) = (self.0.get(i).unwrap_or(&none), to.0.get(i).unwrap_or(&none));
                let color = a.color.mix(&b.color, t).unwrap_or(b.color);
                Shadow { x: between(a.x, b.x), y: between(a.y, b.y), blur: between(a.blur, b.blur).max(0.0), spread: between(a.spread, b.spread), color }
            })
            .collect()
    }
}

impl Mix for Vec<Step> {
    fn mix(&self, to: &Self, t: f32) -> Option<Self> {
        let still = |step: &Step| match step {
            Step::Move(..) => Step::Move(Length::ZERO, Length::ZERO),
            Step::Scale(..) => Step::Scale(1.0, 1.0),
            Step::Rotate(_) => Step::Rotate(0.0),
            Step::Skew(..) => Step::Skew(0.0, 0.0),
            Step::Matrix(_) => Step::Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        };
        let one = |i: usize| {
            let (a, b) = match (self.get(i), to.get(i)) {
                (Some(a), Some(b)) => (a.clone(), b.clone()),
                (Some(a), None) => (a.clone(), still(a)),
                (None, Some(b)) => (still(b), b.clone()),
                (None, None) => return None,
            };
            Some(match (a, b) {
                (Step::Move(ax, ay), Step::Move(bx, by)) => Step::Move(ax.mix(&bx, t)?, ay.mix(&by, t)?),
                (Step::Scale(ax, ay), Step::Scale(bx, by)) => Step::Scale(ax.mix(&bx, t)?, ay.mix(&by, t)?),
                (Step::Rotate(a), Step::Rotate(b)) => Step::Rotate(a.mix(&b, t)?),
                (Step::Skew(ax, ay), Step::Skew(bx, by)) => Step::Skew(ax.mix(&bx, t)?, ay.mix(&by, t)?),
                (Step::Matrix(a), Step::Matrix(b)) => Step::Matrix(between(a, b, t)),
                _ => return None,
            })
        };
        let steps: Option<Vec<Step>> = (0..self.len().max(to.len())).map(one).collect();
        steps.or_else(|| Some(vec![Step::Matrix(between(matrix(self)?, matrix(to)?, t))]))
    }
}

/// All steps as one, unless that takes knowing the size of the box.
fn matrix(steps: &[Step]) -> Option<[f32; 6]> {
    let mut all = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for step in steps {
        let [a, b, c, d, e, f] = match step {
            Step::Move(Length::Px(x), Length::Px(y)) => [1.0, 0.0, 0.0, 1.0, *x, *y],
            Step::Move(..) => return None,
            Step::Scale(x, y) => [*x, 0.0, 0.0, *y, 0.0, 0.0],
            Step::Rotate(degrees) => {
                let (sin, cos) = degrees.to_radians().sin_cos();
                [cos, sin, -sin, cos, 0.0, 0.0]
            }
            Step::Skew(x, y) => [1.0, y.to_radians().tan(), x.to_radians().tan(), 1.0, 0.0, 0.0],
            Step::Matrix(m) => *m,
        };
        let m = all;
        all = [
            m[0] * a + m[2] * b,
            m[1] * a + m[3] * b,
            m[0] * c + m[2] * d,
            m[1] * c + m[3] * d,
            m[0] * e + m[2] * f + m[4],
            m[1] * e + m[3] * f + m[5],
        ];
    }
    Some(all)
}

/// Turning, stretching and slanting each go their own way.
fn between(from: [f32; 6], to: [f32; 6], t: f32) -> [f32; 6] {
    let parts = |[a, b, c, d, e, f]: [f32; 6]| {
        let wide = a.hypot(b);
        let angle = b.atan2(a);
        let slant = if wide > 0.0 { (a * c + b * d) / wide } else { 0.0 };
        let high = if wide > 0.0 { (a * d - b * c) / wide } else { c.hypot(d) };
        [angle, wide, high, slant, e, f]
    };
    let (a, mut b) = (parts(from), parts(to));
    let pi = std::f32::consts::PI;
    // The short way around.
    b[0] -= ((b[0] - a[0] + pi) / (2.0 * pi)).floor() * 2.0 * pi;
    let m: [f32; 6] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    let (sin, cos) = m[0].sin_cos();
    [cos * m[1], sin * m[1], cos * m[3] - sin * m[2], sin * m[3] + cos * m[2], m[4], m[5]]
}

macro_rules! table {
    ($($name:literal $s:ident $place:expr;)* svg $($shape:literal $v:ident $part:expr;)*) => {
        /// The properties that have something in between.
        pub(crate) const MIXED: &[&str] = &["box-shadow", $($name,)* $($shape,)*];

        fn try_mix(name: &str, out: &mut ComputedStyle, a: &ComputedStyle, b: &ComputedStyle, t: f32) -> bool {
            match name {
                "box-shadow" => out.shadows = Shadows(&a.shadows).mix(&Shadows(&b.shadows), t),
                $($name => {
                    let from = { let $s = a; &$place };
                    let to = { let $s = b; &$place };
                    let Some(value) = from.mix(to, t) else { return false };
                    let $s = out;
                    $place = value;
                })*
                $($shape => {
                    let from = { let $v = &a.svg; &$part };
                    let to = { let $v = &b.svg; &$part };
                    let Some(value) = from.mix(to, t) else { return false };
                    let $v = Rc::make_mut(&mut out.svg);
                    $part = value;
                    out.given.note(name);
                })*
                _ => return false,
            }
            true
        }

        /// Whether two styles are not the same in a property.
        pub(crate) fn differs(name: &str, a: &ComputedStyle, b: &ComputedStyle) -> bool {
            match name {
                "box-shadow" => a.shadows != b.shadows,
                $($name => { let from = { let $s = a; &$place }; let to = { let $s = b; &$place }; from != to })*
                $($shape => { let from = { let $v = &a.svg; &$part }; let to = { let $v = &b.svg; &$part }; from != to })*
                _ => {
                    // Copying tells for all the others.
                    let mut c = a.clone();
                    copy(&mut c, name, b).is_some() && c != *a
                }
            }
        }
    };
}

table! {
    "opacity" s s.opacity;
    "color" s s.color;
    "background-color" s s.background_color;
    "background-position" s s.background_position;
    "border-top-color" s s.border.top.color;
    "border-right-color" s s.border.right.color;
    "border-bottom-color" s s.border.bottom.color;
    "border-left-color" s s.border.left.color;
    "border-top-width" s s.border.top.width;
    "border-right-width" s s.border.right.width;
    "border-bottom-width" s s.border.bottom.width;
    "border-left-width" s s.border.left.width;
    "border-top-left-radius" s s.radius[0];
    "border-top-right-radius" s s.radius[1];
    "border-bottom-right-radius" s s.radius[2];
    "border-bottom-left-radius" s s.radius[3];
    "width" s s.width;
    "height" s s.height;
    "min-width" s s.min_width;
    "min-height" s s.min_height;
    "max-width" s s.max_width;
    "max-height" s s.max_height;
    "margin-top" s s.margin.top;
    "margin-right" s s.margin.right;
    "margin-bottom" s s.margin.bottom;
    "margin-left" s s.margin.left;
    "padding-top" s s.padding.top;
    "padding-right" s s.padding.right;
    "padding-bottom" s s.padding.bottom;
    "padding-left" s s.padding.left;
    "top" s s.inset.top;
    "right" s s.inset.right;
    "bottom" s s.inset.bottom;
    "left" s s.inset.left;
    "transform" s s.transform;
    "transform-origin" s s.transform_origin;
    "translate" s s.translate;
    "rotate" s s.rotate;
    "scale" s s.scale;
    "font-size" s s.font_size;
    "font-weight" s s.font_weight;
    "letter-spacing" s s.letter_spacing;
    "line-height" s s.line_height;
    "text-indent" s s.text_indent;
    "visibility" s s.visible;
    "flex-grow" s s.flex_grow;
    "flex-shrink" s s.flex_shrink;
    "flex-basis" s s.flex_basis;
    "row-gap" s s.row_gap;
    "column-gap" s s.column_gap;
    "grid-template-columns" s s.grid_columns;
    "grid-template-rows" s s.grid_rows;
    "stop-color" s s.stop_color;
    "stop-opacity" s s.stop_opacity;
    svg
    "fill" v v.fill;
    "fill-opacity" v v.fill_opacity;
    "stroke" v v.stroke;
    "stroke-opacity" v v.stroke_opacity;
    "stroke-width" v v.stroke_width;
    "stroke-dashoffset" v v.dash_offset;
    "stroke-dasharray" v v.dashes;
}

/// Those that jump half way.
const JUMPS: &[&str] = &[
    "display", "position", "z-index", "background-image", "background-size", "background-repeat", "content", "clip-path", "mask-image", "overflow",
    "overflow-x", "overflow-y", "text-align", "text-decoration", "font-style", "font-family", "white-space", "order", "border-top-style",
    "border-right-style", "border-bottom-style", "border-left-style",
];

pub(crate) fn mix(name: &str, out: &mut ComputedStyle, a: &ComputedStyle, b: &ComputedStyle, t: f32) {
    if !try_mix(name, out, a, b, t) {
        copy(out, name, if t < 0.5 { a } else { b });
        out.given.note(name);
    }
    // Some curves go past their end, where these mean nothing.
    match name {
        "opacity" => out.opacity = out.opacity.clamp(0.0, 1.0),
        "border-top-width" => out.border.top.width = out.border.top.width.max(0.0),
        "border-right-width" => out.border.right.width = out.border.right.width.max(0.0),
        "border-bottom-width" => out.border.bottom.width = out.border.bottom.width.max(0.0),
        "border-left-width" => out.border.left.width = out.border.left.width.max(0.0),
        "font-size" => out.font_size = out.font_size.max(0.0),
        "flex-grow" => out.flex_grow = out.flex_grow.max(0.0),
        "flex-shrink" => out.flex_shrink = out.flex_shrink.max(0.0),
        "width" | "height" | "min-width" | "min-height" | "max-width" | "max-height" | "flex-basis" => {
            for l in [&mut out.width, &mut out.height, &mut out.min_width, &mut out.min_height, &mut out.max_width, &mut out.max_height, &mut out.flex_basis] {
                if matches!(l, Length::Px(v) | Length::Percent(v) if *v < 0.0) {
                    *l = Length::ZERO;
                }
            }
        }
        _ if name.starts_with("padding") => {
            for l in [&mut out.padding.top, &mut out.padding.right, &mut out.padding.bottom, &mut out.padding.left] {
                if matches!(l, Length::Px(v) | Length::Percent(v) if *v < 0.0) {
                    *l = Length::ZERO;
                }
            }
        }
        _ => {}
    }
}

/// Whether there is a way from one to the other.
pub(crate) fn can_mix(name: &str, a: &ComputedStyle, b: &ComputedStyle) -> bool {
    try_mix(name, &mut a.clone(), a, b, 0.5)
}

/// What a property is made of. Nothing if nothing is known about it.
pub(crate) fn longhands(name: &str) -> Vec<&'static str> {
    let sides = |before: &str, after: &str| {
        let own = |side: &&str| format!("{before}{side}{after}");
        let names: Vec<String> = ["top", "right", "bottom", "left"].iter().map(|s| own(&s)).collect();
        MIXED.iter().chain(JUMPS).copied().filter(|m| names.iter().any(|n| n == m)).collect::<Vec<_>>()
    };
    let name = name.strip_prefix("-webkit-").unwrap_or(name);
    match name {
        "margin" => sides("margin-", ""),
        "padding" => sides("padding-", ""),
        "inset" => sides("", ""),
        "border-color" => sides("border-", "-color"),
        "border-width" => sides("border-", "-width"),
        "border-style" => sides("border-", "-style"),
        "border" => ["-color", "-width", "-style"].iter().flat_map(|part| sides("border-", part)).collect(),
        "border-top" => vec!["border-top-color", "border-top-width", "border-top-style"],
        "border-right" => vec!["border-right-color", "border-right-width", "border-right-style"],
        "border-bottom" => vec!["border-bottom-color", "border-bottom-width", "border-bottom-style"],
        "border-left" => vec!["border-left-color", "border-left-width", "border-left-style"],
        "border-radius" => vec!["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"],
        "margin-inline" => vec!["margin-left", "margin-right"],
        "margin-block" => vec!["margin-top", "margin-bottom"],
        "margin-inline-start" => vec!["margin-left"],
        "margin-inline-end" => vec!["margin-right"],
        "margin-block-start" => vec!["margin-top"],
        "margin-block-end" => vec!["margin-bottom"],
        "padding-inline" => vec!["padding-left", "padding-right"],
        "padding-block" => vec!["padding-top", "padding-bottom"],
        "padding-block-start" => vec!["padding-top"],
        "padding-block-end" => vec!["padding-bottom"],
        "inset-inline" => vec!["left", "right"],
        "inset-block" => vec!["top", "bottom"],
        "inset-inline-start" => vec!["left"],
        "inset-inline-end" => vec!["right"],
        "inline-size" => vec!["width"],
        "block-size" => vec!["height"],
        "background" => vec!["background-color", "background-position", "background-image", "background-size", "background-repeat"],
        "background-position-x" | "background-position-y" => vec!["background-position"],
        "font" => vec!["font-size", "font-weight", "line-height", "font-style", "font-family"],
        "flex" => vec!["flex-grow", "flex-shrink", "flex-basis"],
        "gap" => vec!["row-gap", "column-gap"],
        "overflow" => vec!["overflow-x", "overflow-y"],
        "mask" => vec!["mask-image"],
        "text-decoration-line" | "text-decoration-color" => vec!["text-decoration"],
        _ => MIXED.iter().chain(JUMPS).copied().filter(|m| *m == name).collect(),
    }
}
