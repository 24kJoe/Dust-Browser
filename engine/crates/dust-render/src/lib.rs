//! Drawing.
//!
//! [`DisplayList::new`] turns laid out boxes into a flat list of things to draw, in the right
//! order, and of places that can be clicked. It knows nothing of Windows. [`Surface`] draws such a
//! list with Direct2D, into a window or into memory, and [`DirectWrite`] measures and draws text.

mod canvas;
mod display;
mod image;
mod surface;
mod text;
mod vector;

pub use canvas::{CanvasShadow, Easel, How, Ink, Measured, Mix, Thing, between_circles, moved};
pub use display::{Command, DisplayList, Hit, ImageSize, Mark, Opening, PaintInput, Scroller, Selection, TextItem, TextPosition, turned};
pub use image::{Graphic, Image, decode_image, encode_image, save_png};
pub use surface::{Frame, Overlay, Surface};
pub use text::{DirectWrite, unpack_font};
pub use vector::rasterize;
