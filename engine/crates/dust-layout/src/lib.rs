//! Layout: where everything on a page goes.
//!
//! [`layout`] makes a tree of boxes out of the document and its styles, and gives each a place.
//! It knows nothing of Windows: text is measured through [`TextMeasure`], and the sizes of
//! images come from a function, so all of it can be tested with made-up fonts.

mod boxes;
mod build;
mod engine;
mod flex;
mod float;
mod grid;
mod inline;
mod place;
mod table;
mod text;

use dust_css::Styles;
use dust_html::{Document, NodeId};

pub use boxes::{BoxId, InlineBox, LayoutBox, LayoutTree, Line, Rect, TextFragment};
pub use build::canvas_size;
pub use text::{FixedMeasure, Font, FontMetrics, TextMeasure};

/// What is known about an image.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ImageState {
    Loading,
    Failed,
    /// Its own size in CSS pixels.
    Ready(f32, f32),
    /// It has only a shape, as many drawings do; this is one size of that shape.
    Shape(f32, f32),
}

/// Everything a layout depends on.
pub struct Input<'a> {
    pub doc: &'a Document,
    pub styles: &'a Styles,
    pub text: &'a dyn TextMeasure,
    pub images: &'a dyn Fn(NodeId) -> ImageState,
    /// The size of the window onto the page.
    pub viewport: (f32, f32),
}

/// The element whose `overflow` is that of the window: the root, or the body if that says nothing.
pub fn window_scroller(doc: &Document, styles: &Styles) -> Option<NodeId> {
    let html = doc.html()?;
    if styles.get(html)?.clips() { Some(html) } else { doc.body() }
}

pub fn layout(input: &Input) -> LayoutTree {
    let (boxes, root) = build::build(input);
    engine::Engine::new(input, boxes).run(root)
}
