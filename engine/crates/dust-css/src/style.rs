//! What the cascade computes for every element.

use std::rc::Rc;

use crate::motion::Moves;
use crate::svg::{Given, Step, SvgStyle};
use crate::{Color, Custom, Length};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Display {
    None,
    Contents,
    Block,
    #[default]
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Table,
    InlineTable,
    TableRowGroup,
    TableRow,
    TableCell,
    TableCaption,
    TableColumn,
}

impl Display {
    /// Whether the element takes its place in a line of text.
    pub fn is_inline_level(self) -> bool {
        matches!(self, Self::Inline | Self::InlineBlock | Self::InlineFlex | Self::InlineGrid | Self::InlineTable)
    }

    /// What it becomes where only blocks can be: in a flex container, or out of the flow.
    pub fn blockified(self) -> Self {
        match self {
            Self::Inline | Self::InlineBlock | Self::TableRowGroup | Self::TableRow | Self::TableCell | Self::TableCaption => Self::Block,
            Self::InlineFlex => Self::Flex,
            Self::InlineGrid => Self::Grid,
            Self::InlineTable => Self::Table,
            other => other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Position {
    #[default]
    Static,
    Relative,
    Absolute,
    Fixed,
    /// Laid out like `Static`, and moved when it is drawn.
    Sticky,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    /// `auto` and `scroll`.
    Scroll,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Sides<T> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl<T: Clone> Sides<T> {
    pub fn all(value: T) -> Self {
        Self { top: value.clone(), right: value.clone(), bottom: value.clone(), left: value }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BorderStyle {
    #[default]
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Border {
    /// Zero when the style is `none`.
    pub width: f32,
    pub style: BorderStyle,
    pub color: Color,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum LineHeight {
    #[default]
    Normal,
    Number(f32),
    Px(f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextAlign {
    #[default]
    Start,
    End,
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextTransform {
    #[default]
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WhiteSpace {
    #[default]
    Normal,
    NoWrap,
    Pre,
    PreWrap,
    PreLine,
}

impl WhiteSpace {
    pub fn collapses(self) -> bool {
        matches!(self, Self::Normal | Self::NoWrap | Self::PreLine)
    }

    pub fn wraps(self) -> bool {
        matches!(self, Self::Normal | Self::PreWrap | Self::PreLine)
    }

    /// Whether a line feed in the text begins a new line.
    pub fn keeps_newlines(self) -> bool {
        matches!(self, Self::Pre | Self::PreWrap | Self::PreLine)
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum VerticalAlign {
    #[default]
    Baseline,
    Top,
    Middle,
    Bottom,
    Sub,
    Super,
    /// Upwards from the baseline.
    Px(f32),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum ListStyle {
    None,
    #[default]
    Disc,
    Circle,
    Square,
    Decimal,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
    Text(String),
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Decoration {
    pub underline: bool,
    pub overline: bool,
    pub line_through: bool,
    /// None is the color of the text.
    pub color: Option<Color>,
}

impl Decoration {
    pub fn is_none(&self) -> bool {
        !(self.underline || self.overline || self.line_through)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cursor {
    #[default]
    Auto,
    Default,
    Pointer,
    Text,
    Move,
    NotAllowed,
    Wait,
    Help,
    Crosshair,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Gradient {
    pub shape: GradientShape,
    /// Colors with their places, if given.
    pub stops: Vec<(Color, Option<Length>)>,
    pub repeating: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GradientShape {
    /// Clockwise from upwards, in degrees.
    Angle(f32),
    /// Towards a corner: right or left, down or up, each 1 or -1.
    Corner(f32, f32),
    /// From the middle to the farthest corner.
    Radial,
}

#[derive(Clone, PartialEq, Debug)]
pub enum BackgroundImage {
    None,
    Url(String),
    Gradient(Gradient),
}

#[derive(Clone, PartialEq, Debug)]
pub enum BackgroundSize {
    Cover,
    Contain,
    Size(Length, Length),
}

/// The side a box goes to, with everything after it flowing around.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Float {
    #[default]
    None,
    Left,
    Right,
}

/// The floats that a box has to be below.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Clear {
    #[default]
    None,
    Left,
    Right,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ObjectFit {
    #[default]
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FlexDirection {
    #[default]
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

/// The values of all the `align-` and `justify-` properties.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    /// `auto` or `normal`; the property decides.
    #[default]
    Auto,
    Start,
    End,
    Center,
    Stretch,
    Baseline,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Breadth {
    Length(Length),
    Fraction(f32),
    Auto,
    MinContent,
    MaxContent,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Track {
    pub min: Breadth,
    pub max: Breadth,
}

impl Track {
    pub const AUTO: Track = Track { min: Breadth::Auto, max: Breadth::Auto };
}

/// `grid-template-columns` or `-rows`.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Tracks {
    pub before: Vec<Track>,
    /// `repeat(auto-fill, …)` or `repeat(auto-fit, …)`, of which there can be one.
    pub repeated: Vec<Track>,
    /// `auto-fit`: repeated tracks without items close.
    pub fit: bool,
    pub after: Vec<Track>,
    /// Names of the lines before the repeated tracks, by index.
    pub names: Vec<(String, i32)>,
}

impl Tracks {
    pub fn is_none(&self) -> bool {
        self.before.is_empty() && self.repeated.is_empty()
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct GridArea {
    pub name: String,
    /// The lines around it, from 0.
    pub rows: (i32, i32),
    pub columns: (i32, i32),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum GridLine {
    #[default]
    Auto,
    /// From 1, or from the end below zero.
    Line(i32),
    Span(i32),
    Name(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct ComputedStyle {
    // Inherited.
    pub color: Color,
    pub font_family: Rc<[String]>,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub line_height: LineHeight,
    pub letter_spacing: f32,
    pub text_align: TextAlign,
    pub text_transform: TextTransform,
    pub text_indent: Length,
    pub white_space: WhiteSpace,
    /// Lines may end anywhere (`word-break: break-all`).
    pub break_all: bool,
    /// Words too long for a line may be cut (`overflow-wrap`).
    pub break_word: bool,
    pub list_style: ListStyle,
    pub list_inside: bool,
    pub visible: bool,
    pub cursor: Cursor,
    /// The mouse goes through to what is behind it.
    pub untouchable: bool,
    /// From right to left.
    pub rtl: bool,
    pub border_spacing: f32,
    pub border_collapse: bool,
    pub custom: Custom,
    /// With the lines that come from the elements around it.
    pub decoration: Decoration,
    pub svg: Rc<SvgStyle>,

    // Not inherited.
    pub display: Display,
    pub list_item: bool,
    pub flow_root: bool,
    pub position: Position,
    pub inset: Sides<Length>,
    pub z_index: Option<i32>,
    /// Set by layout: an item of a flexible box or a grid, where `z_index` counts for all.
    pub ranked: bool,
    pub width: Length,
    pub height: Length,
    pub min_width: Length,
    pub min_height: Length,
    /// `auto` stands for `none`.
    pub max_width: Length,
    pub max_height: Length,
    pub aspect_ratio: Option<f32>,
    pub border_box: bool,
    pub margin: Sides<Length>,
    pub padding: Sides<Length>,
    pub border: Sides<Border>,
    /// From the top left corner clockwise.
    pub radius: [Length; 4],
    /// Fields without the look of the system (`appearance: none`).
    pub plain: bool,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub background_color: Color,
    pub background_image: Vec<BackgroundImage>,
    pub background_size: Vec<BackgroundSize>,
    pub background_position: Vec<(Length, Length)>,
    /// Across and down.
    pub background_repeat: Vec<(bool, bool)>,
    pub shadows: Vec<Shadow>,
    pub opacity: f32,
    pub translate: (Length, Length),
    /// In degrees, clockwise.
    pub rotate: f32,
    pub scale: (f32, f32),
    /// One of these is changing right now. Then the layout leaves all of it to drawing.
    pub moving: bool,
    pub transition: Option<Rc<Moves>>,
    pub animation: Option<Rc<Moves>>,
    pub vertical_align: VerticalAlign,
    /// Never set on what is out of the flow anyway.
    pub float: Float,
    pub clear: Clear,
    /// Whether what is inside can ask for its size.
    pub container: ContainerType,
    pub container_names: Vec<String>,
    pub object_fit: ObjectFit,
    /// The element is seen only where these are not transparent.
    pub mask_image: Vec<BackgroundImage>,
    pub mask_size: Vec<BackgroundSize>,
    pub mask_position: Vec<(Length, Length)>,
    pub mask_repeat: Vec<(bool, bool)>,

    // Only for shapes in SVG.
    pub given: Given,
    pub stop_color: Color,
    pub stop_opacity: f32,
    /// The id of a `<clipPath>`.
    pub clip_path: Option<String>,
    pub transform: Vec<Step>,
    pub transform_origin: Option<(Length, Length)>,
    /// Outlines stay as wide as they are when the shape is made larger.
    pub fixed_stroke: bool,

    /// Text of `::before` and `::after`; none if there is no such box.
    pub content: Option<String>,
    pub ellipsis: bool,
    /// `display: -webkit-box`, `-webkit-box-orient: vertical` and `-webkit-line-clamp`, which
    /// only shorten a text together.
    pub old_box: bool,
    pub old_box_down: bool,
    pub line_clamp: Option<u32>,

    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Length,
    pub order: i32,
    pub justify_content: Align,
    pub align_content: Align,
    pub align_items: Align,
    pub align_self: Align,
    pub justify_items: Align,
    pub justify_self: Align,
    pub row_gap: Length,
    pub column_gap: Length,

    pub grid_columns: Tracks,
    pub grid_rows: Tracks,
    pub grid_auto_columns: Vec<Track>,
    pub grid_auto_rows: Vec<Track>,
    pub grid_areas: Vec<GridArea>,
    /// New items fill columns before rows.
    pub grid_flow_column: bool,
    pub grid_dense: bool,
    pub column_start: GridLine,
    pub column_end: GridLine,
    pub row_start: GridLine,
    pub row_end: GridLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerType {
    Normal,
    /// Its width does not depend on what is inside.
    InlineSize,
    /// Nor does its height.
    Size,
}

thread_local! {
    static INITIAL: ComputedStyle = ComputedStyle::make_initial();
}

impl ComputedStyle {
    /// After how many lines a text is cut off, with "…" at the end.
    pub fn clamped(&self) -> Option<usize> {
        self.line_clamp.filter(|_| self.old_box && self.old_box_down).map(|n| n as usize)
    }

    /// Every property at its initial value.
    pub fn initial() -> Self {
        INITIAL.with(Clone::clone)
    }

    /// The style of an element before any rule: inherited values, and the rest initial.
    pub fn inheriting(parent: &ComputedStyle) -> Self {
        let mut style = Self::initial();
        style.inherit_from(parent);
        style
    }

    pub(crate) fn inherit_from(&mut self, parent: &ComputedStyle) {
        macro_rules! copy {
            ($($field:ident)*) => { $(self.$field = parent.$field.clone();)* };
        }
        copy!(color font_family font_size font_weight italic line_height letter_spacing text_align text_transform
            text_indent white_space break_all break_word list_style list_inside visible cursor untouchable rtl border_spacing
            border_collapse custom decoration svg);
    }

    /// Whether it moves out of the flow, so that nothing makes room for it.
    pub fn is_out_of_flow(&self) -> bool {
        matches!(self.position, Position::Absolute | Position::Fixed)
    }

    pub fn is_float(&self) -> bool {
        self.float != Float::None
    }

    /// Whether it has a mask. Those that are part of the document itself are for shapes only.
    pub fn is_masked(&self) -> bool {
        self.mask_image.iter().any(|i| match i {
            BackgroundImage::None => false,
            BackgroundImage::Url(url) => !url.starts_with('#'),
            BackgroundImage::Gradient(_) => true,
        })
    }

    /// The id of the `<mask>` that a shape has.
    pub fn mask_id(&self) -> Option<String> {
        match self.mask_image.first()? {
            BackgroundImage::Url(url) => crate::svg::fragment(url),
            _ => None,
        }
    }

    pub fn is_positioned(&self) -> bool {
        self.position != Position::Static
    }

    /// Whether it is not drawn where the flow has it, which sorts and holds what is inside.
    pub fn is_moved(&self) -> bool {
        self.moving || !self.transform.is_empty() || self.rotate != 0.0 || self.scale != (1.0, 1.0) || self.translate != (Length::ZERO, Length::ZERO)
    }

    /// How far a box of this size is moved. None if it is also turned or made larger, or about
    /// to be, which is done when it is drawn.
    pub fn shift(&self, width: f32, height: f32) -> Option<(f32, f32)> {
        if self.moving || self.rotate != 0.0 || self.scale != (1.0, 1.0) {
            return None;
        }
        let mut by = (self.translate.0.or_zero(width), self.translate.1.or_zero(height));
        for step in &self.transform {
            let Step::Move(x, y) = step else { return None };
            by = (by.0 + x.or_zero(width), by.1 + y.or_zero(height));
        }
        Some(by)
    }

    pub fn clips(&self) -> bool {
        self.overflow_x != Overflow::Visible || self.overflow_y != Overflow::Visible
    }

    fn make_initial() -> Self {
        let border = Border { width: 0.0, style: BorderStyle::None, color: Color::BLACK };
        Self {
            color: Color::BLACK,
            font_family: Rc::from(["serif".to_string()]),
            font_size: 16.0,
            font_weight: 400,
            italic: false,
            line_height: LineHeight::Normal,
            letter_spacing: 0.0,
            text_align: TextAlign::Start,
            text_transform: TextTransform::None,
            text_indent: Length::ZERO,
            white_space: WhiteSpace::Normal,
            break_all: false,
            break_word: false,
            list_style: ListStyle::Disc,
            list_inside: false,
            visible: true,
            cursor: Cursor::Auto,
            untouchable: false,
            rtl: false,
            border_spacing: 0.0,
            border_collapse: false,
            custom: Custom::default(),
            decoration: Decoration::default(),
            svg: Rc::default(),
            display: Display::Inline,
            list_item: false,
            flow_root: false,
            position: Position::Static,
            inset: Sides::all(Length::Auto),
            z_index: None,
            ranked: false,
            width: Length::Auto,
            height: Length::Auto,
            min_width: Length::Auto,
            min_height: Length::Auto,
            max_width: Length::Auto,
            max_height: Length::Auto,
            aspect_ratio: None,
            border_box: false,
            margin: Sides::all(Length::ZERO),
            padding: Sides::all(Length::ZERO),
            border: Sides::all(border),
            radius: std::array::from_fn(|_| Length::ZERO),
            plain: false,
            overflow_x: Overflow::Visible,
            overflow_y: Overflow::Visible,
            background_color: Color::TRANSPARENT,
            background_image: Vec::new(),
            background_size: Vec::new(),
            background_position: Vec::new(),
            background_repeat: Vec::new(),
            shadows: Vec::new(),
            opacity: 1.0,
            translate: (Length::ZERO, Length::ZERO),
            rotate: 0.0,
            scale: (1.0, 1.0),
            transition: None,
            animation: None,
            moving: false,
            vertical_align: VerticalAlign::Baseline,
            float: Float::None,
            clear: Clear::None,
            container: ContainerType::Normal,
            container_names: Vec::new(),
            object_fit: ObjectFit::Fill,
            mask_image: Vec::new(),
            mask_size: Vec::new(),
            mask_position: Vec::new(),
            mask_repeat: Vec::new(),
            given: Given::default(),
            stop_color: Color::BLACK,
            stop_opacity: 1.0,
            clip_path: None,
            transform: Vec::new(),
            transform_origin: None,
            fixed_stroke: false,
            content: None,
            ellipsis: false,
            old_box: false,
            old_box_down: false,
            line_clamp: None,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Length::Auto,
            order: 0,
            justify_content: Align::Auto,
            align_content: Align::Auto,
            align_items: Align::Auto,
            align_self: Align::Auto,
            justify_items: Align::Auto,
            justify_self: Align::Auto,
            row_gap: Length::ZERO,
            column_gap: Length::ZERO,
            grid_columns: Tracks::default(),
            grid_rows: Tracks::default(),
            grid_auto_columns: Vec::new(),
            grid_auto_rows: Vec::new(),
            grid_areas: Vec::new(),
            grid_flow_column: false,
            grid_dense: false,
            column_start: GridLine::Auto,
            column_end: GridLine::Auto,
            row_start: GridLine::Auto,
            row_end: GridLine::Auto,
        }
    }
}
