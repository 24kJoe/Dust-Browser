//! Drawing with Direct2D.

use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use dust_css::{Border, BorderStyle, Color, Gradient, GradientShape, Length, Sides};
use dust_html::NodeId;
use dust_layout::{Rect, TextMeasure};
use dust_svg::{Scene, Transform};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{GUID_WICPixelFormat32bppPBGRA, IWICBitmap, WICBitmapCacheOnLoad};
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

use crate::display::{Command, DisplayList, Radii, Selection, TextItem, shadow_reach, turned};
use crate::image::{Graphic, Image, factory};
use crate::text::DirectWrite;
use crate::vector::{Artist, matrix, upload};

/// A plain shape over the page, in window coordinates; scroll bars are made of them.
#[derive(Clone, Copy, Debug)]
pub struct Overlay {
    pub rect: Rect,
    pub radius: f32,
    pub color: Color,
}

/// Shows the page in an element to whom it is given, if there is one.
pub type Inside<'a> = &'a dyn Fn(NodeId, &mut dyn FnMut(&Frame));

/// One picture of a page.
pub struct Frame<'a> {
    /// Tells the pages apart that are drawn on one surface.
    pub id: u64,
    /// What its text is measured with, if that is not what the surface has.
    pub text: Option<&'a DirectWrite>,
    pub inside: Inside<'a>,
    pub list: &'a DisplayList,
    pub scroll: (f32, f32),
    pub selection: Option<Selection>,
    /// The image with a key, if it is there.
    pub image: &'a dyn Fn(&str) -> Option<Graphic>,
    pub overlays: &'a [Overlay],
}

enum Target {
    Window(ID2D1HwndRenderTarget),
    Memory(ID2D1RenderTarget, IWICBitmap),
}

/// Something that pages are drawn on.
pub struct Surface {
    factory: ID2D1Factory,
    text: Rc<DirectWrite>,
    window: Option<HWND>,
    target: Option<Target>,
    size: (u32, u32),
    /// Device pixels per CSS pixel.
    scale: f32,
    /// Images on the graphics card; they belong to the target. With the image each was made
    /// from, to notice when another one has come under its key.
    bitmaps: HashMap<String, (Rc<Image>, ID2D1Bitmap)>,
    /// Drawings, by their key and size in device pixels.
    drawings: HashMap<(String, u32, u32), Drawing>,
    /// Counts the pictures drawn, to know which drawings are still in use.
    turn: u64,
}

/// A drawing as pixels, for as long as it is needed in that size.
struct Drawing {
    from: Rc<Scene>,
    bitmap: ID2D1Bitmap,
    used: u64,
}

/// Drawings that can't be seen are kept up to this many pixels together.
const KEPT_PIXELS: u64 = 40_000_000;
/// The longest side of a drawing; larger ones are made larger afterwards.
const MAX_DRAWING: f32 = 4096.0;

pub(crate) const PIXELS: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
const SELECTED: Color = Color::rgba(0, 120, 215, 90);

pub(crate) fn color(c: Color) -> D2D1_COLOR_F {
    let part = |v: u8| v as f32 / 255.0;
    D2D1_COLOR_F { r: part(c.r), g: part(c.g), b: part(c.b), a: part(c.a) }
}

fn rect(r: &Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}

pub(crate) fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn is_square(radii: &Radii) -> bool {
    radii.iter().all(|r| *r < 0.1)
}

impl Surface {
    /// Draws on a window. `size` is in device pixels.
    pub fn for_window(text: Rc<DirectWrite>, window: HWND, size: (u32, u32), scale: f32) -> Result<Self> {
        let factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        Ok(Self { factory, text, window: Some(window), target: None, size, scale, bitmaps: HashMap::new(), drawings: HashMap::new(), turn: 0 })
    }

    /// Draws into memory; [`Surface::pixels`] gives the picture.
    pub fn in_memory(text: Rc<DirectWrite>, size: (u32, u32), scale: f32) -> Result<Self> {
        let factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        Ok(Self { factory, text, window: None, target: None, size: (size.0.max(1), size.1.max(1)), scale, bitmaps: HashMap::new(), drawings: HashMap::new(), turn: 0 })
    }

    /// Draws the texts of another page from now on.
    pub fn set_text(&mut self, text: Rc<DirectWrite>) {
        self.text = text;
        // The pictures of the page before are not needed any more.
        self.bitmaps.clear();
        self.drawings.clear();
    }

