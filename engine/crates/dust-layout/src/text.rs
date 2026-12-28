//! What layout needs to know about text.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use dust_css::{ComputedStyle, FontFace};

#[derive(Clone, PartialEq, Debug)]
pub struct Font {
    /// In order of preference; may have generic names such as `sans-serif`.
    pub families: Rc<[String]>,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    pub letter_spacing: f32,
    /// The text around it runs from right to left.
    pub rtl: bool,
}

impl Font {
    pub fn of(style: &ComputedStyle) -> Self {
        Self {
            families: style.font_family.clone(),
            size: style.font_size,
            weight: style.font_weight,
            italic: style.italic,
            letter_spacing: style.letter_spacing,
            rtl: style.rtl,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FontMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
}

pub trait TextMeasure {
    /// The real thing behind it, for who knows it.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }

    /// One for another page, which has fonts of its own.
    fn another(&self) -> Option<std::rc::Rc<dyn TextMeasure>> {
        None
    }

    /// Sets the fonts that the page brings along. Says whether they are not the ones it had.
    fn set_faces(&self, _faces: &[Arc<FontFace>]) -> bool {
        false
    }

    /// The addresses of fonts that turned out to be needed, each once.
    fn take_missing(&self) -> Vec<String> {
        Vec::new()
    }

    /// Takes in a font from an address, unpacked, or that there is none.
    fn add_file(&self, _url: &str, _data: Option<&[u8]>) {}

    /// How wide a line with this text is, spaces at the end included.
    fn width(&self, text: &str, font: &Font) -> f32;

    fn metrics(&self, font: &Font) -> FontMetrics;

    /// The byte offset of the character boundary nearest to `x`.
    fn offset_at(&self, text: &str, font: &Font, x: f32) -> usize {
        let mut best = (f32::INFINITY, 0);
        for at in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
            let distance = (self.width(&text[..at], font) - x).abs();
            if distance < best.0 {
                best = (distance, at);
            }
        }
        best.1
    }

    /// Where a part of the text is, as places and widths. Text of two directions can give several.
    fn ranges(&self, text: &str, font: &Font, range: Range<usize>) -> Vec<(f32, f32)> {
        let start = self.width(&text[..range.start], font);
        vec![(start, self.width(&text[..range.end], font) - start)]
    }
}

/// A made-up font for tests: every character is half as wide as the font is high.
pub struct FixedMeasure;

impl TextMeasure for FixedMeasure {
    fn width(&self, text: &str, font: &Font) -> f32 {
        text.chars().count() as f32 * (font.size * 0.5 + font.letter_spacing)
    }

    fn metrics(&self, font: &Font) -> FontMetrics {
        FontMetrics { ascent: font.size * 0.8, descent: font.size * 0.2, line_gap: 0.0 }
    }
}
