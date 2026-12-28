//! The properties that only shapes in SVG have.

use crate::color::Color;
use crate::style::ComputedStyle;
use crate::token::{Token, components, function, split_commas};
use crate::value::{Length, Units};

/// What a shape is filled or its outline drawn with.
#[derive(Clone, PartialEq, Debug)]
pub enum Paint {
    None,
    Color(Color),
    /// `currentcolor`, which stays that: a shape can be used where another color is current.
    Current,
    /// The id of a gradient or pattern, and what to take if there is none.
    Server(String, Option<Box<Paint>>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextAnchor {
    Start,
    Middle,
    End,
}

/// Which height of the text is at its `y`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Baseline {
    Alphabetic,
    Middle,
    Hanging,
    Bottom,
}

/// All of these are inherited.
#[derive(Clone, PartialEq, Debug)]
pub struct SvgStyle {
    pub fill: Paint,
    pub fill_opacity: f32,
    pub fill_even_odd: bool,
    pub clip_even_odd: bool,
    pub stroke: Paint,
    pub stroke_opacity: f32,
    pub stroke_width: Length,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f32,
    pub dashes: Vec<Length>,
    pub dash_offset: Length,
    pub anchor: TextAnchor,
    pub baseline: Baseline,
}

impl Default for SvgStyle {
    fn default() -> Self {
        Self {
            fill: Paint::Color(Color::BLACK),
            fill_opacity: 1.0,
            fill_even_odd: false,
            clip_even_odd: false,
            stroke: Paint::None,
            stroke_opacity: 1.0,
            stroke_width: Length::Px(1.0),
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
            dashes: Vec::new(),
            dash_offset: Length::ZERO,
            anchor: TextAnchor::Start,
            baseline: Baseline::Alphabetic,
        }
    }
}

/// One function of `transform`.
#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    Move(Length, Length),
    Scale(f32, f32),
    /// In degrees, clockwise.
    Rotate(f32),
    Skew(f32, f32),
    Matrix([f32; 6]),
}

/// Which of the inherited properties an element sets itself. `<use>` puts elements where they
/// inherit from others than in the document, so this has to be known.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Given(u32);

const NAMES: [&str; 15] = [
    "fill",
    "fill-opacity",
    "fill-rule",
    "clip-rule",
    "stroke",
    "stroke-opacity",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "text-anchor",
    "dominant-baseline",
    "color",
];

impl Given {
    pub(crate) fn note(&mut self, name: &str) {
        if let Some(i) = NAMES.iter().position(|n| *n == name) {
            self.0 |= 1 << i;
        }
    }

    pub(crate) fn drop(&mut self, name: &str) {
        if let Some(i) = NAMES.iter().position(|n| *n == name) {
            self.0 &= !(1 << i);
        }
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn color(self) -> bool {
        self.0 & 1 << 14 != 0
    }
}

impl SvgStyle {
    /// Takes over the properties that are given.
    pub fn take(&mut self, from: &SvgStyle, given: Given) {
        for (i, name) in NAMES.iter().enumerate() {
            if given.0 & 1 << i != 0 {
                self.copy(name, from);
            }
        }
    }

