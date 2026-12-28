//! Turns drawings into pixels.
//!
//! Every drawing is made once for the size it is shown in, in memory, and is an image like all
//! others from then on. Scrolling past hundreds of icons costs no more than that many images.

use std::mem::ManuallyDrop;

use dust_css::{Baseline, LineCap, LineJoin, TextAnchor};
use dust_layout::{Font, TextMeasure};
use dust_svg::{Clip, Fill, FillPaint, Fit, Gradient, Group, Line, Mask, Node, Path, Pattern, Run, Scene, Segment, Shape, Spread, Stroke, Transform};
use windows::Win32::Foundation::E_UNEXPECTED;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Imaging::{GUID_WICPixelFormat32bppPBGRA, IWICBitmap, WICBitmapCacheOnLoad, WICBitmapLockRead, WICBitmapLockWrite};
use windows::core::{Interface, Result};
use windows_numerics::Matrix3x2;

use crate::image::{Graphic, Image, factory};
use crate::surface::{PIXELS, color, point};
use crate::text::DirectWrite;

pub(crate) const EVERYWHERE: D2D_RECT_F = D2D_RECT_F { left: -1e7, top: -1e7, right: 1e7, bottom: 1e7 };
/// Drawings in drawings in drawings.
const MAX_DEPTH: usize = 4;

/// Draws a scene into an image. `size` is in CSS pixels, and `pixels` that of the image.
pub fn rasterize(scene: &Scene, text: &DirectWrite, size: (f32, f32), pixels: (u32, u32), image: &dyn Fn(&str) -> Option<Graphic>) -> Result<Image> {
    let factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    Artist { factory: &factory, text: Some(text), image, depth: 0 }.draw(scene, size, pixels)
}

pub(crate) fn upload(target: &ID2D1RenderTarget, image: &Image) -> Result<ID2D1Bitmap> {
    let size = D2D_SIZE_U { width: image.width, height: image.height };
    let properties = D2D1_BITMAP_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0 };
    unsafe { target.CreateBitmap(size, Some(image.pixels.as_ptr() as _), image.width * 4, &properties) }
}

pub(crate) fn matrix(t: &Transform) -> Matrix3x2 {
    Matrix3x2 { M11: t.a, M12: t.b, M21: t.c, M22: t.d, M31: t.e, M32: t.f }
}

pub(crate) struct Artist<'a> {
    pub factory: &'a ID2D1Factory,
    /// Without it, there is no text.
    pub text: Option<&'a DirectWrite>,
    pub image: &'a dyn Fn(&str) -> Option<Graphic>,
    pub depth: usize,
}

/// A picture in memory that is being drawn on.
pub(crate) struct Canvas {
    pub target: ID2D1RenderTarget,
    bitmap: IWICBitmap,
    pub size: (u32, u32),
}

impl Canvas {
    pub fn new(factory2d: &ID2D1Factory, size: (u32, u32), background: Option<D2D1_COLOR_F>) -> Result<Self> {
        unsafe {
            let bitmap = factory()?.CreateBitmap(size.0, size.1, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let properties = D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: PIXELS, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let target = factory2d.CreateWicBitmapRenderTarget(&bitmap, &properties)?;
            target.BeginDraw();
            target.Clear(background.as_ref().map(|c| c as *const _));
            // Colored edges would be wrong on whatever is behind.
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self { target, bitmap, size })
        }
    }

    /// Does something with the pixels, between one thing drawn and the next.
    pub fn pixels<T>(&self, f: impl FnOnce(&mut [u8]) -> T) -> Result<T> {
        let (width, height) = self.size;
        unsafe {
            let ended = self.target.EndDraw(None, None);
            let result = || {
                ended?;
                let lock = self.bitmap.Lock(std::ptr::null(), (WICBitmapLockRead.0 | WICBitmapLockWrite.0) as u32)?;
                let (mut length, mut start) = (0, std::ptr::null_mut());
                let stride = lock.GetStride()?;
                lock.GetDataPointer(&mut length, &mut start)?;
                if stride != width * 4 || (length as u64) < stride as u64 * height as u64 || start.is_null() {
                    return Err(E_UNEXPECTED.into());
                }
                // SAFETY: Windows says that so many bytes are there, and nobody else has them
                // while they are locked.
                Ok(f(std::slice::from_raw_parts_mut(start, stride as usize * height as usize)))
            };
            let result = result();
            self.target.BeginDraw();
            result
        }
    }

    pub fn finish(self) -> Result<Image> {
        let (width, height) = self.size;
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        unsafe {
            self.target.EndDraw(None, None)?;
            self.bitmap.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
        }
        Ok(Image { width, height, pixels })
    }
}

