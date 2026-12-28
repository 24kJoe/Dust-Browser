//! HTML parsing and the DOM.
//!
//! [`parse`] never fails: like every browser, it makes a tree out of whatever it is given.
//! See `builder.rs` for how it differs from the HTML standard's algorithm.

mod builder;
mod dom;
mod entities;
mod form;
mod shadow;
mod tokenizer;

pub use builder::{MAX_DEPTH, parse, parse_fragment, parse_with};
pub use dom::{Descendants, Document, Element, Node, NodeData, NodeId, Touch};
pub use entities::decode as decode_entities;
pub use form::{Control, Encoding, FileSource, FormFile, Internals, Submission, encode_url};
pub use tokenizer::{Token, Tokenizer};

/// Elements that never have content or an end tag.
pub fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}
