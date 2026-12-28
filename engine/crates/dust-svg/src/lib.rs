//! SVG: drawings made of shapes.
//!
//! [`Scene::parse`] reads a file, and [`Reader`] an `<svg>` inside of a page. Both give a
//! [`Scene`]: shapes with everything worked out, from styles to `<use>`, that can be drawn
//! without knowing the document. What draws it is in `dust-render`.

mod geometry;
mod path;
mod read;

pub use geometry::{Bounds, Transform};
pub use path::{Path, Segment};
pub use read::{Reader, transform_of, turn_of};

use dust_css::{Cascade, Color, Environment, LineCap, LineJoin, TextAnchor, parse_stylesheet};

/// A drawing.
#[derive(Clone, PartialEq, Debug)]
pub struct Scene {
    /// How large it is by itself, in CSS pixels.
    pub size: (f32, f32),
    /// Whether that is what the drawing says; else it has only a shape, or not even that.
    pub sized: bool,
    /// Whether the width and height belong together.
    pub shaped: bool,
    /// The part of the plane that is shown: x, y, width and height.
    pub view_box: Option<[f32; 4]>,
    pub fit: Fit,
    /// Turns and scales the whole drawing around its middle.
    pub turn: Transform,
    pub nodes: Vec<Node>,
    /// The addresses of the images in it.
    pub images: Vec<String>,
}

/// `preserveAspectRatio`: how something goes into a box of another shape.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fit {
    /// Where it is when there is room left, from 0 to 1; stretched if none.
    pub align: Option<(f32, f32)>,
    /// It covers the box, and is cut off, instead of leaving room.
    pub slice: bool,
}

impl Default for Fit {
    fn default() -> Self {
        Self { align: Some((0.5, 0.5)), slice: false }
    }
}

impl Fit {
    /// Reads the value of the attribute.
    pub fn parse(text: &str) -> Self {
        let mut words = text.split_ascii_whitespace().filter(|w| *w != "defer");
        let align = words.next().unwrap_or("");
        let slice = words.next() == Some("slice");
        if align == "none" {
            return Self { align: None, slice: false };
        }
        let part = |min: &str, max: &str| if align.contains(min) { 0.0 } else if align.contains(max) { 1.0 } else { 0.5 };
        Self { align: Some((part("xMin", "xMax"), part("YMin", "YMax"))), slice }
    }

