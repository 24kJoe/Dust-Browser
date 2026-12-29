//! What is said about pages, in words that belong to no engine.

/// The program's own number for a page.
pub type PageId = u32;

#[derive(Debug, Clone, PartialEq)]
pub enum PageEvent {
    Address(String),
    Title(String),
    Loading { on: bool, back: bool, forward: bool },
    /// The page has arrived. `secure` is what the engine itself says about the connection.
    Loaded { secure: bool },
    /// The engine's name for what went wrong, like `ERR_NAME_NOT_RESOLVED`.
    Failed { name: String, url: String },
    Crashed,
    /// The page wants a new window for this address, after a click.
    Open(String),
    /// The page wants the whole screen, or no longer.
    Fullscreen(bool),
    /// The page closed itself.
    Closed,
}

/// A place in the window, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