    pub fn resize(&mut self, size: (u32, u32), scale: f32) {
        if (size, scale) == (self.size, self.scale) {
            return;
        }
        (self.size, self.scale) = (size, scale);
        let resized = match &self.target {
            Some(Target::Window(target)) => unsafe {
                target.SetDpi(96.0 * scale, 96.0 * scale);
                target.Resize(&D2D_SIZE_U { width: size.0, height: size.1 }).is_ok()
            },
            _ => false,
        };
        if !resized {
            self.forget_target();
        }
    }

    /// Gives back what the graphics driver holds. Drawing again makes it anew.
    pub fn forget_target(&mut self) {
        self.target = None;
        self.bitmaps.clear();
        self.drawings.clear();
    }

    fn target(&mut self) -> Result<ID2D1RenderTarget> {
        if self.target.is_none() {
            let dpi = 96.0 * self.scale;
            let mut properties = D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: PIXELS, dpiX: dpi, dpiY: dpi, ..Default::default() };
            self.target = Some(unsafe {
                match self.window {
                    Some(hwnd) => {
                        properties.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
                        let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                            hwnd,
                            pixelSize: D2D_SIZE_U { width: self.size.0, height: self.size.1 },
                            // Several views in one program must not each wait for the screen.
                            presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                        };
                        Target::Window(self.factory.CreateHwndRenderTarget(&properties, &window)?)
                    }
                    None => {
                        let bitmap = factory()?.CreateBitmap(self.size.0, self.size.1, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
                        Target::Memory(self.factory.CreateWicBitmapRenderTarget(&bitmap, &properties)?, bitmap)
                    }
                }
            });
        }
        match self.target.as_ref().unwrap() {
            Target::Window(target) => target.cast(),
            Target::Memory(target, _) => Ok(target.clone()),
        }
    }

    /// The picture drawn last, for a surface in memory.
    pub fn pixels(&self) -> Result<Image> {
        let Some(Target::Memory(_, bitmap)) = &self.target else { return Err(windows::core::Error::empty()) };
        let (width, height) = self.size;
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        unsafe { bitmap.CopyPixels(std::ptr::null(), width * 4, &mut pixels)? };
        Ok(Image { width, height, pixels })
    }

    pub fn draw(&mut self, frame: &Frame) -> Result<()> {
        // After the graphics driver was reset, everything has to be made anew once.
        match self.try_draw(frame) {
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                self.forget_target();
                self.try_draw(frame)
            }
            other => other,
        }
    }

    fn try_draw(&mut self, frame: &Frame) -> Result<()> {
        let target = self.target()?;
        self.turn += 1;
        let window = Rect::new(0.0, 0.0, self.size.0 as f32 / self.scale, self.size.1 as f32 / self.scale);
        unsafe {
            target.BeginDraw();
            target.SetTransform(&Matrix3x2::identity());
            target.Clear(Some(&color(Color::WHITE)));
        }
        let mut pen = Pen { surface: self, target: target.clone(), frame, window, stack: Vec::new(), fixed: 0, turns: vec![Transform::NONE], base: Transform::NONE };
        pen.page();
        pen.surface.tidy();
        unsafe { target.EndDraw(None, None) }
    }
}

impl Surface {
    /// Forgets drawings that were not used just now, if there are too many.
    fn tidy(&mut self) {
        let kept: u64 = self.drawings.keys().map(|(_, w, h)| *w as u64 * *h as u64).sum();
        if kept > KEPT_PIXELS {
            let turn = self.turn;
            self.drawings.retain(|_, d| d.used == turn);
        }
    }
}

struct Pen<'a> {
    surface: &'a mut Surface,
    target: ID2D1RenderTarget,
    frame: &'a Frame<'a>,
    /// What can be seen, in window coordinates.
    window: Rect,
    /// The open clips and layers; true for a layer.
    stack: Vec<bool>,
    fixed: usize,
    /// From what is drawn to the page; never empty.
    turns: Vec<Transform>,
    /// From the window of the page to the surface; a page can be inside another.
    base: Transform,
}