    /// What brings `from` into `to`; both are x, y, width and height.
    pub fn transform(&self, from: [f32; 4], to: [f32; 4]) -> Transform {
        let (mut sx, mut sy) = (to[2] / from[2].max(1e-6), to[3] / from[3].max(1e-6));
        let (mut x, mut y) = (0.0, 0.0);
        if let Some(align) = self.align {
            let scale = if self.slice { sx.max(sy) } else { sx.min(sy) };
            (sx, sy) = (scale, scale);
            x = (to[2] - from[2] * scale) * align.0;
            y = (to[3] - from[3] * scale) * align.1;
        }
        Transform::scale(sx, sy).then(&Transform::translate(to[0] + x - from[0] * sx, to[1] + y - from[1] * sy))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Node {
    Group(Box<Group>),
    Shape(Shape),
    Text(Vec<Run>),
    Image { url: String, place: [f32; 4], fit: Fit },
}

/// Nodes with something that is done to them together.
#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    pub transform: Transform,
    pub opacity: f32,
    /// Only what is within all of these is seen.
    pub clips: Vec<Clip>,
    pub mask: Option<Mask>,
    pub nodes: Vec<Node>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Clip {
    /// What is within any of these. Nothing is, if there are none.
    pub shapes: Vec<(Path, Transform, bool)>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Mask {
    pub region: [f32; 4],
    pub transform: Transform,
    /// How bright it is counts, and not only how opaque.
    pub luminance: bool,
    pub nodes: Vec<Node>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Shape {
    pub path: Path,
    pub even_odd: bool,
    pub fill: Option<Fill>,
    pub stroke: Option<Stroke>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Fill {
    pub paint: FillPaint,
    pub opacity: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum FillPaint {
    Color(Color),
    Gradient(Gradient),
    Pattern(Box<Pattern>),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Gradient {
    pub line: Line,
    pub transform: Transform,
    pub spread: Spread,
    /// From 0 to 1, in order; there are at least two.
    pub stops: Vec<(f32, Color)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line {
    Linear { from: (f32, f32), to: (f32, f32) },
    Radial { center: (f32, f32), radius: f32, focus: (f32, f32) },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spread {
    Pad,
    Reflect,
    Repeat,
}

/// A tile that is repeated.
#[derive(Clone, PartialEq, Debug)]
pub struct Pattern {
    pub tile: [f32; 4],
    pub transform: Transform,
    /// Of what is on the tile.
    pub content: Transform,
    pub nodes: Vec<Node>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Stroke {
    pub fill: Fill,
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f32,
    pub dashes: Vec<f32>,
    pub dash_offset: f32,
    /// The width is in pixels of the screen, whatever the scale.
    pub fixed: bool,
}

/// A piece of text in one style.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    pub text: String,
    /// Where it begins; right after the one before, if not given.
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub shift: (f32, f32),
    /// Decides for all runs up to the next with a place of its own.
    pub anchor: TextAnchor,
    pub baseline: dust_css::Baseline,
    pub families: Vec<String>,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub letter_spacing: f32,
    pub fill: Fill,
}

impl Scene {
    /// Reads an SVG file. Such a file can't load anything; only images inside of it are kept.
    pub fn parse(text: &str) -> Option<Self> {
        let doc = dust_html::parse(&plain(text));
        let svg = doc.find("svg")?;
        let css: Vec<String> = doc.descendants(svg).filter(|&n| doc.name(n) == "style").map(|n| style_text(&doc.text_content(n))).collect();
        let resolve = |url: &str| if url.starts_with('#') || url.starts_with("data:") { url.to_string() } else { String::new() };
        let sheets: Vec<_> = css.iter().map(|css| parse_stylesheet(css, &resolve)).collect();
        let styles = Cascade::new(&sheets.iter().collect::<Vec<_>>(), Environment::default()).with_addresses(&resolve).compute(&doc, &[]);
        Reader::new(&doc, &styles, &resolve).scene(svg, None)
    }

    /// What brings the drawing into a box at the origin.
    pub fn placed(&self, (width, height): (f32, f32)) -> Transform {
        let placed = match self.view_box {
            Some(view) => self.fit.transform(view, [0.0, 0.0, width, height]),
            None => Transform::scale(width / self.size.0.max(1e-6), height / self.size.1.max(1e-6)),
        };
        if self.turn == Transform::NONE {
            return placed;
        }
        let (x, y) = (width / 2.0, height / 2.0);
        placed.then(&Transform::translate(-x, -y)).then(&self.turn).then(&Transform::translate(x, y))
    }
}

/// Style sheets in XML may be wrapped so that they need no escapes.
pub fn style_text(css: &str) -> String {
    css.replace("<![CDATA[", "").replace("]]>", "")
}

/// Whether a file looks like SVG.
pub fn is_svg(bytes: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
    let start = start.trim_start_matches(['\u{feff}', '\u{fffd}', ' ', '\r', '\n', '\t']);
    start.starts_with("<svg") || (start.starts_with("<?xml") || start.starts_with("<!")) && start.contains("<svg")
}

/// Leaves out what is before `<svg`; a document type can have parts that HTML does not know.
fn plain(text: &str) -> String {
    let at = text.find("<svg").unwrap_or(0);
    // Entities that the file defines itself, as some programs write.
    let mut out = text[at..].to_string();
    for part in text[..at].split("<!ENTITY").skip(1).take(50) {
        let mut words = part.trim_start().splitn(2, char::is_whitespace);
        let (Some(name), Some(rest)) = (words.next(), words.next()) else { continue };
        let value = rest.trim_start().split(['"', '\'']).nth(1).unwrap_or("");
        // One entity in another could grow without end.
        if !value.contains('&') && value.len() < 200 && !name.is_empty() {
            out = out.replace(&format!("&{name};"), value);
        }
    }
    out
}