impl Artist<'_> {
    pub fn draw(&self, scene: &Scene, size: (f32, f32), pixels: (u32, u32)) -> Result<Image> {
        let canvas = Canvas::new(self.factory, pixels, None)?;
        let by = scene.placed(size).then(&Transform::scale(pixels.0 as f32 / size.0.max(1e-6), pixels.1 as f32 / size.1.max(1e-6)));
        self.nodes(&canvas, &scene.nodes, &by);
        canvas.finish()
    }

    fn nodes(&self, canvas: &Canvas, nodes: &[Node], by: &Transform) {
        for node in nodes {
            // What can't be drawn is left out, and the rest is still there.
            let _ = match node {
                Node::Group(group) => self.group(canvas, group, by),
                Node::Shape(shape) => self.shape(canvas, shape, by),
                Node::Text(runs) => self.text(canvas, runs, by),
                Node::Image { url, place, fit } => self.picture(canvas, url, *place, *fit, by),
            };
        }
    }

    fn group(&self, canvas: &Canvas, group: &Group, by: &Transform) -> Result<()> {
        let by = group.transform.then(by);
        let mut layers = Vec::new();
        for clip in &group.clips {
            match self.clip(clip)? {
                Some(shape) => layers.push((Some(shape), 1.0, None)),
                None => return Ok(()),
            }
        }
        if group.opacity < 1.0 {
            layers.push((None, group.opacity, None));
        }
        if let Some(mask) = &group.mask {
            layers.push((None, 1.0, Some(self.mask(canvas, mask, &by)?)));
        }
        let count = layers.len();
        for (shape, opacity, brush) in layers {
            // A mask is as large as the picture, and already in place.
            let place = if brush.is_some() { Matrix3x2::identity() } else { matrix(&by) };
            let mut parameters = D2D1_LAYER_PARAMETERS {
                contentBounds: EVERYWHERE,
                geometricMask: ManuallyDrop::new(shape),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity,
                opacityBrush: ManuallyDrop::new(brush),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            unsafe {
                canvas.target.SetTransform(&place);
                canvas.target.PushLayer(&parameters, None);
                ManuallyDrop::drop(&mut parameters.geometricMask);
                ManuallyDrop::drop(&mut parameters.opacityBrush);
            }
        }
        self.nodes(canvas, &group.nodes, &by);
        for _ in 0..count {
            unsafe { canvas.target.PopLayer() };
        }
        Ok(())
    }

    pub fn geometry(&self, path: &Path, even_odd: bool) -> Result<ID2D1Geometry> {
        unsafe {
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            sink.SetFillMode(if even_odd { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
            let mut open = false;
            for segment in &path.segments {
                match *segment {
                    Segment::Move((x, y)) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(point(x, y), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    Segment::Line((x, y)) if open => sink.AddLine(point(x, y)),
                    Segment::Curve(a, b, c) if open => {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: point(a.0, a.1), point2: point(b.0, b.1), point3: point(c.0, c.1) });
                    }
                    Segment::Close if open => {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                    _ => {}
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            geometry.cast()
        }
    }

    /// All shapes of a clip as one; none if there is nothing in it.
    fn clip(&self, clip: &Clip) -> Result<Option<ID2D1Geometry>> {
        let mut all: Option<ID2D1Geometry> = None;
        for (path, by, even_odd) in &clip.shapes {
            let shape = self.geometry(path, *even_odd)?;
            all = Some(match all {
                // Each has its own rule of what is inside, so they can't just be one path.
                Some(before) => unsafe {
                    let joined = self.factory.CreatePathGeometry()?;
                    let sink = joined.Open()?;
                    before.CombineWithGeometry(&shape, D2D1_COMBINE_MODE_UNION, Some(&matrix(by)), 0.05, &sink)?;
                    sink.Close()?;
                    joined.cast()?
                },
                None => unsafe { self.factory.CreateTransformedGeometry(&shape, &matrix(by))?.cast()? },
            });
        }
        Ok(all)
    }

    /// A brush as opaque as the mask is bright.
    fn mask(&self, canvas: &Canvas, mask: &Mask, by: &Transform) -> Result<ID2D1Brush> {
        let black = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let inner = Canvas::new(self.factory, canvas.size, mask.luminance.then_some(black))?;
        let [x, y, width, height] = mask.region;
        unsafe {
            inner.target.SetTransform(&matrix(by));
            inner.target.PushAxisAlignedClip(&D2D_RECT_F { left: x, top: y, right: x + width, bottom: y + height }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        self.nodes(&inner, &mask.nodes, &mask.transform.then(by));
        unsafe { inner.target.PopAxisAlignedClip() };
        let mut image = inner.finish()?;
        if mask.luminance {
            for p in image.pixels.chunks_exact_mut(4) {
                let light = (p[0] as u32 * 722 + p[1] as u32 * 7152 + p[2] as u32 * 2126 + 5000) / 10000;
                p.fill(light as u8);
            }
        }
        let bitmap = upload(&canvas.target, &image)?;
        unsafe { canvas.target.CreateBitmapBrush(&bitmap, None, None)?.cast() }
    }

    fn shape(&self, canvas: &Canvas, shape: &Shape, by: &Transform) -> Result<()> {
        if shape.fill.is_none() && shape.stroke.is_none() {
            return Ok(());
        }
        let geometry = self.geometry(&shape.path, shape.even_odd)?;
        if let Some(brush) = shape.fill.as_ref().map(|f| self.brush(canvas, f, by)).transpose()? {
            unsafe {
                canvas.target.SetTransform(&matrix(by));
                canvas.target.FillGeometry(&geometry, &brush, None);
            }
        }
        if let Some(stroke) = &shape.stroke {
            let brush = self.brush(canvas, &stroke.fill, by)?;
            let width = if stroke.fixed { stroke.width / by.factor().max(1e-6) } else { stroke.width };
            let style = self.stroke_style(stroke)?;
            unsafe {
                canvas.target.SetTransform(&matrix(by));
                canvas.target.DrawGeometry(&geometry, &brush, width, &style);
            }
        }
        Ok(())
    }

    pub fn stroke_style(&self, stroke: &Stroke) -> Result<ID2D1StrokeStyle> {
        let cap = match stroke.cap {
            LineCap::Butt => D2D1_CAP_STYLE_FLAT,
            LineCap::Round => D2D1_CAP_STYLE_ROUND,
            LineCap::Square => D2D1_CAP_STYLE_SQUARE,
        };
        let join = match stroke.join {
            LineJoin::Miter => D2D1_LINE_JOIN_MITER_OR_BEVEL,
            LineJoin::Round => D2D1_LINE_JOIN_ROUND,
            LineJoin::Bevel => D2D1_LINE_JOIN_BEVEL,
        };
        // Direct2D counts dashes in widths of the line.
        let dashes: Vec<f32> = stroke.dashes.iter().map(|d| d / stroke.width).collect();
        let properties = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: cap,
            endCap: cap,
            dashCap: cap,
            lineJoin: join,
            miterLimit: stroke.miter_limit,
            dashStyle: if dashes.is_empty() { D2D1_DASH_STYLE_SOLID } else { D2D1_DASH_STYLE_CUSTOM },
            dashOffset: stroke.dash_offset / stroke.width,
        };
        unsafe { self.factory.CreateStrokeStyle(&properties, if dashes.is_empty() { None } else { Some(&dashes) }) }
    }

    pub fn brush(&self, canvas: &Canvas, fill: &Fill, by: &Transform) -> Result<ID2D1Brush> {
        let brush: ID2D1Brush = match &fill.paint {
            FillPaint::Color(c) => unsafe { canvas.target.CreateSolidColorBrush(&color(*c), None)?.cast()? },
            FillPaint::Gradient(gradient) => self.gradient(canvas, gradient)?,
            FillPaint::Pattern(pattern) => self.pattern(canvas, pattern, by)?,
        };
        unsafe { brush.SetOpacity(fill.opacity) };
        Ok(brush)
    }

    fn gradient(&self, canvas: &Canvas, gradient: &Gradient) -> Result<ID2D1Brush> {
        let stops: Vec<_> = gradient.stops.iter().map(|(position, c)| D2D1_GRADIENT_STOP { position: *position, color: color(*c) }).collect();
        let extend = match gradient.spread {
            Spread::Pad => D2D1_EXTEND_MODE_CLAMP,
            Spread::Reflect => D2D1_EXTEND_MODE_MIRROR,
            Spread::Repeat => D2D1_EXTEND_MODE_WRAP,
        };
        let place = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: matrix(&gradient.transform) };
        unsafe {
            let stops = canvas.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, extend)?;
            match gradient.line {
                Line::Linear { from, to } => {
                    let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: point(from.0, from.1), endPoint: point(to.0, to.1) };
                    canvas.target.CreateLinearGradientBrush(&line, Some(&place), &stops)?.cast()
                }
                Line::Radial { center, radius, focus } => {
                    let circle = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: point(center.0, center.1),
                        gradientOriginOffset: point(focus.0 - center.0, focus.1 - center.1),
                        radiusX: radius,
                        radiusY: radius,
                    };
                    canvas.target.CreateRadialGradientBrush(&circle, Some(&place), &stops)?.cast()
                }
            }
        }
    }

    fn pattern(&self, canvas: &Canvas, pattern: &Pattern, by: &Transform) -> Result<ID2D1Brush> {
        let [x, y, width, height] = pattern.tile;
        let scale = pattern.transform.then(by).factor();
        let side = |v: f32| (v * scale).ceil().clamp(1.0, 2048.0);
        let (across, down) = (side(width), side(height));
        let tile = Canvas::new(self.factory, (across as u32, down as u32), None)?;
        let onto = Transform::translate(-x, -y).then(&Transform::scale(across / width, down / height));
        self.nodes(&tile, &pattern.nodes, &pattern.content.then(&onto));
        let bitmap = upload(&canvas.target, &tile.finish()?)?;
        let back = Transform::scale(width / across, height / down).then(&Transform::translate(x, y)).then(&pattern.transform);
        let extend = D2D1_BITMAP_BRUSH_PROPERTIES {
            extendModeX: D2D1_EXTEND_MODE_WRAP,
            extendModeY: D2D1_EXTEND_MODE_WRAP,
            interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        };
        let place = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: matrix(&back) };
        unsafe { canvas.target.CreateBitmapBrush(&bitmap, Some(&extend), Some(&place))?.cast() }
    }

    fn picture(&self, canvas: &Canvas, url: &str, place: [f32; 4], fit: Fit, by: &Transform) -> Result<()> {
        let Some(graphic) = (self.image)(url).filter(|_| self.depth < MAX_DEPTH) else { return Ok(()) };
        let [x, y, width, height] = place;
        let (image, inside) = match graphic {
            Graphic::Pixels(image) => {
                let own = [0.0, 0.0, image.width as f32, image.height as f32];
                let inside = fit.transform(own, place);
                (image, inside)
            }
            Graphic::Vector(scene) => {
                // As sharp as it will be seen.
                let size = scene.size;
                let inside = fit.transform([0.0, 0.0, size.0, size.1], place);
                let scale = inside.then(by).factor();
                let side = |v: f32| (v * scale).ceil().clamp(1.0, 2048.0);
                let pixels = (side(size.0), side(size.1));
                let artist = Artist { depth: self.depth + 1, ..*self };
                let image = artist.draw(&scene, size, (pixels.0 as u32, pixels.1 as u32))?;
                (std::rc::Rc::new(image), Transform::scale(size.0 / pixels.0, size.1 / pixels.1).then(&inside))
            }
        };
        let bitmap = upload(&canvas.target, &image)?;
        let own = D2D_RECT_F { left: 0.0, top: 0.0, right: image.width as f32, bottom: image.height as f32 };
        unsafe {
            canvas.target.SetTransform(&matrix(by));
            canvas.target.PushAxisAlignedClip(&D2D_RECT_F { left: x, top: y, right: x + width, bottom: y + height }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            canvas.target.SetTransform(&matrix(&inside.then(by)));
            canvas.target.DrawBitmap(&bitmap, Some(&own), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
            canvas.target.PopAxisAlignedClip();
        }
        Ok(())
    }

    fn text(&self, canvas: &Canvas, runs: &[Run], by: &Transform) -> Result<()> {
        let Some(words) = self.text else { return Ok(()) };
        let fonts: Vec<Font> = runs
            .iter()
            .map(|r| Font { families: r.families.clone().into(), size: r.size, weight: r.weight, italic: r.italic, letter_spacing: r.letter_spacing, rtl: false })
            .collect();
        let widths: Vec<f32> = runs.iter().zip(&fonts).map(|(r, f)| words.width(&r.text, f) + r.shift.0).collect();
        let (mut x, mut y) = (0.0, 0.0);
        for (i, run) in runs.iter().enumerate() {
            y = run.y.unwrap_or(y);
            if i == 0 || run.x.is_some() {
                x = run.x.unwrap_or(x);
                // All up to the next place of its own are centered together.
                let count = 1 + runs[i + 1..].iter().take_while(|r| r.x.is_none()).count();
                let mut width: f32 = widths[i..i + count].iter().sum();
                if runs[i + count - 1].text.ends_with(' ') {
                    width -= words.width(" ", &fonts[i + count - 1]);
                }
                x -= match run.anchor {
                    TextAnchor::Start => 0.0,
                    TextAnchor::Middle => width / 2.0,
                    TextAnchor::End => width,
                };
            }
            y += run.shift.1;
            let metrics = words.metrics(&fonts[i]);
            let shift = match run.baseline {
                Baseline::Alphabetic => 0.0,
                Baseline::Middle => run.size * 0.3,
                Baseline::Hanging => run.size * 0.75,
                Baseline::Bottom => -metrics.descent,
            };
            let brush = self.brush(canvas, &run.fill, by)?;
            let layout = words.layout(&run.text, &fonts[i])?;
            unsafe {
                canvas.target.SetTransform(&matrix(by));
                let at = point(x + run.shift.0, y + shift - metrics.ascent);
                canvas.target.DrawTextLayout(at, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            }
            x += widths[i];
        }
        Ok(())
    }
}