impl Pen<'_> {
    /// Draws all of a page.
    fn page(&mut self) {
        self.scroll();
        let frame = self.frame;
        // How deep inside of something that can't be seen this is; on long pages, that is most.
        let mut hidden = 0;
        for command in &frame.list.commands {
            let step = match command {
                Command::PushClip { .. } | Command::PushOpacity { .. } | Command::PushMask { .. } | Command::PushFixed | Command::PushTransform(_) => 1,
                Command::PopClip | Command::PopOpacity | Command::PopMask | Command::PopFixed | Command::PopTransform => -1,
                _ => 0,
            };
            if hidden > 0 {
                hidden += step;
                continue;
            }
            if matches!(command, Command::PushClip { rect, .. } | Command::PushOpacity { rect, .. } | Command::PushMask { rect, .. } if !self.is_visible(rect)) {
                hidden = 1;
                continue;
            }
            // A single thing that can't be drawn is no reason to show nothing.
            if self.command(command).is_err() && matches!(command, Command::PushMask { .. }) {
                hidden = 1;
            }
        }
        unsafe {
            while let Some(layer) = self.stack.pop() {
                if layer { self.target.PopLayer() } else { self.target.PopAxisAlignedClip() }
            }
            self.target.SetTransform(&matrix(&self.base));
        }
        self.turns = vec![Transform::NONE];
        for overlay in frame.overlays {
            let _ = self.fill(&overlay.rect, &[overlay.radius; 4], overlay.color);
        }
    }

    /// Draws the page in an element, whose window is `area`.
    fn inner(&mut self, node: NodeId, area: &Rect) {
        let area = self.snap(area);
        let (x, y) = self.origin();
        // Only the part of it that is seen has to be drawn.
        let seen = self.turn().inverse().map_or(area, |back| turned(&self.window.moved(x, y), &back)).intersect(&area).moved(-area.x, -area.y);
        if seen.width <= 0.0 || seen.height <= 0.0 {
            return;
        }
        let base = Transform::translate(area.x, area.y).then(&self.turn()).then(&Transform::translate(-x, -y)).then(&self.base);
        let (inside, target, surface) = (self.frame.inside, self.target.clone(), &mut *self.surface);
        inside(node, &mut |frame| {
            Pen { surface: &mut *surface, target: target.clone(), frame, window: seen, stack: Vec::new(), fixed: 0, turns: vec![Transform::NONE], base }.page();
        });
        self.scroll();
    }

    fn measure(&self) -> &DirectWrite {
        self.frame.text.unwrap_or(&self.surface.text)
    }

    /// Two pages can use the same key for things that are not the same.
    fn name(&self, key: &str) -> String {
        format!("{} {key}", self.frame.id)
    }

    /// Page coordinates of the top left corner of the window, on a whole device pixel.
    fn origin(&self) -> (f32, f32) {
        if self.fixed > 0 {
            return (0.0, 0.0);
        }
        let scale = self.surface.scale;
        ((self.frame.scroll.0 * scale).round() / scale, (self.frame.scroll.1 * scale).round() / scale)
    }

    fn scroll(&self) {
        let (x, y) = self.origin();
        unsafe { self.target.SetTransform(&matrix(&self.turn().then(&Transform::translate(-x, -y)).then(&self.base))) };
    }

    fn turn(&self) -> Transform {
        *self.turns.last().unwrap()
    }

    fn is_visible(&self, r: &Rect) -> bool {
        let r = if self.turn() == Transform::NONE { *r } else { turned(r, &self.turn()) };
        let (x, y) = self.origin();
        let seen = self.window.moved(x, y);
        r.x < seen.right() && r.right() > seen.x && r.y < seen.bottom() && r.bottom() > seen.y
    }

    /// Moves the edges onto device pixels, so that straight lines are sharp.
    fn snap(&self, r: &Rect) -> Rect {
        if self.turn() != Transform::NONE {
            return *r;
        }
        let scale = self.surface.scale;
        let on = |v: f32| (v * scale).round() / scale;
        let (x, y) = (on(r.x), on(r.y));
        Rect::new(x, y, on(r.right()) - x, on(r.bottom()) - y)
    }

    fn brush(&self, c: Color) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&color(c), None) }
    }

    fn command(&mut self, command: &Command) -> Result<()> {
        match command {
            Command::Rect { rect, radii, color } => {
                if self.is_visible(rect) {
                    self.fill(rect, radii, *color)?;
                }
            }
            Command::Gradient { rect, radii, gradient } => {
                if self.is_visible(rect) {
                    let brush = self.gradient(rect, gradient)?;
                    self.fill_with(&self.snap(rect), radii, &brush)?;
                }
            }
            Command::Image { key, rect, radii, place, tiled } => {
                if self.is_visible(rect) {
                    self.image(key, rect, radii, place, *tiled)?;
                }
            }
            Command::Border { rect, radii, border } => {
                if self.is_visible(rect) {
                    self.border(rect, radii, border)?;
                }
            }
            Command::Shadow { rect, radii, shadow } => {
                if self.is_visible(&shadow_reach(rect, shadow)) {
                    self.shadow(rect, radii, shadow)?;
                }
            }
            Command::Text(index) => {
                let item = &self.frame.list.texts[*index];
                if self.is_visible(&item.reach()) {
                    self.text(item)?;
                }
            }
            Command::PushClip { rect: area, radii } => {
                if is_square(radii) && self.turn().b == 0.0 && self.turn().c == 0.0 {
                    unsafe { self.target.PushAxisAlignedClip(&rect(&self.snap(area)), D2D1_ANTIALIAS_MODE_ALIASED) };
                    self.stack.push(false);
                } else {
                    let shape = self.shape(area, radii)?;
                    self.layer(Some(shape), area, 1.0);
                }
            }
            Command::PushOpacity { rect, opacity } => self.layer(None, rect, *opacity),
            Command::PushMask { rect, mask } => self.mask(rect, mask)?,
            Command::PopClip | Command::PopOpacity | Command::PopMask => match self.stack.pop() {
                Some(true) => unsafe { self.target.PopLayer() },
                Some(false) => unsafe { self.target.PopAxisAlignedClip() },
                None => {}
            },
            Command::Frame { node, rect } => self.inner(*node, rect),
            Command::PushFixed => {
                self.fixed += 1;
                self.turns.push(Transform::NONE);
                self.scroll();
            }
            Command::PopFixed => {
                self.fixed -= 1;
                self.turns.pop();
                self.scroll();
            }
            Command::PushTransform(turn) => {
                self.turns.push(turn.then(&self.turn()));
                self.scroll();
            }
            Command::PopTransform => {
                self.turns.pop();
                self.scroll();
            }
        }
        Ok(())
    }

    /// Until it is popped, everything goes through this shape. It is all within `bounds`.
    fn layer(&mut self, shape: Option<ID2D1Geometry>, bounds: &Rect, opacity: f32) {
        let mut parameters = D2D1_LAYER_PARAMETERS {
            contentBounds: rect(bounds),
            geometricMask: ManuallyDrop::new(shape),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        unsafe {
            self.target.PushLayer(&parameters, None);
            ManuallyDrop::drop(&mut parameters.geometricMask);
        }
        self.stack.push(true);
    }

    /// Until it is popped, everything is seen only through these commands.
    fn mask(&mut self, area: &Rect, commands: &[Command]) -> Result<()> {
        let area = self.snap(area);
        let scale = self.surface.scale;
        // Only the part in the window; a mask can be as long as the page.
        let (x, y) = self.origin();
        let window = self.turn().inverse().map_or(area, |back| turned(&self.window.moved(x, y), &back));
        let seen = self.snap(&area.intersect(&window));
        let size = D2D_SIZE_F { width: seen.width.max(1.0 / scale), height: seen.height.max(1.0 / scale) };
        let brush = unsafe {
            let target = self.target.CreateCompatibleRenderTarget(Some(&size), None, None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)?;
            target.BeginDraw();
            target.Clear(None);
            {
                // Everything goes as on the page, only that the page is moved.
                let turns = vec![self.turn()];
                let mut pen = Pen { surface: self.surface, target: target.cast()?, frame: self.frame, window: self.window, stack: Vec::new(), fixed: self.fixed, turns, base: Transform::NONE };
                pen.target.SetTransform(&Matrix3x2::translation(-seen.x, -seen.y));
                for command in commands {
                    let _ = pen.command(command);
                }
            }
            target.EndDraw(None, None)?;
            let place = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: seen.x, M32: seen.y };
            let properties = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: place };
            self.target.CreateBitmapBrush(&target.GetBitmap()?, None, Some(&properties))?
        };
        let mut parameters = D2D1_LAYER_PARAMETERS {
            contentBounds: rect(&seen),
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(Some(brush.cast()?)),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        unsafe {
            self.target.PushLayer(&parameters, None);
            ManuallyDrop::drop(&mut parameters.opacityBrush);
        }
        self.stack.push(true);
        Ok(())
    }

    /// The border of a rounded box as one shape, with the hole in it.
    fn ring(&self, r: &Rect, radii: &Radii, [top, right, bottom, left]: [f32; 4]) -> Result<ID2D1Geometry> {
        let inside = Rect::new(r.x + left, r.y + top, (r.width - left - right).max(0.0), (r.height - top - bottom).max(0.0));
        let less = [(left, top), (right, top), (right, bottom), (left, bottom)];
        let inner = std::array::from_fn(|i| {
            let (x, y) = (radii[i] - less[i].0, radii[i] - less[i].1);
            if x > 0.0 && y > 0.0 { (x, y) } else { (0.0, 0.0) }
        });
        let parts = [Some(self.outline(r, radii.map(|x| (x, x)))?), Some(self.outline(&inside, inner)?)];
        unsafe { self.surface.factory.CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &parts)?.cast() }
    }

    /// A rectangle with rounded corners.
    fn shape(&self, r: &Rect, radii: &Radii) -> Result<ID2D1Geometry> {
        unsafe {
            if radii.iter().all(|x| (x - radii[0]).abs() < 0.1) {
                let rounded = D2D1_ROUNDED_RECT { rect: rect(r), radiusX: radii[0], radiusY: radii[0] };
                return self.surface.factory.CreateRoundedRectangleGeometry(&rounded)?.cast();
            }
            self.outline(r, radii.map(|x| (x, x)))
        }
    }

    /// The same, with corners that can be wider than they are high.
    fn outline(&self, r: &Rect, [a, b, c, d]: [(f32, f32); 4]) -> Result<ID2D1Geometry> {
        unsafe {
            let path = self.surface.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            let corner = |x: f32, y: f32, radius: (f32, f32)| {
                let arc = D2D1_ARC_SEGMENT {
                    point: point(x, y),
                    size: D2D_SIZE_F { width: radius.0, height: radius.1 },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                };
                if radius.0 > 0.0 { sink.AddArc(&arc) } else { sink.AddLine(point(x, y)) }
            };
            sink.BeginFigure(point(r.x + a.0, r.y), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(point(r.right() - b.0, r.y));
            corner(r.right(), r.y + b.1, b);
            sink.AddLine(point(r.right(), r.bottom() - c.1));
            corner(r.right() - c.0, r.bottom(), c);
            sink.AddLine(point(r.x + d.0, r.bottom()));
            corner(r.x, r.bottom() - d.1, d);
            sink.AddLine(point(r.x, r.y + a.1));
            corner(r.x + a.0, r.y, a);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            path.cast()
        }
    }

    fn fill(&self, r: &Rect, radii: &Radii, c: Color) -> Result<()> {
        self.fill_with(&self.snap(r), radii, &self.brush(c)?.cast()?)
    }

    fn fill_with(&self, r: &Rect, radii: &Radii, brush: &ID2D1Brush) -> Result<()> {
        unsafe {
            if is_square(radii) {
                self.target.FillRectangle(&rect(r), brush);
            } else {
                self.target.FillGeometry(&self.shape(r, radii)?, brush, None);
            }
        }
        Ok(())
    }

    fn gradient(&self, r: &Rect, gradient: &Gradient) -> Result<ID2D1Brush> {
        let center = (r.x + r.width / 2.0, r.y + r.height / 2.0);
        // How long the line of the gradient is, and where it points.
        let (length, direction) = match gradient.shape {
            GradientShape::Radial => ((r.width * r.width + r.height * r.height).sqrt() / 2.0, (0.0, 0.0)),
            GradientShape::Angle(degrees) => {
                let (sin, cos) = degrees.to_radians().sin_cos();
                ((r.width * sin).abs() + (r.height * cos).abs(), (sin, -cos))
            }
            GradientShape::Corner(x, y) => {
                // The middle color runs through the other two corners.
                let across = (r.height * r.height + r.width * r.width).sqrt().max(0.001);
                let (sin, cos) = (r.height / across * x, r.width / across * y);
                ((r.width * sin).abs() + (r.height * cos).abs(), (sin, cos))
            }
        };
        let mut places: Vec<Option<f32>> = gradient
            .stops
            .iter()
            .map(|(_, place)| place.as_ref().map(|p: &Length| p.or_zero(length) / length.max(0.001)))
            .collect();
        let last = places.len() - 1;
        places[0] = places[0].or(Some(0.0));
        places[last] = places[last].or(Some(1.0));
        let mut stops = Vec::new();
        let mut before = 0.0f32;
        for i in 0..places.len() {
            let place = places[i].unwrap_or_else(|| {
                // Stops without a place spread evenly up to the next one that has one.
                let next = (i..places.len()).find(|&j| places[j].is_some()).unwrap();
                before + (places[next].unwrap() - before) / (next - i + 1) as f32
            });
            before = place.max(before);
            stops.push((before, gradient.stops[i].0));
        }
        let (mut from, mut to) = (0.0, 1.0);
        if gradient.repeating {
            (from, to) = (stops[0].0, stops[stops.len() - 1].0.max(stops[0].0 + 0.0001));
            stops.iter_mut().for_each(|s| s.0 = (s.0 - from) / (to - from));
        }
        let stops: Vec<D2D1_GRADIENT_STOP> = stops.into_iter().map(|(position, c)| D2D1_GRADIENT_STOP { position, color: color(c) }).collect();
        let extend = if gradient.repeating { D2D1_EXTEND_MODE_WRAP } else { D2D1_EXTEND_MODE_CLAMP };
        unsafe {
            let stops = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, extend)?;
            if gradient.shape == GradientShape::Radial {
                let half = 2f32.sqrt() / 2.0;
                let properties = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: point(center.0, center.1),
                    gradientOriginOffset: point(0.0, 0.0),
                    radiusX: (r.width * half * to).max(0.01),
                    radiusY: (r.height * half * to).max(0.01),
                };
                return self.target.CreateRadialGradientBrush(&properties, None, &stops)?.cast();
            }
            let at = |t: f32| point(center.0 + direction.0 * length * (t - 0.5), center.1 + direction.1 * length * (t - 0.5));
            let properties = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: at(from), endPoint: at(to) };
            self.target.CreateLinearGradientBrush(&properties, None, &stops)?.cast()
        }
    }

    /// An image as it goes on the page at a size in CSS pixels.
    fn bitmap(&mut self, key: &str, (width, height): (f32, f32)) -> Result<Option<ID2D1Bitmap>> {
        let image = match (self.frame.image)(key) {
            Some(Graphic::Pixels(image)) => image,
            Some(Graphic::Vector(scene)) => return self.drawing(key, scene, (width, height)).map(Some),
            None => return Ok(None),
        };
        let name = self.name(key);
        if let Some((from, bitmap)) = self.surface.bitmaps.get(&name)
            && Rc::ptr_eq(from, &image)
        {
            return Ok(Some(bitmap.clone()));
        }
        let bitmap = upload(&self.target, &image)?;
        self.surface.bitmaps.insert(name, (image, bitmap.clone()));
        Ok(Some(bitmap))
    }

    fn drawing(&mut self, key: &str, scene: Rc<Scene>, size: (f32, f32)) -> Result<ID2D1Bitmap> {
        let side = |v: f32| (v * self.surface.scale).round().clamp(1.0, MAX_DRAWING) as u32;
        let (width, height) = (side(size.0), side(size.1));
        let (turn, name) = (self.surface.turn, (self.name(key), width, height));
        if let Some(known) = self.surface.drawings.get_mut(&name).filter(|d| Rc::ptr_eq(&d.from, &scene)) {
            known.used = turn;
            return Ok(known.bitmap.clone());
        }
        let artist = Artist { factory: &self.surface.factory, text: Some(self.measure()), image: self.frame.image, depth: 0 };
        let image = artist.draw(&scene, size, (width, height))?;
        let bitmap = upload(&self.target, &image)?;
        self.surface.drawings.insert(name, Drawing { from: scene, bitmap: bitmap.clone(), used: turn });
        Ok(bitmap)
    }

    fn image(&mut self, key: &str, area: &Rect, radii: &Radii, place: &Rect, tiled: bool) -> Result<()> {
        let whole = self.snap(place);
        let Some(bitmap) = self.bitmap(key, (whole.width, whole.height))? else { return Ok(()) };
        let size = unsafe { bitmap.GetSize() };
        if !tiled && is_square(radii) {
            unsafe {
                self.target.PushAxisAlignedClip(&rect(&self.snap(area)), D2D1_ANTIALIAS_MODE_ALIASED);
                self.target.DrawBitmap(&bitmap, Some(&rect(&self.snap(place))), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                self.target.PopAxisAlignedClip();
            }
            return Ok(());
        }
        let extend = if tiled { D2D1_EXTEND_MODE_WRAP } else { D2D1_EXTEND_MODE_CLAMP };
        let properties =
            D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: extend, extendModeY: extend, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
        let transform = Matrix3x2 {
            M11: place.width / size.width,
            M12: 0.0,
            M21: 0.0,
            M22: place.height / size.height,
            M31: place.x,
            M32: place.y,
        };
        let brush = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform };
        let brush = unsafe { self.target.CreateBitmapBrush(&bitmap, Some(&properties), Some(&brush))? };
        // An image smaller than its area must not smear its last pixels over the rest.
        let area = if tiled { *area } else { area.intersect(place) };
        self.fill_with(&self.snap(&area), radii, &brush.cast()?)
    }

    fn border(&mut self, r: &Rect, radii: &Radii, border: &Sides<Border>) -> Result<()> {
        let r = self.snap(r);
        let scale = self.surface.scale;
        // Thin lines never vanish, and thick ones are whole pixels.
        let width = |w: f32| if w <= 0.0 { 0.0 } else { (w * scale).floor().max(1.0) / scale };
        let sides = [border.top, border.right, border.bottom, border.left];
        let widths = sides.map(|s| width(s.width));
        let same = sides.iter().all(|s| s.color == sides[0].color && s.style == sides[0].style) && widths.iter().all(|w| *w == widths[0]);
        if same && sides[0].style == BorderStyle::Solid || same && !is_square(radii) {
            let half = widths[0] / 2.0;
            let line = Rect::new(r.x + half, r.y + half, r.width - widths[0], r.height - widths[0]);
            if line.width < 0.0 || line.height < 0.0 {
                return self.fill(&r, radii, sides[0].color);
            }
            let (brush, style) = (self.brush(sides[0].color)?, self.dashes(sides[0].style)?);
            unsafe {
                if is_square(radii) {
                    self.target.DrawRectangle(&rect(&line), &brush, widths[0], style.as_ref());
                } else {
                    let shape = self.shape(&line, &radii.map(|x| (x - half).max(0.0)))?;
                    self.target.DrawGeometry(&shape, &brush, widths[0], style.as_ref());
                }
            }
            return Ok(());
        }
        let rounded = !is_square(radii);
        if rounded {
            let solid = sides.iter().zip(&widths).all(|(s, w)| *w == 0.0 || s.style == BorderStyle::Solid);
            let shape = if solid { self.ring(&r, radii, widths)? } else { self.shape(&r, radii)? };
            self.layer(Some(shape), &r, 1.0);
        }
        let [top, right, bottom, left] = widths;
        let outer = [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())];
        let inner = [
            (r.x + left, r.y + top),
            (r.right() - right, r.y + top),
            (r.right() - right, r.bottom() - bottom),
            (r.x + left, r.bottom() - bottom),
        ];
        // With round corners, each side reaches as far in as its corners go.
        let inner = if !rounded {
            inner
        } else {
            std::array::from_fn(|i| {
                let (x, y) = (inner[i].0 - outer[i].0, inner[i].1 - outer[i].1);
                let far = (r.width / 2.0 / x.abs().max(1e-3)).min(r.height / 2.0 / y.abs().max(1e-3));
                (outer[i].0 + x * far, outer[i].1 + y * far)
            })
        };
        for i in 0..4 {
            let side = &sides[i];
            if widths[i] == 0.0 || side.color.a == 0 {
                continue;
            }
            let next = (i + 1) % 4;
            let brush = self.brush(side.color)?;
            let half = widths[i] / 2.0;
            unsafe {
                if side.style != BorderStyle::Solid {
                    let (from, to) = match i {
                        0 => (point(r.x, r.y + half), point(r.right(), r.y + half)),
                        1 => (point(r.right() - half, r.y), point(r.right() - half, r.bottom())),
                        2 => (point(r.x, r.bottom() - half), point(r.right(), r.bottom() - half)),
                        _ => (point(r.x + half, r.y), point(r.x + half, r.bottom())),
                    };
                    if side.style == BorderStyle::Double && widths[i] >= 3.0 {
                        let third = widths[i] / 3.0;
                        let (x, y) = if i % 2 == 0 { (0.0, third) } else { (third, 0.0) };
                        for sign in [-1.0, 1.0] {
                            let shift = |p: Vector2| point(p.X + x * sign, p.Y + y * sign);
                            self.target.DrawLine(shift(from), shift(to), &brush, third, None);
                        }
                    } else {
                        self.target.DrawLine(from, to, &brush, widths[i], self.dashes(side.style)?.as_ref());
                    }
                    continue;
                }
                // Sides meet in a slanted line at the corners.
                let path = self.surface.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(point(outer[i].0, outer[i].1), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLines(&[outer[next], inner[next], inner[i]].map(|(x, y)| point(x, y)));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                self.target.FillGeometry(&path, &brush, None);
            }
        }
        if rounded {
            self.stack.pop();
            unsafe { self.target.PopLayer() };
        }
        Ok(())
    }

    fn dashes(&self, style: BorderStyle) -> Result<Option<ID2D1StrokeStyle>> {
        let dash = match style {
            BorderStyle::Dashed => D2D1_DASH_STYLE_DASH,
            BorderStyle::Dotted => D2D1_DASH_STYLE_DOT,
            _ => return Ok(None),
        };
        let cap = if style == BorderStyle::Dotted { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT };
        let properties = D2D1_STROKE_STYLE_PROPERTIES { dashCap: cap, miterLimit: 10.0, dashStyle: dash, ..Default::default() };
        unsafe { self.surface.factory.CreateStrokeStyle(&properties, None).map(Some) }
    }

    /// A soft shadow, made of thin layers that add up; real blurring is not worth its cost here.
    fn shadow(&mut self, r: &Rect, radii: &Radii, shadow: &dust_css::Shadow) -> Result<()> {
        let base = Rect::new(
            r.x + shadow.x - shadow.spread,
            r.y + shadow.y - shadow.spread,
            r.width + 2.0 * shadow.spread,
            r.height + 2.0 * shadow.spread,
        );
        if base.width <= 0.0 || base.height <= 0.0 {
            return Ok(());
        }
        // Nothing of a shadow is seen through the box that throws it.
        let reach = 2.0 * (shadow.blur + shadow.spread.abs() + shadow.x.abs() + shadow.y.abs()) + 10.0;
        let hole = unsafe {
            let all = D2D_RECT_F { left: r.x - reach, top: r.y - reach, right: r.right() + reach, bottom: r.bottom() + reach };
            let all: ID2D1Geometry = self.surface.factory.CreateRectangleGeometry(&all)?.cast()?;
            let parts = [Some(all), Some(self.shape(&self.snap(r), radii)?)];
            self.surface.factory.CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &parts)?.cast()?
        };
        self.layer(Some(hole), &Rect::new(r.x - reach, r.y - reach, r.width + 2.0 * reach, r.height + 2.0 * reach), 1.0);
        let steps = (shadow.blur * 1.5).ceil().clamp(1.0, 24.0);
        let alpha = shadow.color.a as f32 / 255.0;
        for i in 0..steps as i32 {
            // From the outside in; denser near the edge, much as a blur would have it.
            let t = 1.0 - 2.0 * (i as f32 + 0.5) / steps;
            let grow = shadow.blur * t * (0.4 + 0.6 * t * t);
            // What this layer adds to those below it, so that opacity rises evenly.
            let (below, reached) = (alpha * i as f32 / steps, alpha * (i + 1) as f32 / steps);
            let each = (reached - below) / (1.0 - below);
            let layer = Rect::new(base.x - grow, base.y - grow, base.width + 2.0 * grow, base.height + 2.0 * grow);
            if layer.width <= 0.0 || layer.height <= 0.0 {
                continue;
            }
            let c = color(shadow.color);
            let brush = unsafe { self.target.CreateSolidColorBrush(&D2D1_COLOR_F { a: each, ..c }, None)? };
            let limit = layer.width.min(layer.height) / 2.0;
            let corners = radii.map(|x| (x + grow.max(-x) + shadow.blur * 0.5).clamp(0.0, limit));
            self.fill_with(&layer, &corners, &brush.cast()?)?;
        }
        self.stack.pop();
        unsafe { self.target.PopLayer() };
        Ok(())
    }

    fn text(&self, item: &TextItem) -> Result<()> {
        let r = &item.rect;
        if let Some(range) = self.frame.selection.as_ref().and_then(|s| item.selected(s)) {
            for (x, width) in self.measure().ranges(&item.text, &item.font, range) {
                self.fill(&Rect::new(r.x + x, r.y, width, r.height), &[0.0; 4], SELECTED)?;
            }
        }
        if item.color.a == 0 || item.font.size < 0.5 {
            return Ok(());
        }
        let layout = self.measure().layout(&item.text, &item.font)?;
        let brush = self.brush(item.color)?;
        unsafe { self.target.DrawTextLayout(point(r.x, r.y), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
        let line = &item.decoration;
        if !line.is_none() {
            let size = item.font.size;
            let thick = (size / 15.0).round().max(1.0);
            let baseline = r.y + item.baseline;
            let places = [(line.underline, baseline + (size * 0.1).max(1.0)), (line.overline, r.y), (line.line_through, baseline - size * 0.3)];
            for (_, y) in places.into_iter().filter(|(on, _)| *on) {
                self.fill(&Rect::new(r.x, y, r.width, thick), &[0.0; 4], line.color.unwrap_or(item.color))?;
            }
        }
        Ok(())
    }
}
