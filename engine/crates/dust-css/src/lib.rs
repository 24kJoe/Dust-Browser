//! CSS: parsing, selector matching, the cascade and computed styles.
//!
//! [`parse_stylesheet`] turns text into a [`Stylesheet`], and [`Cascade`] turns stylesheets and a
//! document into one [`ComputedStyle`] per element, with every length in pixels or percent.

mod cascade;
mod color;
mod custom;
mod fast;
mod font;
mod hints;
mod media;
mod mix;
mod motion;
mod parser;
mod properties;
mod selector;
mod style;
mod svg;
mod token;
mod value;

pub use cascade::{Sorted, Cascade, Memory, Styles};
pub use color::Color;
pub use custom::Custom;
pub use font::{FontFace, FontSource};
pub use media::{Container, Environment};
pub use motion::{Motion, Moved, Moves, Spec, Target, Timing};
pub use parser::{Declaration, Import, Keyframes, Rule, Stylesheet, parse_declarations, parse_keyframes, parse_stylesheet, supports, supports_condition};
pub use properties::read_font;
pub use selector::{Matcher, PseudoElement, Selector, parse_selectors};
pub use style::*;
pub use svg::{Baseline, Given, LineCap, LineJoin, Paint, Step, SvgStyle, TextAnchor, parse_transform};
pub use token::{Token, tokenize};
pub use value::{Calc, Length};