    pub(crate) fn copy(&mut self, name: &str, from: &SvgStyle) -> Option<()> {
        match name {
            "fill" => self.fill = from.fill.clone(),
            "fill-opacity" => self.fill_opacity = from.fill_opacity,
            "fill-rule" => self.fill_even_odd = from.fill_even_odd,
            "clip-rule" => self.clip_even_odd = from.clip_even_odd,
            "stroke" => self.stroke = from.stroke.clone(),
            "stroke-opacity" => self.stroke_opacity = from.stroke_opacity,
            "stroke-width" => self.stroke_width = from.stroke_width.clone(),
            "stroke-linecap" => self.cap = from.cap,
            "stroke-linejoin" => self.join = from.join,
            "stroke-miterlimit" => self.miter_limit = from.miter_limit,
            "stroke-dasharray" => self.dashes = from.dashes.clone(),
            "stroke-dashoffset" => self.dash_offset = from.dash_offset.clone(),
            "text-anchor" => self.anchor = from.anchor,
            "dominant-baseline" => self.baseline = from.baseline,
            _ => return None,
        }
        Some(())
    }
}

/// What comes after the `#` of an address.
pub(crate) fn fragment(url: &str) -> Option<String> {
    url.split_once('#').map(|(_, id)| id.to_string()).filter(|id| !id.is_empty())
}

fn paint(value: &[Token]) -> Option<Paint> {
    let parts = components(value);
    let (first, rest) = parts.split_first()?;
    match first {
        [Token::Url(url)] => {
            let or = if rest.is_empty() { None } else { Some(Box::new(plain(rest.first()?)?)) };
            Some(Paint::Server(fragment(url).unwrap_or_default(), or))
        }
        _ if rest.is_empty() => plain(first),
        _ => None,
    }
}

fn plain(part: &[Token]) -> Option<Paint> {
    match part {
        [Token::Ident(word)] if word.eq_ignore_ascii_case("none") => Some(Paint::None),
        [Token::Ident(word)] if word.eq_ignore_ascii_case("currentcolor") => Some(Paint::Current),
        _ => Color::parse(part, Color::BLACK).map(Paint::Color),
    }
}

/// Lengths here can go without a unit.
fn length(part: &[Token], units: &Units) -> Option<Length> {
    match part {
        [Token::Number(n)] => Some(Length::Px(*n)),
        _ => units.length(part),
    }
}

fn opacity(value: &[Token]) -> Option<f32> {
    match value {
        [Token::Number(n)] => Some(n.clamp(0.0, 1.0)),
        [Token::Percent(p)] => Some((p / 100.0).clamp(0.0, 1.0)),
        _ => None,
    }
}

pub(crate) fn apply(style: &mut ComputedStyle, name: &str, word: &str, value: &[Token], units: &Units) -> Option<()> {
    match name {
        "stop-color" => {
            style.stop_color = Color::parse(value, style.color)?;
            return Some(());
        }
        "stop-opacity" => {
            style.stop_opacity = opacity(value)?;
            return Some(());
        }
        "vector-effect" => {
            style.fixed_stroke = word == "non-scaling-stroke";
            return Some(());
        }
        "clip-path" | "-webkit-clip-path" => {
            style.clip_path = match value {
                [Token::Url(url)] => Some(fragment(url)?),
                _ if word == "none" => None,
                _ => return None,
            };
            return Some(());
        }
        "transform-origin" => {
            style.transform_origin = Some(crate::properties::background_position(&components(value), units)?);
            return Some(());
        }
        _ if !NAMES.contains(&name) => return None,
        _ => {}
    }
    let even_odd = || match word {
        "evenodd" => Some(true),
        "nonzero" => Some(false),
        _ => None,
    };
    let mut new = (*style.svg).clone();
    match name {
        "fill" => new.fill = paint(value)?,
        "stroke" => new.stroke = paint(value)?,
        "fill-opacity" => new.fill_opacity = opacity(value)?,
        "stroke-opacity" => new.stroke_opacity = opacity(value)?,
        "fill-rule" => new.fill_even_odd = even_odd()?,
        "clip-rule" => new.clip_even_odd = even_odd()?,
        "stroke-width" => new.stroke_width = length(value, units)?,
        "stroke-linecap" => {
            new.cap = match word {
                "butt" => LineCap::Butt,
                "round" => LineCap::Round,
                "square" => LineCap::Square,
                _ => return None,
            }
        }
        "stroke-linejoin" => {
            new.join = match word {
                "miter" | "miter-clip" | "arcs" => LineJoin::Miter,
                "round" => LineJoin::Round,
                "bevel" => LineJoin::Bevel,
                _ => return None,
            }
        }
        "stroke-miterlimit" => new.miter_limit = units.number(value)?.max(1.0),
        "stroke-dasharray" => {
            new.dashes = if word == "none" {
                Vec::new()
            } else {
                split_commas(value).into_iter().flat_map(components).map(|p| length(p, units)).collect::<Option<_>>()?
            }
        }
        "stroke-dashoffset" => new.dash_offset = length(value, units)?,
        "text-anchor" => {
            new.anchor = match word {
                "start" => TextAnchor::Start,
                "middle" => TextAnchor::Middle,
                "end" => TextAnchor::End,
                _ => return None,
            }
        }
        "dominant-baseline" => {
            new.baseline = match word {
                "auto" | "alphabetic" | "baseline" => Baseline::Alphabetic,
                "middle" | "central" | "mathematical" => Baseline::Middle,
                "hanging" | "text-before-edge" | "text-top" => Baseline::Hanging,
                "ideographic" | "text-after-edge" | "text-bottom" => Baseline::Bottom,
                _ => return None,
            }
        }
        _ => return None,
    }
    style.svg = std::rc::Rc::new(new);
    Some(())
}

/// The functions of `transform`, in CSS and in the attribute, where units are left out.
pub(crate) fn degrees(part: &[Token]) -> Option<f32> {
    match part {
        [Token::Number(n)] => Some(*n),
        [Token::Dimension(n, unit)] => match unit.as_str() {
            "deg" => Some(*n),
            "rad" => Some(n.to_degrees()),
            "turn" => Some(n * 360.0),
            "grad" => Some(n * 0.9),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn steps(value: &[Token], units: &Units) -> Option<Vec<Step>> {
    let mut out = Vec::new();
    for part in components(value) {
        if matches!(part, [Token::Comma]) {
            continue;
        }
        let (name, args) = function(part)?;
        let args: Vec<&[Token]> = split_commas(args).into_iter().flat_map(components).collect();
        let number = |i: usize| match args.get(i)? {
            [Token::Number(n)] => Some(*n),
            [Token::Percent(p)] => Some(p / 100.0),
            _ => None,
        };
        let angle = |i: usize| degrees(args.get(i)?);
        let far = |i: usize| length(args.get(i)?, units);
        match name.to_ascii_lowercase().as_str() {
            "translate" => out.push(Step::Move(far(0)?, far(1).unwrap_or(Length::ZERO))),
            "translatex" => out.push(Step::Move(far(0)?, Length::ZERO)),
            "translatey" => out.push(Step::Move(Length::ZERO, far(0)?)),
            "translate3d" => out.push(Step::Move(far(0)?, far(1)?)),
            "scale" | "scale3d" => out.push(Step::Scale(number(0)?, number(1).or(number(0))?)),
            "scalex" => out.push(Step::Scale(number(0)?, 1.0)),
            "scaley" => out.push(Step::Scale(1.0, number(0)?)),
            "rotate" | "rotatez" => match (number(1), number(2)) {
                (Some(x), Some(y)) => out.extend([
                    Step::Move(Length::Px(x), Length::Px(y)),
                    Step::Rotate(angle(0)?),
                    Step::Move(Length::Px(-x), Length::Px(-y)),
                ]),
                _ => out.push(Step::Rotate(angle(0)?)),
            },
            "skew" => out.push(Step::Skew(angle(0)?, angle(1).unwrap_or(0.0))),
            "skewx" => out.push(Step::Skew(angle(0)?, 0.0)),
            "skewy" => out.push(Step::Skew(0.0, angle(0)?)),
            "matrix" => {
                let m: Option<Vec<f32>> = (0..6).map(number).collect();
                out.push(Step::Matrix(m?.try_into().ok()?));
            }
            // Without depth, turning something away only makes it narrower.
            "rotatex" => out.push(Step::Scale(1.0, angle(0)?.to_radians().cos())),
            "rotatey" => out.push(Step::Scale(angle(0)?.to_radians().cos(), 1.0)),
            "rotate3d" => {
                let turn = angle(3)?;
                let cos = turn.to_radians().cos();
                out.push(match (number(0)? != 0.0, number(1)? != 0.0, number(2)? != 0.0) {
                    (false, false, _) => Step::Rotate(turn * number(2)?.signum()),
                    (true, false, false) => Step::Scale(1.0, cos),
                    (false, true, false) => Step::Scale(cos, 1.0),
                    _ => return Some(out),
                });
            }
            "matrix3d" => {
                let m: Option<Vec<f32>> = (0..16).map(number).collect();
                let m = m?;
                out.push(Step::Matrix([m[0], m[1], m[4], m[5], m[12], m[13]]));
            }
            "translatez" | "scalez" | "perspective" => {}
            _ => return None,
        }
    }
    Some(out)
}

/// Reads the `transform` attribute.
pub fn parse_transform(text: &str) -> Vec<Step> {
    let tokens = crate::token::tokenize(text);
    steps(crate::token::trim(&tokens), &Units { em: 16.0, rem: 16.0, width: 0.0, height: 0.0 }).unwrap_or_default()
}
