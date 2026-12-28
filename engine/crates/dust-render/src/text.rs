//! Text by DirectWrite: measuring, finding places in it, and what is drawn in the end.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use dust_css::{FontFace, FontSource};
use dust_layout::{Font, FontMetrics, TextMeasure};
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};

/// Everything that tells two fonts apart.
#[derive(Clone, PartialEq, Eq, Hash)]
struct FontKey {
    families: Rc<[String]>,
    size: u32,
    weight: u16,
    italic: bool,
    letter_spacing: u32,
    rtl: bool,
}

struct Loaded {
    format: IDWriteTextFormat,
    metrics: FontMetrics,
    letter_spacing: f32,
    widths: RefCell<HashMap<String, f32>>,
    layouts: RefCell<HashMap<String, IDWriteTextLayout>>,
    /// For fonts of the page: those that would be loaded if a text needs them.
    open: Option<RefCell<Vec<Arc<FontFace>>>>,
}

/// A line of text is a layout; this many are kept for drawing them again.
const KEPT_LAYOUTS: usize = 2000;
const KEPT_WIDTHS: usize = 50_000;

pub struct DirectWrite {
    factory: IDWriteFactory,
    collection: IDWriteFontCollection,
    fonts: RefCell<HashMap<FontKey, Rc<Loaded>>>,
    /// Knows everything that has nothing to do with the fonts of a page.
    shared: Option<Rc<DirectWrite>>,
    web: RefCell<Web>,
}

/// The fonts that a page brings along.
#[derive(Default)]
struct Web {
    faces: Vec<Arc<FontFace>>,
    /// By address.
    files: HashMap<String, File>,
    missing: Vec<String>,
    loader: Option<IDWriteInMemoryFontFileLoader>,
}

enum File {
    Loading,
    Failed,
    /// With what can be varied in it.
    Ready(IDWriteFontFile, Vec<DWRITE_FONT_AXIS_RANGE>),
}

/// A family that is used for some characters.
struct Part {
    collection: IDWriteFontCollection,
    name: HSTRING,
    ranges: Vec<(u32, u32)>,
}

/// How a face stands.
enum Standing {
    Ready(Part),
    /// It has to be loaded first.
    Needs,
    Loading,
    Useless,
}

const WHOLE: (u32, u32) = (0, 0x10ffff);
/// A font can say that it is larger than this when unpacked, but is not believed to be one.
const MAX_FONT: usize = 64 << 20;

/// Fonts for the web are often packed. This makes files that Windows can use of them.
pub fn unpack_font(data: &[u8]) -> Option<Vec<u8>> {
    let size = data.len() as u32;
    unsafe {
        let factory: IDWriteFactory5 = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED).ok()?.cast().ok()?;
        let kind = factory.AnalyzeContainerType(data.as_ptr().cast(), size);
        if kind == DWRITE_CONTAINER_TYPE_UNKNOWN {
            return Some(data.to_vec());
        }
        let unpacked = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?) as usize;
        if unpacked > MAX_FONT {
            return None;
        }
        let stream = factory.UnpackFontFile(kind, data.as_ptr().cast(), size).ok()?;
        let length = stream.GetFileSize().ok()? as usize;
        if length == 0 || length > MAX_FONT {
            return None;
        }
        let (mut start, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        stream.ReadFileFragment(&mut start, 0, length as u64, &mut context).ok()?;
        // Windows says that this many bytes can be read there, until they are given back.
        let out = std::slice::from_raw_parts(start.cast::<u8>(), length).to_vec();
        stream.ReleaseFileFragment(context);
        Some(out)
    }
}

/// How badly a face fits; the least is best. Heavier text looks for heavier fonts first, and
/// lighter text for lighter ones.
fn distance(face: &FontFace, weight: u16, italic: bool) -> (bool, u8, u16) {
    let (low, high) = face.weight;
    let (tier, off) = if weight < low {
        (if weight > 500 || (weight >= 400 && low <= 500) { 1 } else { 2 }, low - weight)
    } else if weight > high {
        (if weight < 400 { 1 } else if weight <= 500 { 2 } else { 3 }, weight - high)
    } else {
        (0, 0)
    };
    // Between 400 and 500, lighter ones come before those above 500.
    let tier = if (400..=500).contains(&weight) && low > 500 && weight < low { 3 } else { tier };
    (face.italic != italic, tier, off)
}

