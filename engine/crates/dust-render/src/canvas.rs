//! What scripts draw on: `<canvas>`.
//!
//! Most things go straight onto the picture by Direct2D. It can only put things on top of each
//! other, though. For shadows and the other ways of mixing, a thing is drawn by itself first,
//! and then mixed in pixel by pixel.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use dust_css::Color;
use dust_layout::{Font, TextMeasure};
use dust_svg::{Fill, FillPaint, Gradient, Line, Path, Segment, Spread, Stroke, Transform};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, IUnknown, Interface, Ref, Result, implement};
use windows_numerics::Matrix3x2;

use crate::image::Image;
use crate::surface::point;
use crate::text::DirectWrite;
use crate::vector::{Artist, Canvas, EVERYWHERE, matrix, upload};

/// How something is mixed with what is there already.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mix {
    SourceOver, SourceIn, SourceOut, SourceAtop, DestinationOver, DestinationIn, DestinationOut, DestinationAtop, Lighter, Copy, Xor,
    Multiply, Screen, Overlay, Darken, Lighten, ColorDodge, ColorBurn, HardLight, SoftLight, Difference, Exclusion,
    Hue, Saturation, Color, Luminosity,
}

impl Mix {
    pub const ALL: [(&'static str, Mix); 26] = [
        ("source-over", Mix::SourceOver), ("source-in", Mix::SourceIn), ("source-out", Mix::SourceOut), ("source-atop", Mix::SourceAtop),
        ("destination-over", Mix::DestinationOver), ("destination-in", Mix::DestinationIn), ("destination-out", Mix::DestinationOut), ("destination-atop", Mix::DestinationAtop),
        ("lighter", Mix::Lighter), ("copy", Mix::Copy), ("xor", Mix::Xor), ("multiply", Mix::Multiply), ("screen", Mix::Screen), ("overlay", Mix::Overlay),
        ("darken", Mix::Darken), ("lighten", Mix::Lighten), ("color-dodge", Mix::ColorDodge), ("color-burn", Mix::ColorBurn), ("hard-light", Mix::HardLight),
        ("soft-light", Mix::SoftLight), ("difference", Mix::Difference), ("exclusion", Mix::Exclusion), ("hue", Mix::Hue), ("saturation", Mix::Saturation),
        ("color", Mix::Color), ("luminosity", Mix::Luminosity),
    ];

    /// Whether it changes the picture also where nothing is drawn.
    fn is_everywhere(self) -> bool {
        matches!(self, Mix::SourceIn | Mix::SourceOut | Mix::DestinationIn | Mix::DestinationAtop | Mix::Copy)
    }

    /// Both have their alpha multiplied in, and go from 0 to 1. The last part is the alpha.
    fn pixel(self, s: [f32; 4], d: [f32; 4]) -> [f32; 4] {
        let (a, b) = (s[3], d[3]);
        let both = |x: f32, y: f32| [0, 1, 2, 3].map(|i| (s[i] * x + d[i] * y).min(1.0));
        let plain = |c: [f32; 4]| if c[3] > 0.0 { [c[0] / c[3], c[1] / c[3], c[2] / c[3]] } else { [0.0; 3] };
        let mixed = |c: [f32; 3]| {
            let part = |i: usize| (s[i] * (1.0 - b) + d[i] * (1.0 - a) + a * b * c[i]).clamp(0.0, 1.0);
            [part(0), part(1), part(2), a + b - a * b]
        };
        let each = |f: &dyn Fn(f32, f32) -> f32| {
            let (s, d) = (plain(s), plain(d));
            mixed([0, 1, 2].map(|i| f(s[i], d[i])))
        };
        match self {
            Mix::SourceOver => both(1.0, 1.0 - a),
            Mix::SourceIn => both(b, 0.0),
            Mix::SourceOut => both(1.0 - b, 0.0),
            Mix::SourceAtop => both(b, 1.0 - a),
            Mix::DestinationOver => both(1.0 - b, 1.0),
            Mix::DestinationIn => both(0.0, a),
            Mix::DestinationOut => both(0.0, 1.0 - a),
            Mix::DestinationAtop => both(1.0 - b, a),
            Mix::Lighter => both(1.0, 1.0),
            Mix::Copy => s,
            Mix::Xor => both(1.0 - b, 1.0 - a),
            Mix::Multiply => each(&|s, d| s * d),
            Mix::Screen => each(&screen),
            Mix::Overlay => each(&|s, d| hard_light(d, s)),
            Mix::Darken => each(&f32::min),
            Mix::Lighten => each(&f32::max),
            Mix::ColorDodge => each(&|s, d| if d <= 0.0 { 0.0 } else if s >= 1.0 { 1.0 } else { (d / (1.0 - s)).min(1.0) }),
            Mix::ColorBurn => each(&|s, d| if d >= 1.0 { 1.0 } else if s <= 0.0 { 0.0 } else { 1.0 - ((1.0 - d) / s).min(1.0) }),
            Mix::HardLight => each(&hard_light),
            Mix::SoftLight => each(&|s, d| {
                if s <= 0.5 {
                    d - (1.0 - 2.0 * s) * d * (1.0 - d)
                } else {
                    let more = if d <= 0.25 { ((16.0 * d - 12.0) * d + 4.0) * d } else { d.sqrt() };
                    d + (2.0 * s - 1.0) * (more - d)
                }
            }),
            Mix::Difference => each(&|s, d| (s - d).abs()),
            Mix::Exclusion => each(&|s, d| s + d - 2.0 * s * d),
            // The parts are blue, green and red here.
            Mix::Hue => { let (s, d) = (plain(s), plain(d)); mixed(with_light(with_spread(s, spread(d)), light(d))) }
            Mix::Saturation => { let (s, d) = (plain(s), plain(d)); mixed(with_light(with_spread(d, spread(s)), light(d))) }
            Mix::Color => { let (s, d) = (plain(s), plain(d)); mixed(with_light(s, light(d))) }
            Mix::Luminosity => { let (s, d) = (plain(s), plain(d)); mixed(with_light(d, light(s))) }
        }
    }
}

fn screen(s: f32, d: f32) -> f32 {
    s + d - s * d
}

fn hard_light(s: f32, d: f32) -> f32 {
    if s <= 0.5 { 2.0 * s * d } else { screen(2.0 * s - 1.0, d) }
}

fn light([b, g, r]: [f32; 3]) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

fn spread(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn with_spread(c: [f32; 3], to: f32) -> [f32; 3] {
    let least = c[0].min(c[1]).min(c[2]);
    let have = spread(c);
    c.map(|v| if have > 0.0 { (v - least) * to / have } else { 0.0 })
}

fn with_light(c: [f32; 3], to: f32) -> [f32; 3] {
    let more = to - light(c);
    let c = c.map(|v| v + more);
    let (l, least, most) = (light(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let c = if least < 0.0 { c.map(|v| l + (v - l) * l / (l - least)) } else { c };
    if most > 1.0 { c.map(|v| l + (v - l) * (1.0 - l) / (most - l)) } else { c }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CanvasShadow {
    pub color: Color,
    pub blur: f32,
    /// In pixels of the canvas, whatever the transform is.
    pub shift: (f32, f32),
}

/// What all drawing depends on.
#[derive(Clone, PartialEq, Debug)]
pub struct How {
    pub by: Transform,
    pub alpha: f32,
    pub mix: Mix,
    pub shadow: Option<CanvasShadow>,
    /// The number that [`Easel::clip`] gave, or 0.
    pub clip: usize,
    /// Whether pictures become smooth when they are made larger, or show their pixels.
    pub smooth: bool,
}

/// What something is painted with.
#[derive(Clone)]
pub enum Ink {
    Plain(FillPaint),
    /// Around a point, beginning at an angle.
    Conic { angle: f32, center: (f32, f32), stops: Vec<(f32, Color)> },
    /// Repeated to the right, and downwards.
    Tiles { image: Rc<Image>, across: bool, down: bool, by: Transform },
}

pub enum Thing<'a> {
    Fill { path: &'a Path, even_odd: bool, ink: &'a Ink },
    /// The paint of the stroke itself does not count.
    Stroke { path: &'a Path, ink: &'a Ink, stroke: &'a Stroke },
    /// From the left end of its baseline on, and that much narrower or wider.
    Text { text: &'a str, font: &'a Font, at: (f32, f32), stretch: f32, ink: &'a Ink, stroke: Option<&'a Stroke> },
    /// A part of a picture; both are x, y, width and height.
    Picture { image: &'a Rc<Image>, from: [f32; 4], to: [f32; 4] },
}

/// How large a text is, from the left end of its baseline.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Measured {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    /// What is really covered: left, top, right and bottom.
    pub ink: [f32; 4],
}

/// The gradient between two circles.
pub fn between_circles(a: (f32, f32), ra: f32, b: (f32, f32), rb: f32, stops: &[(f32, Color)]) -> Option<Gradient> {
    if ra > rb {
        let turned: Vec<_> = stops.iter().rev().map(|(at, c)| (1.0 - at, *c)).collect();
        return between_circles(b, rb, a, ra, &turned);
    }
    if stops.len() < 2 || rb <= 0.0 || a == b && ra == rb {
        return None;
    }
    // Where the smaller circles would end up if they went on shrinking.
    let grow = ra / (rb - ra).max(1e-6);
    let mut focus = (a.0 - (b.0 - a.0) * grow, a.1 - (b.1 - a.1) * grow);
    let away = ((focus.0 - b.0).powi(2) + (focus.1 - b.1).powi(2)).sqrt();
    if away > rb * 0.999 {
        let back = rb * 0.999 / away;
        focus = (b.0 + (focus.0 - b.0) * back, b.1 + (focus.1 - b.1) * back);
    }
    let stops = stops.iter().map(|(at, c)| ((ra + at * (rb - ra)) / rb, *c)).collect();
    Some(Gradient { line: Line::Radial { center: b, radius: rb, focus }, transform: Transform::NONE, spread: Spread::Pad, stops })
}

/// This many pictures are kept ready for being drawn again.
const KEPT: usize = 48;

/// The picture of a canvas.
pub struct Easel {
    factory: ID2D1Factory,
    canvas: Canvas,
    /// Each within the ones it was made from; the first is number 1.
    clips: RefCell<Vec<ID2D1Geometry>>,
    shown: RefCell<Option<Rc<Image>>>,
    bitmaps: RefCell<HashMap<*const Image, (Rc<Image>, ID2D1Bitmap, u64)>>,
    clock: Cell<u64>,
}

impl Easel {
    /// Transparent at first.
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let canvas = Canvas::new(&factory, (width, height), None)?;
        Ok(Self { factory, canvas, clips: RefCell::default(), shown: RefCell::default(), bitmaps: RefCell::default(), clock: Cell::new(0) })
    }

    pub fn size(&self) -> (u32, u32) {
        self.canvas.size
    }

    /// How it looks now.
    pub fn picture(&self) -> Result<Rc<Image>> {
        if let Some(known) = &*self.shown.borrow() {
            return Ok(known.clone());
        }
        let (width, height) = self.size();
        let pixels = self.canvas.pixels(|all| all.to_vec())?;
        let image = Rc::new(Image { width, height, pixels });
        *self.shown.borrow_mut() = Some(image.clone());
        Ok(image)
    }

    fn changed(&self) {
        self.shown.take();
    }

    /// Everything outside of `path`, and of the clip with the number `within`, can't be drawn on
    /// when the new number is used. Later numbers than `within` are gone.
    pub fn clip(&self, path: &Path, even_odd: bool, within: usize) -> Result<usize> {
        let artist = self.artist(None);
        let shape = artist.geometry(path, even_odd)?;
        let mut clips = self.clips.borrow_mut();
        clips.truncate(within);
        let shape = match clips.last() {
            Some(before) => unsafe {
                let joined = self.factory.CreatePathGeometry()?;
                let sink = joined.Open()?;
                before.CombineWithGeometry(&shape, D2D1_COMBINE_MODE_INTERSECT, None, 0.05, &sink)?;
                sink.Close()?;
                joined.cast()?
            },
            None => shape,
        };
        clips.push(shape);
        Ok(clips.len())
    }

    /// `path` is as large as it is seen, and `at` a pixel. With a stroke, whether it is on that.
    pub fn is_inside(&self, path: &Path, even_odd: bool, stroke: Option<(&Stroke, &Transform)>, at: (f32, f32)) -> bool {
        let artist = self.artist(None);
        let test = || unsafe {
            match stroke {
                Some((stroke, by)) => {
                    let Some(back) = by.inverse() else { return Ok(BOOL(0)) };
                    let style = artist.stroke_style(stroke)?;
                    artist.geometry(&moved(path, &back), false)?.StrokeContainsPoint(point(at.0, at.1), stroke.width, &style, Some(&matrix(by)), 0.1)
                }
                None => artist.geometry(path, even_odd)?.FillContainsPoint(point(at.0, at.1), None, 0.1),
            }
        };
        test().is_ok_and(|yes: BOOL| yes.as_bool())
    }

    fn artist<'a>(&'a self, text: Option<&'a DirectWrite>) -> Artist<'a> {
        Artist { factory: &self.factory, text, image: &|_| None, depth: 0 }
    }

    /// Makes a rectangle transparent again.
    pub fn erase(&self, [x, y, width, height]: [f32; 4], how: &How) -> Result<()> {
        let by = &how.by;
        if how.clip == 0 && by.b == 0.0 && by.c == 0.0 {
            let (a, b) = (by.apply((x, y)), by.apply((x + width, y + height)));
            let rect = D2D_RECT_F { left: a.0.min(b.0), top: a.1.min(b.1), right: a.0.max(b.0), bottom: a.1.max(b.1) };
            self.changed();
            unsafe {
                let target = &self.canvas.target;
                target.SetTransform(&Matrix3x2::identity());
                target.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                target.Clear(None);
                target.PopAxisAlignedClip();
            }
            return Ok(());
        }
        let ink = Ink::Plain(FillPaint::Color(Color::rgba(0, 0, 0, 255)));
        let how = How { alpha: 1.0, mix: Mix::DestinationOut, shadow: None, ..how.clone() };
        self.draw(None, &how, &Thing::Fill { path: &moved(&Path::rect(x, y, width, height, 0.0, 0.0), by), even_odd: false, ink: &ink })
    }

    /// Draws something. Paths are as large as they are seen: whoever makes them has applied the
    /// transform already. Everything else has yet to be transformed.
    pub fn draw(&self, text: Option<&DirectWrite>, how: &How, thing: &Thing) -> Result<()> {
        self.changed();
        let lighter = if how.mix == Mix::Lighter { self.canvas.target.cast::<ID2D1DeviceContext>().ok() } else { None };
        if how.shadow.is_none() && (how.mix == Mix::SourceOver || lighter.is_some()) {
            let clip = self.push_clip(&self.canvas, how.clip);
            unsafe {
                lighter.iter().for_each(|l| l.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD));
                let result = self.thing(&self.canvas, text, how, thing);
                lighter.iter().for_each(|l| l.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER));
                if clip {
                    self.canvas.target.PopLayer();
                }
                return result;
            }
        }
        let alone = Canvas::new(&self.factory, self.size(), None)?;
        self.thing(&alone, text, how, thing)?;
        let alone = alone.finish()?;
        let within = if how.clip > 0 {
            let white = Canvas::new(&self.factory, self.size(), None)?;
            let clip = self.push_clip(&white, how.clip);
            unsafe {
                white.target.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
                if clip {
                    white.target.PopLayer();
                }
            }
            Some(white.finish()?)
        } else {
            None
        };
        let shadow = how.shadow.map(|s| shadow_of(&alone, &s));
        self.canvas.pixels(|all| {
            for layer in shadow.iter().chain([&alone]) {
                mix_in(all, layer, within.as_ref(), how.mix);
            }
        })
    }

    fn push_clip(&self, canvas: &Canvas, number: usize) -> bool {
        let clips = self.clips.borrow();
        let Some(shape) = number.checked_sub(1).and_then(|i| clips.get(i)) else { return false };
        let mut parameters = D2D1_LAYER_PARAMETERS {
            contentBounds: EVERYWHERE,
            geometricMask: ManuallyDrop::new(Some(shape.clone())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        unsafe {
            canvas.target.SetTransform(&Matrix3x2::identity());
            canvas.target.PushLayer(&parameters, None);
            ManuallyDrop::drop(&mut parameters.geometricMask);
        }
        true
    }

    fn thing(&self, canvas: &Canvas, text: Option<&DirectWrite>, how: &How, thing: &Thing) -> Result<()> {
        let artist = self.artist(text);
        let target = &canvas.target;
        // Paint is transformed along with what is drawn, and so is the pen.
        let back = || how.by.inverse();
        match thing {
            Thing::Fill { path, even_odd, ink } => {
                let Some(back) = back() else { return Ok(()) };
                let brush = self.brush(&artist, canvas, ink, how)?;
                let shape = artist.geometry(&moved(path, &back), *even_odd)?;
                unsafe {
                    target.SetTransform(&matrix(&how.by));
                    target.FillGeometry(&shape, &brush, None);
                }
            }
            Thing::Stroke { path, ink, stroke } => {
                let Some(back) = back() else { return Ok(()) };
                let brush = self.brush(&artist, canvas, ink, how)?;
                let (shape, style) = (artist.geometry(&moved(path, &back), false)?, artist.stroke_style(stroke)?);
                unsafe {
                    target.SetTransform(&matrix(&how.by));
                    target.DrawGeometry(&shape, &brush, stroke.width, &style);
                }
            }
            Thing::Text { text: words, font, at, stretch, ink, stroke } => {
                let Some(text) = text.filter(|_| !words.is_empty() && font.size > 0.0) else { return Ok(()) };
                let layout = text.layout(words, font)?;
                let ascent = text.metrics(font).ascent;
                if *stretch == 1.0 && stroke.is_none() {
                    let brush = self.brush(&artist, canvas, ink, how)?;
                    unsafe {
                        target.SetTransform(&matrix(&how.by));
                        target.DrawTextLayout(point(at.0, at.1 - ascent), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                    }
                    return Ok(());
                }
                let shape = self.outline(&layout, &Transform::scale(*stretch, 1.0).then(&Transform::translate(at.0, at.1 - ascent)))?;
                let brush = self.brush(&artist, canvas, ink, how)?;
                unsafe {
                    target.SetTransform(&matrix(&how.by));
                    match stroke {
                        Some(stroke) => target.DrawGeometry(&shape, &brush, stroke.width, &artist.stroke_style(stroke)?),
                        None => target.FillGeometry(&shape, &brush, None),
                    }
                }
            }
            Thing::Picture { image, from, to } => {
                let bitmap = self.bitmap(canvas, image)?;
                let rect = |[x, y, w, h]: [f32; 4]| D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
                let way = if how.smooth { D2D1_BITMAP_INTERPOLATION_MODE_LINEAR } else { D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR };
                unsafe {
                    target.SetTransform(&matrix(&how.by));
                    target.DrawBitmap(&bitmap, Some(&rect(*to)), how.alpha, way, Some(&rect(*from)));
                }
            }
        }
        Ok(())
    }

    /// Bitmaps belong to one target, so only the usual one has them kept.
    fn bitmap(&self, canvas: &Canvas, image: &Rc<Image>) -> Result<ID2D1Bitmap> {
        if !std::ptr::eq(canvas, &self.canvas) {
            return upload(&canvas.target, image);
        }
        let now = self.clock.get() + 1;
        self.clock.set(now);
        let mut kept = self.bitmaps.borrow_mut();
        if let Some((_, bitmap, used)) = kept.get_mut(&Rc::as_ptr(image)) {
            *used = now;
            return Ok(bitmap.clone());
        }
        // What nobody else has any more will not come again.
        kept.retain(|_, (image, _, _)| Rc::strong_count(image) > 1);
        if kept.len() >= KEPT
            && let Some(oldest) = kept.iter().min_by_key(|(_, k)| k.2).map(|(k, _)| *k)
        {
            kept.remove(&oldest);
        }
        let bitmap = upload(&canvas.target, image)?;
        kept.insert(Rc::as_ptr(image), (image.clone(), bitmap.clone(), now));
        Ok(bitmap)
    }

    fn brush(&self, artist: &Artist, canvas: &Canvas, ink: &Ink, how: &How) -> Result<ID2D1Brush> {
        let tiles = |image: &Image, across: bool, down: bool, by: &Transform| {
            let way = |repeats: bool| if repeats { D2D1_EXTEND_MODE_WRAP } else { D2D1_EXTEND_MODE_CLAMP };
            let extend = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: way(across),
                extendModeY: way(down),
                interpolationMode: if how.smooth { D2D1_BITMAP_INTERPOLATION_MODE_LINEAR } else { D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR },
            };
            let place = D2D1_BRUSH_PROPERTIES { opacity: how.alpha, transform: matrix(by) };
            unsafe { canvas.target.CreateBitmapBrush(&upload(&canvas.target, image)?, Some(&extend), Some(&place))?.cast() }
        };
        match ink {
            Ink::Plain(paint) => artist.brush(canvas, &Fill { paint: paint.clone(), opacity: how.alpha }, &how.by),
            Ink::Tiles { image, across: true, down: true, by } => tiles(image, true, true, by),
            Ink::Tiles { image, across, down, by } => {
                // What is at the edge goes on forever, so nothing is put there.
                let (x, y) = (!across as u32, !down as u32);
                tiles(&framed(image, x, y), *across, *down, &Transform::translate(-(x as f32), -(y as f32)).then(by))
            }
            Ink::Conic { angle, center, stops } => {
                let Some(back) = how.by.inverse() else { return Err(E_INVALIDARG.into()) };
                let (width, height) = canvas.size;
                let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
                for y in 0..height {
                    for x in 0..width {
                        let (px, py) = back.apply((x as f32 + 0.5, y as f32 + 0.5));
                        let turn = ((py - center.1).atan2(px - center.0) - angle) / std::f32::consts::TAU;
                        pixels.extend(color_at(stops, turn.rem_euclid(1.0)));
                    }
                }
                tiles(&Image { width, height, pixels }, false, false, &back)
            }
        }
    }

    /// The outlines of all letters of a text.
    fn outline(&self, layout: &IDWriteTextLayout, by: &Transform) -> Result<ID2D1Geometry> {
        let parts = Rc::new(RefCell::new(Vec::new()));
        let pen: IDWriteTextRenderer = Outliner { factory: self.factory.clone(), parts: parts.clone() }.into();
        unsafe {
            layout.Draw(None, &pen, 0.0, 0.0)?;
            let all: Vec<Option<ID2D1Geometry>> = parts.take().into_iter().map(Some).collect();
            let group = self.factory.CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &all)?;
            self.factory.CreateTransformedGeometry(&group, &matrix(by))?.cast()
        }
    }

    /// Pixels as scripts want them: red, green, blue and alpha, which is not multiplied in. Those
    /// outside are transparent.
    pub fn read(&self, (x, y): (i32, i32), (width, height): (u32, u32)) -> Result<Vec<u8>> {
        let mut out = vec![0u8; width as usize * height as usize * 4];
        let own = self.size();
        self.canvas.pixels(|all| {
            overlap((x, y), (width, height), own, |mine, theirs, count| {
                for (from, to) in all[theirs..theirs + count].chunks_exact(4).zip(out[mine..mine + count].chunks_exact_mut(4)) {
                    let a = from[3] as u32;
                    if a > 0 {
                        let part = |v: u8| ((v as u32 * 255 + a / 2) / a).min(255) as u8;
                        to.copy_from_slice(&[part(from[2]), part(from[1]), part(from[0]), from[3]]);
                    }
                }
            });
        })?;
        Ok(out)
    }

    /// Puts such pixels there as they are. `part` is x, y, width and height of what counts of them.
    pub fn write(&self, pixels: &[u8], size: (u32, u32), at: (i32, i32), part: [i32; 4]) -> Result<()> {
        self.changed();
        let own = self.size();
        let left = part[0].clamp(0, size.0 as i32) as usize * 4;
        let right = part[0].saturating_add(part[2]).clamp(0, size.0 as i32) as usize * 4;
        self.canvas.pixels(|all| {
            overlap(at, size, own, |theirs, mine, count| {
                let row = theirs / (size.0 as usize * 4);
                let start = row * size.0 as usize * 4;
                if (row as i32) < part[1] || row as i32 >= part[1].saturating_add(part[3]) {
                    return;
                }
                let (from, to) = (theirs.max(start + left), (theirs + count).min(start + right));
                if from >= to || to > pixels.len() {
                    return;
                }
                let mine = mine + from - theirs;
                for (from, to) in pixels[from..to].chunks_exact(4).zip(all[mine..mine + to - from].chunks_exact_mut(4)) {
                    let a = from[3] as u32;
                    let part = |v: u8| ((v as u32 * a + 127) / 255) as u8;
                    to.copy_from_slice(&[part(from[2]), part(from[1]), part(from[0]), from[3]]);
                }
            });
        })
    }
}

/// Calls something for each row that a rectangle shares with a picture: where it begins in the
/// rectangle, where in the picture, and how long it is, all in bytes.
fn overlap((x, y): (i32, i32), (width, height): (u32, u32), own: (u32, u32), mut row: impl FnMut(usize, usize, usize)) {
    let (x, y) = (x as i64, y as i64);
    let (left, right) = (x.max(0), (x + width as i64).min(own.0 as i64));
    let (top, bottom) = (y.max(0), (y + height as i64).min(own.1 as i64));
    if left >= right {
        return;
    }
    for at in top..bottom {
        let theirs = ((at - y) * width as i64 + left - x) * 4;
        row(theirs as usize, (at * own.0 as i64 + left) as usize * 4, (right - left) as usize * 4);
    }
}

pub fn moved(path: &Path, by: &Transform) -> Path {
    if *by == Transform::NONE {
        return path.clone();
    }
    let segments = path.segments.iter().map(|s| match *s {
        Segment::Move(p) => Segment::Move(by.apply(p)),
        Segment::Line(p) => Segment::Line(by.apply(p)),
        Segment::Curve(a, b, c) => Segment::Curve(by.apply(a), by.apply(b), by.apply(c)),
        Segment::Close => Segment::Close,
    });
    Path { segments: segments.collect() }
}

/// With so many transparent pixels on each side.
fn framed(image: &Image, x: u32, y: u32) -> Image {
    let (width, height) = (image.width + 2 * x, image.height + 2 * y);
    let mut pixels = vec![0; width as usize * height as usize * 4];
    let long = image.width as usize * 4;
    for (i, row) in image.pixels.chunks_exact(long.max(1)).enumerate() {
        let at = ((i + y as usize) * width as usize + x as usize) * 4;
        pixels[at..at + long].copy_from_slice(row);
    }
    Image { width, height, pixels }
}

/// As a pixel.
fn color_at(stops: &[(f32, Color)], at: f32) -> [u8; 4] {
    let next = stops.iter().position(|s| s.0 > at);
    let (before, after) = match next {
        Some(0) => (stops[0], stops[0]),
        Some(i) => (stops[i - 1], stops[i]),
        None => stops.last().map_or(((0.0, Color::rgba(0, 0, 0, 0)), (0.0, Color::rgba(0, 0, 0, 0))), |s| (*s, *s)),
    };
    let t = if after.0 > before.0 { (at - before.0) / (after.0 - before.0) } else { 0.0 };
    let part = |a: u8, b: u8| a as f32 + (b as f32 - a as f32) * t;
    let a = part(before.1.a, after.1.a);
    let whole = |v: f32| (v * a / 255.0).round() as u8;
    [whole(part(before.1.b, after.1.b)), whole(part(before.1.g, after.1.g)), whole(part(before.1.r, after.1.r)), a.round() as u8]
}

/// Puts one picture onto another of the same size.
fn mix_in(all: &mut [u8], layer: &Image, within: Option<&Image>, mix: Mix) {
    let everywhere = mix.is_everywhere();
    for (i, (to, from)) in all.chunks_exact_mut(4).zip(layer.pixels.chunks_exact(4)).enumerate() {
        let share = within.map_or(255, |w| w.pixels[i * 4 + 3]);
        if share == 0 || from[3] == 0 && !everywhere {
            continue;
        }
        let unit = |p: &[u8]| [p[0], p[1], p[2], p[3]].map(|v| v as f32 / 255.0);
        let old = unit(to);
        let new = mix.pixel(unit(from), old);
        let share = share as f32 / 255.0;
        for (to, (old, new)) in to.iter_mut().zip(old.into_iter().zip(new)) {
            *to = ((old + (new - old) * share) * 255.0).round() as u8;
        }
    }
}

/// The shadow that a picture throws.
fn shadow_of(image: &Image, shadow: &CanvasShadow) -> Image {
    let (width, height) = (image.width as usize, image.height as usize);
    let (dx, dy) = (shadow.shift.0.round() as i64, shadow.shift.1.round() as i64);
    let reach = (shadow.blur * 1.5).ceil() as i64 + 1;
    // Room around it, for what is thrown in from outside of the picture is not known anyway.
    let mut alpha = vec![0f32; width * height];
    for y in 0..height {
        let from = y as i64 - dy;
        if from < 0 || from >= height as i64 {
            continue;
        }
        for x in 0..width {
            let at = x as i64 - dx;
            if at >= 0 && at < width as i64 {
                alpha[y * width + x] = image.pixels[(from as usize * width + at as usize) * 4 + 3] as f32;
            }
        }
    }
    if shadow.blur > 0.0 {
        // Three times the average of what is around is very nearly a real blur.
        let sigma = shadow.blur / 2.0;
        let size = ((sigma * sigma * 4.0 + 1.0).sqrt() as usize).clamp(1, reach.max(1) as usize * 2) | 1;
        for _ in 0..3 {
            alpha.chunks_exact_mut(width.max(1)).for_each(|row| average(row, size));
            let mut column = vec![0.0; height];
            for x in 0..width {
                (0..height).for_each(|y| column[y] = alpha[y * width + x]);
                average(&mut column, size);
                (0..height).for_each(|y| alpha[y * width + x] = column[y]);
            }
        }
    }
    let c = shadow.color;
    let share = c.a as f32 / 255.0;
    let pixels = alpha.iter().flat_map(|a| {
        let a = a * share;
        let part = |v: u8| (v as f32 * a / 255.0).round() as u8;
        [part(c.b), part(c.g), part(c.r), a.round() as u8]
    });
    Image { width: image.width, height: image.height, pixels: pixels.collect() }
}

fn average(line: &mut [f32], size: usize) {
    let half = size / 2;
    let old = line.to_vec();
    let mut sum: f64 = old.iter().take(half).map(|v| *v as f64).sum();
    for i in 0..line.len() {
        sum += old.get(i + half).map_or(0.0, |v| *v as f64);
        line[i] = (sum / size as f64) as f32;
        if i >= half {
            sum -= old[i - half] as f64;
        }
    }
}

impl DirectWrite {
    pub fn measure(&self, text: &str, font: &Font) -> Measured {
        let metrics = self.metrics(font);
        let mut out = Measured { width: self.width(text, font), ascent: metrics.ascent, descent: metrics.descent, ink: [0.0; 4] };
        if !text.is_empty() && font.size > 0.0 {
            let ink = || unsafe {
                let layout = self.layout(text, font)?;
                let over = layout.GetOverhangMetrics()?;
                Ok::<_, windows::core::Error>([-over.left, -over.top - metrics.ascent, over.right + layout.GetMaxWidth(), over.bottom + layout.GetMaxHeight() - metrics.ascent])
            };
            out.ink = ink().unwrap_or_default();
        }
        out
    }
}

/// Takes the shapes of letters down instead of drawing them.
#[implement(IDWriteTextRenderer)]
struct Outliner {
    factory: ID2D1Factory,
    parts: Rc<RefCell<Vec<ID2D1Geometry>>>,
}

impl IDWritePixelSnapping_Impl for Outliner_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> Result<BOOL> {
        Ok(BOOL(1))
    }

    fn GetCurrentTransform(&self, _: *const core::ffi::c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        // SAFETY: DirectWrite gives a place for it.
        unsafe { *transform = DWRITE_MATRIX { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, dx: 0.0, dy: 0.0 } };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Outliner_Impl {
    fn DrawGlyphRun(&self, _: *const core::ffi::c_void, x: f32, y: f32, _: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, _: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Ref<IUnknown>) -> Result<()> {
        // SAFETY: the run and what it points to are there for as long as this call takes.
        unsafe {
            let run = &*run;
            let Some(face) = run.fontFace.as_ref() else { return Ok(()) };
            let shape = self.factory.CreatePathGeometry()?;
            let sink = shape.Open()?;
            let offsets = (!run.glyphOffsets.is_null()).then_some(run.glyphOffsets);
            let advances = (!run.glyphAdvances.is_null()).then_some(run.glyphAdvances);
            face.GetGlyphRunOutline(run.fontEmSize, run.glyphIndices, advances, offsets, run.glyphCount, run.isSideways.as_bool(), run.bidiLevel % 2 == 1, &sink)?;
            sink.Close()?;
            let place = Transform::translate(x, y);
            self.parts.borrow_mut().push(self.factory.CreateTransformedGeometry(&shape, &matrix(&place))?.cast()?);
        }
        Ok(())
    }

    fn DrawUnderline(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: Ref<IDWriteInlineObject>, _: BOOL, _: BOOL, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
}