/// The fonts of Windows for names that stand for a kind of font.
fn generic(name: &str) -> &str {
    match name.to_ascii_lowercase().as_str() {
        "serif" | "ui-serif" | "times" => "Times New Roman",
        "sans-serif" | "helvetica" => "Arial",
        "system-ui" | "ui-sans-serif" | "ui-rounded" | "-apple-system" | "blinkmacsystemfont" => "Segoe UI",
        "monospace" | "ui-monospace" => "Consolas",
        "cursive" => "Comic Sans MS",
        "fantasy" => "Impact",
        "math" => "Cambria Math",
        "emoji" => "Segoe UI Emoji",
        _ => name,
    }
}

impl DirectWrite {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut collection = None;
            factory.GetSystemFontCollection(&mut collection, false)?;
            let collection = collection.ok_or_else(windows::core::Error::empty)?;
            Ok(Self { factory, collection, fonts: RefCell::default(), shared: None, web: RefCell::default() })
        }
    }

    /// One for a single page, whose fonts others don't see.
    pub fn for_page(shared: &Rc<Self>) -> Rc<Self> {
        Rc::new(Self {
            factory: shared.factory.clone(),
            collection: shared.collection.clone(),
            fonts: RefCell::default(),
            shared: Some(shared.clone()),
            web: RefCell::default(),
        })
    }

    fn family(&self, name: &str) -> Option<u32> {
        let (mut index, mut exists) = (0, BOOL(0));
        unsafe { self.collection.FindFamilyName(&HSTRING::from(name), &mut index, &mut exists).ok()? };
        exists.as_bool().then_some(index)
    }

    fn load(&self, font: &Font) -> Rc<Loaded> {
        let key = FontKey {
            families: font.families.clone(),
            size: font.size.to_bits(),
            weight: font.weight,
            italic: font.italic,
            letter_spacing: font.letter_spacing.to_bits(),
            rtl: font.rtl,
        };
        if let Some(known) = self.fonts.borrow().get(&key) {
            return known.clone();
        }
        let own = self.web.borrow().faces.iter().any(|f| font.families.iter().any(|name| f.family.eq_ignore_ascii_case(name)));
        let loaded = match &self.shared {
            Some(shared) if !own => shared.load(font),
            _ => {
                let web = if own { self.create_web(font).ok() } else { None };
                Rc::new(web.unwrap_or_else(|| self.create(font).expect("Windows has no usable fonts")))
            }
        };
        self.fonts.borrow_mut().insert(key, loaded.clone());
        loaded
    }

    fn create(&self, font: &Font) -> Result<Loaded> {
        let names = font.families.iter().map(|f| generic(f)).chain(["Times New Roman", "Segoe UI"]);
        let name = names.filter(|n| self.family(n).is_some()).map(HSTRING::from).next().unwrap_or(HSTRING::from("Segoe UI"));
        self.make(font, &self.collection, &name, None)
    }

    /// A font whose characters may come from several files, some of which are not there yet.
    fn create_web(&self, font: &Font) -> Result<Loaded> {
        let (mut parts, mut open) = (Vec::new(), Vec::new());
        for name in font.families.iter().map(|f| f.as_str()).chain(["Times New Roman", "Segoe UI"]) {
            let faces = self.faces_of(name, font);
            if faces.is_empty() {
                let name = generic(name);
                if self.family(name).is_some() {
                    parts.push(Part { collection: self.collection.clone(), name: name.into(), ranges: vec![WHOLE] });
                }
            }
            for face in faces {
                match self.standing(&face, font) {
                    Standing::Ready(part) => parts.push(part),
                    Standing::Needs => open.push(face),
                    Standing::Loading | Standing::Useless => {}
                }
            }
        }
        // Lines are as high as the font that has the space wants them.
        let main = parts.iter().position(|p| p.ranges.iter().any(|r| (r.0..=r.1).contains(&32))).ok_or_else(windows::core::Error::empty)?;
        let main = parts.remove(main);
        let fallback = unsafe {
            let factory: IDWriteFactory2 = self.factory.cast()?;
            let builder = factory.CreateFontFallbackBuilder()?;
            for part in &parts {
                let ranges: Vec<_> = part.ranges.iter().map(|r| DWRITE_UNICODE_RANGE { first: r.0, last: r.1 }).collect();
                builder.AddMapping(&ranges, &[part.name.as_ptr()], &part.collection, PCWSTR::null(), PCWSTR::null(), 1.0)?;
            }
            builder.AddMappings(&factory.GetSystemFontFallback()?)?;
            builder.CreateFontFallback()?
        };
        Ok(Loaded { open: Some(RefCell::new(open)), ..self.make(font, &main.collection, &main.name, Some(&fallback))? })
    }

    /// The faces of a family that fit best. There are several when each is for other characters;
    /// the last one in the style sheet comes first.
    fn faces_of(&self, name: &str, font: &Font) -> Vec<Arc<FontFace>> {
        let web = self.web.borrow();
        let family = || web.faces.iter().rev().filter(|f| f.family.eq_ignore_ascii_case(name));
        let Some(best) = family().map(|f| distance(f, font.weight, font.italic)).min() else { return Vec::new() };
        family().filter(|f| distance(f, font.weight, font.italic) == best).cloned().collect()
    }

    fn standing(&self, face: &FontFace, font: &Font) -> Standing {
        let web = self.web.borrow();
        for source in &face.sources {
            match source {
                FontSource::Local(name) => {
                    if self.family(name).is_some() {
                        return Standing::Ready(Part { collection: self.collection.clone(), name: name.into(), ranges: face.ranges.clone() });
                    }
                }
                FontSource::Url(url) => match web.files.get(url) {
                    None => return Standing::Needs,
                    Some(File::Loading) => return Standing::Loading,
                    Some(File::Failed) => {}
                    Some(File::Ready(file, axes)) => {
                        if let Ok(part) = self.part(face, font, file, axes) {
                            return Standing::Ready(part);
                        }
                    }
                },
            }
        }
        Standing::Useless
    }

    /// A collection with nothing but this one font in it, in the weight that is asked for.
    fn part(&self, face: &FontFace, font: &Font, file: &IDWriteFontFile, axes: &[DWRITE_FONT_AXIS_RANGE]) -> Result<Part> {
        let weight = font.weight.clamp(face.weight.0, face.weight.1).clamp(1, 999);
        let name = HSTRING::from("web");
        let numbers = [HSTRING::from(weight.to_string()), HSTRING::from("5"), HSTRING::from(if face.italic { "2" } else { "0" })];
        let property = |id, value: &HSTRING, locale| DWRITE_FONT_PROPERTY { propertyId: id, propertyValue: PCWSTR(value.as_ptr()), localeName: locale };
        let properties = [
            property(DWRITE_FONT_PROPERTY_ID_FAMILY_NAME, &name, w!("en-us")),
            property(DWRITE_FONT_PROPERTY_ID_WEIGHT, &numbers[0], w!("")),
            property(DWRITE_FONT_PROPERTY_ID_STRETCH, &numbers[1], w!("")),
            property(DWRITE_FONT_PROPERTY_ID_STYLE, &numbers[2], w!("")),
        ];
        unsafe {
            let factory: IDWriteFactory3 = self.factory.cast()?;
            let reference: IDWriteFontFaceReference = if axes.is_empty() {
                factory.CreateFontFaceReference(file, 0, DWRITE_FONT_SIMULATIONS_NONE)?
            } else {
                let value = |axis: &DWRITE_FONT_AXIS_RANGE| {
                    let wanted = match axis.axisTag {
                        DWRITE_FONT_AXIS_TAG_WEIGHT => weight as f32,
                        DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE => font.size,
                        _ => return None,
                    };
                    Some(DWRITE_FONT_AXIS_VALUE { axisTag: axis.axisTag, value: wanted.max(axis.minValue).min(axis.maxValue) })
                };
                let values: Vec<_> = axes.iter().filter_map(value).collect();
                factory.cast::<IDWriteFactory6>()?.CreateFontFaceReference(file, 0, DWRITE_FONT_SIMULATIONS_NONE, &values)?.cast()?
            };
            let builder = factory.CreateFontSetBuilder()?;
            builder.AddFontFaceReference(&reference, &properties)?;
            let collection = factory.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?;
            Ok(Part { collection: collection.cast()?, name, ranges: face.ranges.clone() })
        }
    }

    fn read_file(&self, data: &[u8]) -> Result<File> {
        let mut web = self.web.borrow_mut();
        unsafe {
            if web.loader.is_none() {
                let loader = self.factory.cast::<IDWriteFactory5>()?.CreateInMemoryFontFileLoader()?;
                self.factory.RegisterFontFileLoader(&loader)?;
                web.loader = Some(loader);
            }
            // Without an owner, the data is copied.
            let file = web.loader.as_ref().unwrap().CreateInMemoryFontFileReference(&self.factory, data.as_ptr().cast(), data.len() as u32, None)?;
            let (mut known, mut kind, mut faces) = (BOOL(0), DWRITE_FONT_FILE_TYPE::default(), 0);
            file.Analyze(&mut known, &mut kind, None, &mut faces)?;
            if !known.as_bool() || faces == 0 {
                return Ok(File::Failed);
            }
            let mut axes = Vec::new();
            if let Ok(factory) = self.factory.cast::<IDWriteFactory6>() {
                let font = factory.CreateFontResource(&file, 0)?;
                if font.HasVariations().as_bool() {
                    axes = vec![DWRITE_FONT_AXIS_RANGE::default(); font.GetFontAxisCount() as usize];
                    font.GetFontAxisRanges(&mut axes)?;
                }
            }
            Ok(File::Ready(file, axes))
        }
    }

    /// Asks for the fonts that a text needs and that are not there.
    fn note(&self, font: &Loaded, text: &str) {
        let Some(open) = &font.open else { return };
        open.borrow_mut().retain(|face| {
            if !text.chars().any(|c| face.covers(c)) {
                return true;
            }
            let web = &mut *self.web.borrow_mut();
            for source in &face.sources {
                if let FontSource::Url(url) = source
                    && !matches!(web.files.get(url), Some(File::Failed))
                {
                    if !web.files.contains_key(url) {
                        web.files.insert(url.clone(), File::Loading);
                        web.missing.push(url.clone());
                    }
                    break;
                }
            }
            false
        });
    }

    fn make(&self, font: &Font, collection: &IDWriteFontCollection, name: &HSTRING, fallback: Option<&IDWriteFontFallback>) -> Result<Loaded> {
        let (mut index, mut exists) = (0, BOOL(0));
        unsafe { collection.FindFamilyName(name, &mut index, &mut exists)? };
        let index = if exists.as_bool() { index } else { 0 };
        let weight = DWRITE_FONT_WEIGHT(font.weight.clamp(1, 999) as i32);
        let style = if font.italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        // Direct2D has no fonts of no size; these can't be seen anyway.
        let size = font.size.clamp(0.1, 2000.0);
        unsafe {
            let face = collection.GetFontFamily(index)?.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, style)?;
            let mut design = DWRITE_FONT_METRICS::default();
            face.GetMetrics(&mut design);
            let scale = size / design.designUnitsPerEm.max(1) as f32;
            // Whole pixels, so that lines don't end up between them.
            let metrics = FontMetrics {
                ascent: (design.ascent as f32 * scale).round(),
                descent: (design.descent as f32 * scale).round(),
                line_gap: (design.lineGap.max(0) as f32 * scale).round(),
            };
            let format = self.factory.CreateTextFormat(name, collection, weight, style, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
            if let Some(fallback) = fallback {
                format.cast::<IDWriteTextFormat1>()?.SetFontFallback(fallback)?;
            }
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if font.rtl {
                format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            // The baseline stays where layout expects it, whatever other fonts step in for
            // characters that this one does not have.
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, (metrics.ascent + metrics.descent).max(0.1), metrics.ascent)?;
            Ok(Loaded { format, metrics, letter_spacing: font.letter_spacing, widths: RefCell::default(), layouts: RefCell::default(), open: None })
        }
    }

    fn make_layout(&self, font: &Loaded, text: &str) -> Result<(IDWriteTextLayout, f32)> {
        self.note(font, text);
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self.factory.CreateTextLayout(&wide, &font.format, 1e6, 1e4)?;
            if font.letter_spacing != 0.0 {
                let all = DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 };
                layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(0.0, font.letter_spacing, 0.0, all)?;
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let width = metrics.widthIncludingTrailingWhitespace;
            // Text from right to left begins at the right edge, so that has to be where the text ends.
            layout.SetMaxWidth(width)?;
            Ok((layout, width))
        }
    }

    /// The text ready to be drawn, with its top left corner at the origin.
    pub(crate) fn layout(&self, text: &str, font: &Font) -> Result<IDWriteTextLayout> {
        let font = self.load(font);
        if let Some(known) = font.layouts.borrow().get(text) {
            return Ok(known.clone());
        }
        let (layout, _) = self.make_layout(&font, text)?;
        let mut layouts = font.layouts.borrow_mut();
        if layouts.len() >= KEPT_LAYOUTS {
            layouts.clear();
        }
        layouts.insert(text.to_string(), layout.clone());
        Ok(layout)
    }
}

/// DirectWrite counts in UTF-16 units, and everything here in bytes.
fn units(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

fn bytes(text: &str, units: u32) -> usize {
    let mut seen = 0;
    for (at, c) in text.char_indices() {
        if seen >= units {
            return at;
        }
        seen += c.len_utf16() as u32;
    }
    text.len()
}

impl Drop for DirectWrite {
    fn drop(&mut self) {
        let web = self.web.get_mut();
        if let Some(loader) = web.loader.take() {
            self.fonts.get_mut().clear();
            web.files.clear();
            let _ = unsafe { self.factory.UnregisterFontFileLoader(&loader) };
        }
    }
}

impl TextMeasure for DirectWrite {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn another(&self) -> Option<Rc<dyn TextMeasure>> {
        let (factory, collection) = (self.factory.clone(), self.collection.clone());
        Some(Rc::new(Self { factory, collection, fonts: RefCell::default(), shared: self.shared.clone(), web: RefCell::default() }))
    }

    fn set_faces(&self, faces: &[Arc<FontFace>]) -> bool {
        let mut web = self.web.borrow_mut();
        if web.faces.len() == faces.len() && web.faces.iter().zip(faces).all(|(a, b)| Arc::ptr_eq(a, b)) {
            return false;
        }
        web.faces = faces.to_vec();
        self.fonts.borrow_mut().clear();
        true
    }

    fn take_missing(&self) -> Vec<String> {
        std::mem::take(&mut self.web.borrow_mut().missing)
    }

    fn add_file(&self, url: &str, data: Option<&[u8]>) {
        let file = data.and_then(|d| self.read_file(d).ok()).unwrap_or(File::Failed);
        self.web.borrow_mut().files.insert(url.to_string(), file);
        self.fonts.borrow_mut().retain(|_, f| f.open.is_none());
    }

    fn width(&self, text: &str, font: &Font) -> f32 {
        if text.is_empty() || font.size <= 0.0 {
            return 0.0;
        }
        let font = self.load(font);
        if let Some(&known) = font.widths.borrow().get(text) {
            return known;
        }
        let width = self.make_layout(&font, text).map_or(0.0, |(_, width)| width);
        let mut widths = font.widths.borrow_mut();
        if widths.len() >= KEPT_WIDTHS {
            widths.clear();
        }
        widths.insert(text.to_string(), width);
        width
    }

    fn metrics(&self, font: &Font) -> FontMetrics {
        if font.size <= 0.0 {
            return FontMetrics { ascent: 0.0, descent: 0.0, line_gap: 0.0 };
        }
        self.load(font).metrics
    }

    fn offset_at(&self, text: &str, font: &Font, x: f32) -> usize {
        let Ok(layout) = self.layout(text, font) else { return 0 };
        let (mut trailing, mut inside) = (BOOL(0), BOOL(0));
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        if unsafe { layout.HitTestPoint(x, 1.0, &mut trailing, &mut inside, &mut hit) }.is_err() {
            return 0;
        }
        bytes(text, hit.textPosition + if trailing.as_bool() { hit.length } else { 0 })
    }

    fn ranges(&self, text: &str, font: &Font, range: Range<usize>) -> Vec<(f32, f32)> {
        let Ok(layout) = self.layout(text, font) else { return Vec::new() };
        let (start, length) = (units(&text[..range.start]), units(&text[range]));
        let mut found = vec![DWRITE_HIT_TEST_METRICS::default(); 32];
        let mut count = 0;
        if unsafe { layout.HitTestTextRange(start, length, 0.0, 0.0, Some(&mut found), &mut count) }.is_err() {
            return Vec::new();
        }
        found[..count as usize].iter().map(|m| (m.left, m.width)).collect()
    }
}
