//! Sets the properties of a style from the tokens of a declaration.
//!
//! A value that can't be understood leaves the style as it was, so the declaration before it
//! stays in force. That is how CSS wants pages to offer newer values next to older ones.

use dust_html::Element;

use crate::color::Color;
use crate::style::*;
use crate::token::{Token, closing, components, function, split_commas, trim};
use crate::value::{Length, Units};

pub(crate) struct Context<'a> {
    pub parent: &'a ComputedStyle,
    /// The font size of the root element.
    pub rem: f32,
    pub width: f32,
    pub height: f32,
    /// For `attr()`.
    pub element: Option<&'a Element>,
}

/// Whether `name: value` is something [`apply`] knows; for `@supports`.
pub(crate) fn is_supported(tokens: &[Token]) -> bool {
    let Some((Token::Ident(name), rest)) = tokens.split_first() else { return false };
    let Some((Token::Colon, value)) = trim(rest).split_first() else { return false };
    if name.starts_with("--") {
        return true;
    }
    let parent = ComputedStyle::initial();
    let cx = Context { parent: &parent, rem: 16.0, width: 1000.0, height: 1000.0, element: None };
    apply(&mut parent.clone(), &name.to_ascii_lowercase(), trim(value), &cx).is_some()
}

/// Properties that others depend on: `em` needs the font size, `currentcolor` the color, and
/// `margin-inline-start` the direction.
pub(crate) fn comes_first(name: &str) -> bool {
    matches!(name, "font" | "font-size" | "color" | "direction" | "all")
}

/// The one identifier that is the whole value, in lower case.
pub(crate) fn keyword(value: &[Token]) -> Option<String> {
    match value {
        [Token::Ident(name)] => Some(name.to_ascii_lowercase()),
        _ => None,
    }
}

/// A `font` that stands alone, as scripts give it for drawing.
pub fn read_font(text: &str) -> Option<ComputedStyle> {
    let tokens = crate::tokenize(text);
    let value = trim(&tokens);
    if matches!(keyword(value).as_deref(), Some("inherit" | "initial" | "unset" | "revert" | "revert-layer")) {
        return None;
    }
    let parent = ComputedStyle { font_size: 10.0, ..ComputedStyle::initial() };
    let mut style = parent.clone();
    let cx = Context { parent: &parent, rem: 16.0, width: 1000.0, height: 1000.0, element: None };
    apply(&mut style, "font", value, &cx)?;
    Some(style)
}

pub(crate) fn apply(style: &mut ComputedStyle, name: &str, value: &[Token], cx: &Context) -> Option<()> {
    set(style, name, value, cx)?;
    match keyword(value).as_deref() {
        Some("inherit" | "unset") => style.given.drop(name),
        _ => style.given.note(name),
    }
    Some(())
}

fn set(style: &mut ComputedStyle, name: &str, value: &[Token], cx: &Context) -> Option<()> {
    let word = keyword(value);
    let word = word.as_deref().unwrap_or("");
    if name == "all" {
        // Custom properties and the direction are not part of "all".
        let (custom, rtl) = (style.custom.clone(), style.rtl);
        *style = match word {
            "initial" => ComputedStyle::initial(),
            "unset" => ComputedStyle::inheriting(cx.parent),
            "inherit" => cx.parent.clone(),
            _ => return None,
        };
        (style.custom, style.rtl) = (custom, rtl);
        return Some(());
    }
    match word {
        "inherit" => return copy(style, name, cx.parent),
        "initial" => return copy(style, name, &ComputedStyle::initial()),
        "unset" => return copy(style, name, &ComputedStyle::inheriting(cx.parent)),
        "revert" | "revert-layer" => return None,
        _ => {}
    }

    let em = if matches!(name, "font-size" | "font") { cx.parent.font_size } else { style.font_size };
    let units = Units { em, rem: cx.rem, width: cx.width, height: cx.height };
    let parts = components(value);
    let single = || (parts.len() == 1).then(|| parts[0]);
    let length = || units.length(single()?);
    let length_or_auto = || if word == "auto" { Some(Length::Auto) } else { length() };
    let size = || match word {
        "auto" | "none" => Some(Length::Auto),
        "min-content" => Some(Length::MinContent),
        "max-content" => Some(Length::MaxContent),
        "fit-content" | "-moz-fit-content" => Some(Length::FitContent),
        "stretch" | "-webkit-fill-available" => Some(Length::Percent(100.0)),
        _ => length().map(|l| match l {
            Length::Px(px) => Length::Px(px.max(0.0)),
            other => other,
        }),
    };
    let color = || Color::parse(single()?, style.color);
    let number = || units.number(single()?);

    match name {
        "display" => {
            let words: Vec<String> = parts.iter().filter_map(|p| keyword(p)).collect();
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            let (mut item, mut root) = (false, false);
            let display = match words.as_slice() {
                ["none"] => Display::None,
                ["contents"] => Display::Contents,
                ["block"] | ["block", "flow"] => Display::Block,
                ["flow-root"] | ["block", "flow-root"] => {
                    root = true;
                    Display::Block
                }
                ["list-item"] => {
                    item = true;
                    Display::Block
                }
                ["inline"] | ["inline", "flow"] => Display::Inline,
                ["inline-block"] | ["inline", "flow-root"] => Display::InlineBlock,
                ["flex" | "-webkit-flex" | "-ms-flexbox" | "-webkit-box"] | ["block", "flex"] => Display::Flex,
                ["-webkit-inline-box"] => Display::InlineFlex,
                ["inline-flex" | "-webkit-inline-flex"] | ["inline", "flex"] => Display::InlineFlex,
                ["grid"] | ["block", "grid"] => Display::Grid,
                ["inline-grid"] | ["inline", "grid"] => Display::InlineGrid,
                ["table"] => Display::Table,
                ["inline-table"] => Display::InlineTable,
                ["table-row-group" | "table-header-group" | "table-footer-group"] => Display::TableRowGroup,
                ["table-row"] => Display::TableRow,
                ["table-cell"] => Display::TableCell,
                ["table-caption"] => Display::TableCaption,
                ["table-column" | "table-column-group"] => Display::TableColumn,
                _ => return None,
            };
            (style.display, style.list_item, style.flow_root) = (display, item, root);
            style.old_box = matches!(word, "-webkit-box" | "-webkit-inline-box");
        }
        "position" => {
            style.position = match word {
                "static" => Position::Static,
                "relative" => Position::Relative,
                "absolute" => Position::Absolute,
                "fixed" => Position::Fixed,
                "sticky" | "-webkit-sticky" => Position::Sticky,
                _ => return None,
            }
        }
        "z-index" => style.z_index = if word == "auto" { None } else { Some(number()? as i32) },
        "top" => style.inset.top = length_or_auto()?,
        "right" => style.inset.right = length_or_auto()?,
        "bottom" => style.inset.bottom = length_or_auto()?,
        "left" => style.inset.left = length_or_auto()?,
        "inset" => style.inset = sides(&parts, |p| auto_or(p, &units))?,
        "margin" => style.margin = sides(&parts, |p| auto_or(p, &units))?,
        "padding" => style.padding = sides(&parts, |p| units.length(p))?,
        "margin-top" | "margin-block-start" => style.margin.top = length_or_auto()?,
        "margin-right" => style.margin.right = length_or_auto()?,
        "margin-bottom" | "margin-block-end" => style.margin.bottom = length_or_auto()?,
        "margin-left" => style.margin.left = length_or_auto()?,
        "padding-top" | "padding-block-start" => style.padding.top = length()?,
        "padding-right" => style.padding.right = length()?,
        "padding-bottom" | "padding-block-end" => style.padding.bottom = length()?,
        "padding-left" => style.padding.left = length()?,
        "inset-block-start" => style.inset.top = length_or_auto()?,
        "inset-block-end" => style.inset.bottom = length_or_auto()?,
        "margin-block" => (style.margin.top, style.margin.bottom) = pair(&parts, |p| auto_or(p, &units))?,
        "padding-block" => (style.padding.top, style.padding.bottom) = pair(&parts, |p| units.length(p))?,
        "inset-block" => (style.inset.top, style.inset.bottom) = pair(&parts, |p| auto_or(p, &units))?,
        "margin-inline" | "padding-inline" | "inset-inline" => {
            let (start, end) = pair(&parts, |p| if name == "padding-inline" { units.length(p) } else { auto_or(p, &units) })?;
            let (left, right) = if style.rtl { (end, start) } else { (start, end) };
            let target = inline_target(style, name);
            (target.left, target.right) = (left, right);
        }
        "margin-inline-start" | "padding-inline-start" | "inset-inline-start" | "margin-inline-end"
        | "padding-inline-end" | "inset-inline-end" => {
            let value = if name.starts_with("padding") { length()? } else { length_or_auto()? };
            let left = name.ends_with("start") != style.rtl;
            let target = inline_target(style, name);
            *(if left { &mut target.left } else { &mut target.right }) = value;
        }

        "width" | "inline-size" => style.width = size()?,
        "height" | "block-size" => style.height = size()?,
        "min-width" | "min-inline-size" => style.min_width = size()?,
        "min-height" | "min-block-size" => style.min_height = size()?,
        "max-width" | "max-inline-size" => style.max_width = size()?,
        "max-height" | "max-block-size" => style.max_height = size()?,
        "aspect-ratio" => {
            style.aspect_ratio = match parts.iter().filter(|p| !p[0].is_ident("auto")).copied().collect::<Vec<_>>().as_slice() {
                [] => None,
                [one] => Some(units.number(one)?),
                [w, [Token::Delim('/')], h] => Some(units.number(w)? / units.number(h)?),
                _ => return None,
            }
            .filter(|r| r.is_finite() && *r > 0.0)
        }
        "box-sizing" => {
            style.border_box = match word {
                "border-box" => true,
                "content-box" => false,
                _ => return None,
            }
        }
        "overflow" => {
            let (x, y) = pair(&parts, |p| overflow(&keyword(p)?))?;
            (style.overflow_x, style.overflow_y) = (x, y);
        }
        "appearance" | "-webkit-appearance" | "-moz-appearance" => style.plain = word == "none",
        "overflow-x" => style.overflow_x = overflow(word)?,
        "overflow-y" => style.overflow_y = overflow(word)?,

        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" | "border-block" | "border-inline"
        | "border-inline-start" | "border-inline-end" | "border-block-start" | "border-block-end" => {
            let border = border(&parts, &units, style.color)?;
            for side in border_sides(style, name) {
                *side = border;
            }
        }
        "border-width" => {
            let widths = sides(&parts, |p| border_width(p, &units))?;
            style.border.top.width = widths.top;
            style.border.right.width = widths.right;
            style.border.bottom.width = widths.bottom;
            style.border.left.width = widths.left;
        }
        "border-style" => {
            let styles = sides(&parts, |p| border_style(&keyword(p)?))?;
            style.border.top.style = styles.top;
            style.border.right.style = styles.right;
            style.border.bottom.style = styles.bottom;
            style.border.left.style = styles.left;
        }
        "border-color" => {
            let current = style.color;
            let colors = sides(&parts, |p| Color::parse(p, current))?;
            style.border.top.color = colors.top;
            style.border.right.color = colors.right;
            style.border.bottom.color = colors.bottom;
            style.border.left.color = colors.left;
        }
        _ if name.starts_with("border-") && name.ends_with("-width") => {
            let width = border_width(single()?, &units)?;
            border_sides(style, name.strip_suffix("-width")?).into_iter().for_each(|b| b.width = width);
        }
        _ if name.starts_with("border-") && name.ends_with("-style") => {
            let line = border_style(word)?;
            border_sides(style, name.strip_suffix("-style")?).into_iter().for_each(|b| b.style = line);
        }
        _ if name.starts_with("border-") && name.ends_with("-color") => {
            let color = color()?;
            border_sides(style, name.strip_suffix("-color")?).into_iter().for_each(|b| b.color = color);
        }
        "border-radius" | "-webkit-border-radius" => {
            // Elliptic corners ("10px / 20px") get the first radius.
            let first: Vec<_> = parts.iter().take_while(|p| p[0] != Token::Delim('/')).copied().collect();
            let r = sides(&first, |p| units.length(p))?;
            style.radius = [r.top, r.right, r.bottom, r.left];
        }
        "border-top-left-radius" => style.radius[0] = units.length(parts.first()?)?,
        "border-top-right-radius" => style.radius[1] = units.length(parts.first()?)?,
        "border-bottom-right-radius" => style.radius[2] = units.length(parts.first()?)?,
        "border-bottom-left-radius" => style.radius[3] = units.length(parts.first()?)?,
        "border-spacing" => style.border_spacing = units.absolute(parts.first()?)?,
        "border-collapse" => style.border_collapse = word == "collapse",

        "color" => style.color = Color::parse(single()?, cx.parent.color)?,
        "opacity" => {
            style.opacity = match value {
                [Token::Percent(p)] => p / 100.0,
                _ => number()?,
            }
            .clamp(0.0, 1.0)
        }
        "visibility" => {
            style.visible = match word {
                "visible" => true,
                "hidden" | "collapse" => false,
                _ => return None,
            }
        }
        "background-color" => style.background_color = color()?,
        "background" => background(style, value, &units)?,
        "background-image" => {
            style.background_image = split_commas(value).into_iter().map(|v| image(v, &units, style.color)).collect::<Option<_>>()?;
        }
        "background-size" => {
            style.background_size = split_commas(value).into_iter().map(|v| background_size(&components(v), &units)).collect::<Option<_>>()?;
        }
        "background-position" => {
            style.background_position =
                split_commas(value).into_iter().map(|v| background_position(&components(v), &units)).collect::<Option<_>>()?;
        }
        "background-repeat" => {
            style.background_repeat = split_commas(value).into_iter().map(|v| background_repeat(&components(v))).collect::<Option<_>>()?;
        }
        "box-shadow" => {
            if word == "none" {
                style.shadows = Vec::new();
                return Some(());
            }
            let mut shadows = Vec::new();
            for one in split_commas(value) {
                let parts = components(one);
                let lengths: Vec<f32> = parts.iter().filter_map(|p| units.absolute(p)).collect();
                let color = parts.iter().find_map(|p| Color::parse(p, style.color)).unwrap_or(style.color);
                let [x, y, more @ ..] = lengths.as_slice() else { return None };
                let blur = more.first().copied().unwrap_or(0.0).max(0.0);
                let spread = more.get(1).copied().unwrap_or(0.0);
                if !parts.iter().any(|p| p[0].is_ident("inset")) && color.a > 0 {
                    shadows.push(Shadow { x: *x, y: *y, blur, spread, color });
                }
            }
            style.shadows = shadows;
        }
        _ if name.starts_with("transition") => crate::motion::set(&mut style.transition, name, value)?,
        _ if name.starts_with("animation") => crate::motion::set(&mut style.animation, name, value)?,
        "transform" => style.transform = if word == "none" { Vec::new() } else { crate::svg::steps(value, &units)? },
        "rotate" => {
            style.rotate = match parts.as_slice() {
                _ if word == "none" => 0.0,
                [angle] => crate::svg::degrees(angle)?,
                [axis, angle] if axis[0].is_ident("z") => crate::svg::degrees(angle)?,
                _ => return None,
            }
        }
        "scale" => {
            let number = |part: &&[Token]| match part {
                [Token::Number(n)] => Some(*n),
                [Token::Percent(p)] => Some(p / 100.0),
                _ => None,
            };
            style.scale = if word == "none" {
                (1.0, 1.0)
            } else {
                let x = number(parts.first()?)?;
                (x, parts.get(1).map_or(Some(x), number)?)
            }
        }
        "translate" => {
            style.translate = if word == "none" {
                (Length::ZERO, Length::ZERO)
            } else {
                (units.length(parts.first()?)?, parts.get(1).map_or(Some(Length::ZERO), |p| units.length(p))?)
            }
        }

        "font" => font(style, &parts, value, &units, cx)?,
        "font-size" => style.font_size = font_size(single()?, &units, cx.parent.font_size)?,
        "font-family" => style.font_family = families(value)?,
        "font-weight" => style.font_weight = font_weight(single()?, cx.parent.font_weight)?,
        "font-style" => style.italic = matches!(keyword(parts.first()?)?.as_str(), "italic" | "oblique"),
        "line-height" => style.line_height = line_height(single()?, &units)?,
        "letter-spacing" => style.letter_spacing = if word == "normal" { 0.0 } else { units.absolute(single()?)? },
        "text-align" => {
            style.text_align = match word {
                "start" => TextAlign::Start,
                "end" => TextAlign::End,
                "left" | "-webkit-left" => TextAlign::Left,
                "center" | "-webkit-center" => TextAlign::Center,
                "right" | "-webkit-right" => TextAlign::Right,
                "justify" => TextAlign::Justify,
                _ => return None,
            }
        }
        "text-transform" => {
            style.text_transform = match word {
                "none" => TextTransform::None,
                "uppercase" => TextTransform::Uppercase,
                "lowercase" => TextTransform::Lowercase,
                "capitalize" => TextTransform::Capitalize,
                _ => return None,
            }
        }
        "text-indent" => style.text_indent = units.length(parts.first()?)?,
        "text-decoration" | "text-decoration-line" => {
            // What the parent draws goes on through its children, whatever they say.
            let mut line = cx.parent.decoration;
            for part in &parts {
                match keyword(part).as_deref() {
                    Some("underline") => line.underline = true,
                    Some("overline") => line.overline = true,
                    Some("line-through") => line.line_through = true,
                    _ => {
                        if let Some(color) = Color::parse(part, style.color) {
                            line.color = Some(color);
                        }
                    }
                }
            }
            style.decoration = line;
        }
        "text-decoration-color" => style.decoration.color = Some(color()?),
        "text-overflow" => style.ellipsis = word == "ellipsis",
        "-webkit-box-orient" => style.old_box_down = matches!(word, "vertical" | "block-axis"),
        "-webkit-line-clamp" => {
            style.line_clamp = match word {
                "none" => None,
                _ => Some(number()? as u32).filter(|&n| n > 0),
            }
        }
        "white-space" => {
            style.white_space = match word {
                "normal" => WhiteSpace::Normal,
                "nowrap" => WhiteSpace::NoWrap,
                "pre" => WhiteSpace::Pre,
                "pre-wrap" | "break-spaces" => WhiteSpace::PreWrap,
                "pre-line" => WhiteSpace::PreLine,
                _ => return None,
            }
        }
        "text-wrap" | "text-wrap-mode" => {
            style.white_space = match (word, style.white_space) {
                ("nowrap", WhiteSpace::PreWrap | WhiteSpace::PreLine) => WhiteSpace::Pre,
                ("nowrap", WhiteSpace::Normal) => WhiteSpace::NoWrap,
                ("wrap" | "balance" | "pretty" | "stable", WhiteSpace::NoWrap) => WhiteSpace::Normal,
                (_, same) => same,
            }
        }
        "word-break" => {
            style.break_all = word == "break-all";
            style.break_word |= word == "break-word";
        }
        "overflow-wrap" | "word-wrap" => style.break_word = matches!(word, "break-word" | "anywhere"),
        "vertical-align" => {
            style.vertical_align = match word {
                "baseline" => VerticalAlign::Baseline,
                "top" | "text-top" => VerticalAlign::Top,
                "middle" => VerticalAlign::Middle,
                "bottom" | "text-bottom" => VerticalAlign::Bottom,
                "sub" => VerticalAlign::Sub,
                "super" => VerticalAlign::Super,
                _ => VerticalAlign::Px(length()?.or_zero(style.font_size * 1.2)),
            }
        }
        "direction" => {
            style.rtl = match word {
                "rtl" => true,
                "ltr" => false,
                _ => return None,
            }
        }
        "list-style" | "list-style-type" => {
            let mut found = None;
            for part in &parts {
                match part {
                    [Token::Str(text)] => found = Some(ListStyle::Text(text.clone())),
                    _ => match keyword(part).as_deref() {
                        Some("inside") => style.list_inside = true,
                        Some("outside") => style.list_inside = false,
                        Some(name) => found = found.or(list_style(name)),
                        None => {}
                    },
                }
            }
            if let Some(found) = found {
                style.list_style = found;
            }
        }
        "list-style-position" => style.list_inside = word == "inside",
        "pointer-events" => style.untouchable = keyword(value)? == "none",
        "cursor" => {
            style.cursor = match keyword(split_commas(value).last()?)?.as_str() {
                "auto" => Cursor::Auto,
                "pointer" => Cursor::Pointer,
                "text" | "vertical-text" => Cursor::Text,
                "move" | "grab" | "grabbing" | "all-scroll" => Cursor::Move,
                "not-allowed" | "no-drop" => Cursor::NotAllowed,
                "wait" | "progress" => Cursor::Wait,
                "help" => Cursor::Help,
                "crosshair" => Cursor::Crosshair,
                _ => Cursor::Default,
            }
        }
        "content" => style.content = content(value, cx),
        "mask" | "-webkit-mask" => {
            let mut read = ComputedStyle::initial();
            read.color = style.color;
            background(&mut read, value, &units)?;
            (style.mask_image, style.mask_size) = (read.background_image, read.background_size);
            (style.mask_position, style.mask_repeat) = (read.background_position, read.background_repeat);
        }
        "mask-image" | "-webkit-mask-image" => {
            style.mask_image = split_commas(value).into_iter().map(|v| image(v, &units, style.color)).collect::<Option<_>>()?;
        }
        "mask-size" | "-webkit-mask-size" => {
            style.mask_size = split_commas(value).into_iter().map(|v| background_size(&components(v), &units)).collect::<Option<_>>()?;
        }
        "mask-position" | "-webkit-mask-position" => {
            style.mask_position =
                split_commas(value).into_iter().map(|v| background_position(&components(v), &units)).collect::<Option<_>>()?;
        }
        "mask-repeat" | "-webkit-mask-repeat" => {
            style.mask_repeat = split_commas(value).into_iter().map(|v| background_repeat(&components(v))).collect::<Option<_>>()?;
        }
        "float" => {
            style.float = match word {
                "none" => Float::None,
                "left" => Float::Left,
                "right" => Float::Right,
                "inline-start" => if style.rtl { Float::Right } else { Float::Left },
                "inline-end" => if style.rtl { Float::Left } else { Float::Right },
                _ => return None,
            }
        }
        "container-type" => style.container = container_type(&parts)?,
        "container-name" => style.container_names = container_names(&parts)?,
        "container" => {
            let slash = parts.iter().position(|p| matches!(p, [Token::Delim('/')]));
            let names = container_names(&parts[..slash.unwrap_or(parts.len())])?;
            style.container = slash.map_or(Some(ContainerType::Normal), |at| container_type(&parts[at + 1..]))?;
            style.container_names = names;
        }
        "clear" => {
            style.clear = match word {
                "none" => Clear::None,
                "both" => Clear::Both,
                "left" => Clear::Left,
                "right" => Clear::Right,
                "inline-start" => if style.rtl { Clear::Right } else { Clear::Left },
                "inline-end" => if style.rtl { Clear::Left } else { Clear::Right },
                _ => return None,
            }
        }
        "object-fit" => {
            style.object_fit = match word {
                "fill" => ObjectFit::Fill,
                "contain" => ObjectFit::Contain,
                "cover" => ObjectFit::Cover,
                "none" => ObjectFit::None,
                "scale-down" => ObjectFit::ScaleDown,
                _ => return None,
            }
        }

        "flex-direction" => style.flex_direction = flex_direction(word)?,
        "flex-wrap" => style.flex_wrap = flex_wrap(word)?,
        "flex-flow" => {
            for part in &parts {
                let word = keyword(part)?;
                match flex_direction(&word) {
                    Some(direction) => style.flex_direction = direction,
                    None => style.flex_wrap = flex_wrap(&word)?,
                }
            }
        }
        "flex" => {
            let (mut grow, mut shrink, mut basis) = (None, None, None);
            match word {
                "none" => (grow, shrink, basis) = (Some(0.0), Some(0.0), Some(Length::Auto)),
                "auto" => (grow, basis) = (Some(1.0), Some(Length::Auto)),
                _ => {
                    for part in &parts {
                        match units.number(part) {
                            Some(n) if grow.is_none() => grow = Some(n),
                            Some(n) if shrink.is_none() => shrink = Some(n),
                            _ => basis = Some(flex_basis(part, &units)?),
                        }
                    }
                }
            }
            style.flex_grow = grow.unwrap_or(1.0).max(0.0);
            style.flex_shrink = shrink.unwrap_or(1.0).max(0.0);
            // Not just 0: in a column without a height of its own, its content counts.
            style.flex_basis = basis.unwrap_or(Length::Percent(0.0));
        }
        "flex-grow" => style.flex_grow = number()?.max(0.0),
        "flex-shrink" => style.flex_shrink = number()?.max(0.0),
        "flex-basis" => style.flex_basis = flex_basis(single()?, &units)?,
        "order" => style.order = number()? as i32,
        "justify-content" => style.justify_content = align(&parts)?,
        "align-content" => style.align_content = align(&parts)?,
        "align-items" => style.align_items = align(&parts)?,
        "align-self" => style.align_self = align(&parts)?,
        "justify-items" => style.justify_items = align(&parts)?,
        "justify-self" => style.justify_self = align(&parts)?,
        "place-content" => (style.align_content, style.justify_content) = pair(&parts, |p| align(&[p]))?,
        "place-items" => (style.align_items, style.justify_items) = pair(&parts, |p| align(&[p]))?,
        "place-self" => (style.align_self, style.justify_self) = pair(&parts, |p| align(&[p]))?,
        "gap" | "grid-gap" => (style.row_gap, style.column_gap) = pair(&parts, |p| gap(p, &units))?,
        "row-gap" | "grid-row-gap" => style.row_gap = gap(single()?, &units)?,
        "column-gap" | "grid-column-gap" => style.column_gap = gap(single()?, &units)?,

        "grid-template-columns" => style.grid_columns = tracks(&parts, &units)?,
        "grid-template-rows" => style.grid_rows = tracks(&parts, &units)?,
        "grid-auto-columns" => style.grid_auto_columns = parts.iter().map(|p| track(p, &units)).collect::<Option<_>>()?,
        "grid-auto-rows" => style.grid_auto_rows = parts.iter().map(|p| track(p, &units)).collect::<Option<_>>()?,
        "grid-template-areas" => style.grid_areas = areas(&parts)?,
        "grid-template" | "grid" => {
            let slash = parts.iter().position(|p| p[0] == Token::Delim('/'));
            let (rows, columns) = parts.split_at(slash.unwrap_or(parts.len()));
            let strings: Vec<&[Token]> = rows.iter().filter(|p| matches!(p, [Token::Str(_)])).copied().collect();
            let columns = if columns.is_empty() { Tracks::default() } else { tracks(&columns[1..], &units)? };
            if word != "none" && !strings.is_empty() {
                // "a a" 40px "b c" 1fr / 1fr 2fr: a row without a size is automatic.
                let mut sizes: Vec<Track> = Vec::new();
                for part in rows {
                    match part {
                        [Token::Str(_)] => sizes.push(Track::AUTO),
                        [Token::Open('['), ..] => {}
                        _ => *sizes.last_mut()? = track(part, &units)?,
                    }
                }
                style.grid_areas = areas(&strings)?;
                style.grid_rows = Tracks { before: sizes, ..Tracks::default() };
            } else {
                style.grid_rows = tracks(rows, &units)?;
                style.grid_areas = Vec::new();
            }
            style.grid_columns = columns;
        }
        "grid-auto-flow" => {
            style.grid_flow_column = parts.iter().any(|p| p[0].is_ident("column"));
            style.grid_dense = parts.iter().any(|p| p[0].is_ident("dense"));
        }
        "grid-column" => (style.column_start, style.column_end) = grid_lines(&parts)?,
        "grid-row" => (style.row_start, style.row_end) = grid_lines(&parts)?,
        "grid-column-start" => style.column_start = grid_line(&parts)?,
        "grid-column-end" => style.column_end = grid_line(&parts)?,
        "grid-row-start" => style.row_start = grid_line(&parts)?,
        "grid-row-end" => style.row_end = grid_line(&parts)?,
        "grid-area" => {
            let lines: Vec<GridLine> = parts.split(|p| p[0] == Token::Delim('/')).map(grid_line).collect::<Option<_>>()?;
            // What is left out is the same name again, or automatic.
            let or = |i: usize, other: usize| {
                lines.get(i).cloned().unwrap_or_else(|| match lines.get(other).or(lines.first()) {
                    Some(name @ GridLine::Name(_)) => name.clone(),
                    _ => GridLine::Auto,
                })
            };
            (style.row_start, style.column_start, style.row_end, style.column_end) = (or(0, 0), or(1, 0), or(2, 0), or(3, 1));
        }
        _ => return crate::svg::apply(style, name, word, value, &units),
    }
    Some(())
}

/// Takes over a property from another style, for `inherit`, `initial` and `unset`.
pub(crate) fn copy(style: &mut ComputedStyle, name: &str, from: &ComputedStyle) -> Option<()> {
    macro_rules! copy {
        ($($($part:ident).+),*) => {{ $(style.$($part).+ = from.$($part).+.clone();)* }};
    }
    match name {
        "color" => copy!(color),
        "font" => copy!(font_family, font_size, font_weight, italic, line_height),
        "font-family" => copy!(font_family),
        "font-size" => copy!(font_size),
        "font-weight" => copy!(font_weight),
        "font-style" => copy!(italic),
        "line-height" => copy!(line_height),
        "letter-spacing" => copy!(letter_spacing),
        "text-align" => copy!(text_align),
        "text-transform" => copy!(text_transform),
        "text-indent" => copy!(text_indent),
        "text-decoration" | "text-decoration-line" => copy!(decoration),
        "white-space" => copy!(white_space),
        "word-break" => copy!(break_all),
        "overflow-wrap" | "word-wrap" => copy!(break_word),
        "list-style" | "list-style-type" => copy!(list_style, list_inside),
        "visibility" => copy!(visible),
        "cursor" => copy!(cursor),
        "pointer-events" => copy!(untouchable),
        "direction" => copy!(rtl),
        "display" => copy!(display, list_item, flow_root, old_box),
        "position" => copy!(position),
        "inset" => copy!(inset),
        "top" => copy!(inset.top),
        "right" => copy!(inset.right),
        "bottom" => copy!(inset.bottom),
        "left" => copy!(inset.left),
        "z-index" => copy!(z_index),
        "width" => copy!(width),
        "height" => copy!(height),
        "min-width" => copy!(min_width),
        "min-height" => copy!(min_height),
        "max-width" => copy!(max_width),
        "max-height" => copy!(max_height),
        "aspect-ratio" => copy!(aspect_ratio),
        "box-sizing" => copy!(border_box),
        "margin" => copy!(margin),
        "margin-top" => copy!(margin.top),
        "margin-right" => copy!(margin.right),
        "margin-bottom" => copy!(margin.bottom),
        "margin-left" => copy!(margin.left),
        "padding" => copy!(padding),
        "padding-top" => copy!(padding.top),
        "padding-right" => copy!(padding.right),
        "padding-bottom" => copy!(padding.bottom),
        "padding-left" => copy!(padding.left),
        "border" => copy!(border),
        "border-top" => copy!(border.top),
        "border-right" => copy!(border.right),
        "border-bottom" => copy!(border.bottom),
        "border-left" => copy!(border.left),
        "border-color" => copy!(border.top.color, border.right.color, border.bottom.color, border.left.color),
        "border-width" => copy!(border.top.width, border.right.width, border.bottom.width, border.left.width),
        "border-radius" => copy!(radius),
        "appearance" => copy!(plain),
        "overflow" => copy!(overflow_x, overflow_y),
        "-webkit-box-orient" => copy!(old_box_down),
        "-webkit-line-clamp" => copy!(line_clamp),
        "background" => copy!(background_color, background_image, background_size, background_position, background_repeat),
        "background-color" => copy!(background_color),
        "background-image" => copy!(background_image),
        "box-shadow" => copy!(shadows),
        "opacity" => copy!(opacity),
        "float" => copy!(float),
        "clear" => copy!(clear),
        "container-type" => copy!(container),
        "container-name" => copy!(container_names),
        "container" => copy!(container, container_names),
        _ if name.starts_with("transition") => copy!(transition),
        _ if name.starts_with("animation") => copy!(animation),
        "transform" => copy!(transform),
        "translate" => copy!(translate),
        "rotate" => copy!(rotate),
        "scale" => copy!(scale),
        "transform-origin" => copy!(transform_origin),
        "mask" | "-webkit-mask" | "mask-image" | "-webkit-mask-image" => copy!(mask_image, mask_size, mask_position, mask_repeat),
        "clip-path" => copy!(clip_path),
        "stop-color" => copy!(stop_color),
        "stop-opacity" => copy!(stop_opacity),
        "vertical-align" => copy!(vertical_align),
        "content" => copy!(content),
        "flex" => copy!(flex_grow, flex_shrink, flex_basis),
        "flex-grow" => copy!(flex_grow),
        "flex-shrink" => copy!(flex_shrink),
        "flex-basis" => copy!(flex_basis),
        "flex-direction" => copy!(flex_direction),
        "flex-wrap" => copy!(flex_wrap),
        "order" => copy!(order),
        "justify-content" => copy!(justify_content),
        "align-content" => copy!(align_content),
        "align-items" => copy!(align_items),
        "align-self" => copy!(align_self),
        "gap" => copy!(row_gap, column_gap),
        "grid-template-columns" => copy!(grid_columns),
        "grid-template-rows" => copy!(grid_rows),
        "grid-template-areas" => copy!(grid_areas),
        "grid-column" => copy!(column_start, column_end),
        "grid-row" => copy!(row_start, row_end),
        "grid-area" => copy!(column_start, column_end, row_start, row_end),
        _ => return std::rc::Rc::make_mut(&mut style.svg).copy(name, &from.svg),
    }
    Some(())
}

fn container_type(parts: &[&[Token]]) -> Option<ContainerType> {
    let mut kind = None;
    for part in parts {
        let [Token::Ident(word)] = part else { return None };
        match word.to_ascii_lowercase().as_str() {
            "normal" | "scroll-state" => kind = kind.or(Some(ContainerType::Normal)),
            "inline-size" => kind = Some(ContainerType::InlineSize),
            "size" => kind = Some(ContainerType::Size),
            _ => return None,
        }
    }
    kind
}

fn container_names(parts: &[&[Token]]) -> Option<Vec<String>> {
    match parts {
        [] => None,
        [[word]] if word.is_ident("none") => Some(Vec::new()),
        _ => parts.iter().map(|p| if let [Token::Ident(name)] = p { Some(name.clone()) } else { None }).collect(),
    }
}

/// One to four values for the sides, in the order top, right, bottom, left.
fn sides<T: Clone>(parts: &[&[Token]], read: impl Fn(&[Token]) -> Option<T>) -> Option<Sides<T>> {
    let values: Vec<T> = parts.iter().map(|p| read(p)).collect::<Option<_>>()?;
    let at = |i: usize, or: usize| values.get(i).or(values.get(or)).or(values.first()).cloned();
    if values.len() > 4 {
        return None;
    }
    Some(Sides { top: at(0, 0)?, right: at(1, 0)?, bottom: at(2, 0)?, left: at(3, 1)? })
}

/// One or two values; one counts for both.
fn pair<T: Clone>(parts: &[&[Token]], read: impl Fn(&[Token]) -> Option<T>) -> Option<(T, T)> {
    match parts {
        [one] => read(one).map(|v| (v.clone(), v)),
        [a, b] => Some((read(a)?, read(b)?)),
        _ => None,
    }
}

fn auto_or(part: &[Token], units: &Units) -> Option<Length> {
    if part[0].is_ident("auto") { Some(Length::Auto) } else { units.length(part) }
}

fn inline_target<'a>(style: &'a mut ComputedStyle, name: &str) -> &'a mut Sides<Length> {
    match name.split('-').next() {
        Some("margin") => &mut style.margin,
        Some("padding") => &mut style.padding,
        _ => &mut style.inset,
    }
}

fn overflow(word: &str) -> Option<Overflow> {
    Some(match word {
        "visible" => Overflow::Visible,
        "hidden" | "clip" => Overflow::Hidden,
        "auto" | "scroll" | "overlay" => Overflow::Scroll,
        _ => return None,
    })
}

fn border_sides<'a>(style: &'a mut ComputedStyle, name: &str) -> Vec<&'a mut Border> {
    let (start_left, border) = (!style.rtl, &mut style.border);
    match name {
        "border" => vec![&mut border.top, &mut border.right, &mut border.bottom, &mut border.left],
        "border-top" | "border-block-start" => vec![&mut border.top],
        "border-right" => vec![&mut border.right],
        "border-bottom" | "border-block-end" => vec![&mut border.bottom],
        "border-left" => vec![&mut border.left],
        "border-block" => vec![&mut border.top, &mut border.bottom],
        "border-inline" => vec![&mut border.left, &mut border.right],
        "border-inline-start" => vec![if start_left { &mut border.left } else { &mut border.right }],
        "border-inline-end" => vec![if start_left { &mut border.right } else { &mut border.left }],
        _ => Vec::new(),
    }
}

fn border_width(part: &[Token], units: &Units) -> Option<f32> {
    match keyword(part).as_deref() {
        Some("thin") => Some(1.0),
        Some("medium") => Some(3.0),
        Some("thick") => Some(5.0),
        _ => units.absolute(part).filter(|w| *w >= 0.0),
    }
}

fn border_style(word: &str) -> Option<BorderStyle> {
    Some(match word {
        "none" | "hidden" => BorderStyle::None,
        "solid" | "inset" | "outset" | "groove" | "ridge" => BorderStyle::Solid,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        "double" => BorderStyle::Double,
        _ => return None,
    })
}

fn border(parts: &[&[Token]], units: &Units, current: Color) -> Option<Border> {
    let mut border = Border { width: 3.0, style: BorderStyle::None, color: current };
    for part in parts {
        if let Some(width) = border_width(part, units) {
            border.width = width;
        } else if let Some(style) = keyword(part).and_then(|w| border_style(&w)) {
            border.style = style;
        } else {
            border.color = Color::parse(part, current)?;
        }
    }
    Some(border)
}

fn background(style: &mut ComputedStyle, value: &[Token], units: &Units) -> Option<()> {
    let mut color = Color::TRANSPARENT;
    let (mut images, mut sizes, mut positions, mut repeats) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for layer in split_commas(value) {
        let mut found = BackgroundImage::None;
        let mut size = BackgroundSize::Size(Length::Auto, Length::Auto);
        let mut repeat = Vec::new();
        let mut position = Vec::new();
        let parts = components(layer);
        let mut at = 0;
        while at < parts.len() {
            let part = parts[at];
            at += 1;
            if let Some(read) = image(part, units, style.color) {
                found = read;
            } else if part[0] == Token::Delim('/') {
                let end = (at..parts.len().min(at + 2)).take_while(|&i| background_size(&parts[i..=i], units).is_some()).count();
                size = background_size(&parts[at..at + end], units)?;
                at += end;
            } else if background_repeat(&[part]).is_some() {
                repeat.push(part);
            } else if background_position(&[part], units).is_some() {
                position.push(part);
            } else if let Some(read) = Color::parse(part, style.color) {
                color = read;
            } else if !matches!(keyword(part)?.as_str(), "scroll" | "fixed" | "local" | "border-box" | "padding-box" | "content-box" | "text"
                | "no-clip" | "add" | "subtract" | "intersect" | "exclude" | "match-source" | "alpha" | "luminance") {
                return None;
            }
        }
        images.push(found);
        sizes.push(size);
        positions.push(if position.is_empty() { (Length::ZERO, Length::ZERO) } else { background_position(&position, units)? });
        repeats.push(if repeat.is_empty() { (true, true) } else { background_repeat(&repeat)? });
    }
    style.background_color = color;
    style.background_image = images;
    style.background_size = sizes;
    style.background_position = positions;
    style.background_repeat = repeats;
    Some(())
}

fn image(value: &[Token], units: &Units, current: Color) -> Option<BackgroundImage> {
    match value {
        [Token::Ident(name)] if name.eq_ignore_ascii_case("none") => return Some(BackgroundImage::None),
        [Token::Url(url)] => return Some(BackgroundImage::Url(url.clone())),
        _ => {}
    }
    let (name, args) = function(value)?;
    if matches!(name, "image-set" | "-webkit-image-set") {
        return image(components(split_commas(args).first()?).first()?, units, current);
    }
    let (repeating, name) = match name.strip_prefix("repeating-") {
        Some(name) => (true, name),
        None => (false, name),
    };
    let mut args = split_commas(args);
    let shape = match name {
        "linear-gradient" | "-webkit-linear-gradient" => {
            let first = components(args.first()?);
            let shape = match first.as_slice() {
                [[Token::Dimension(n, unit)]] => match unit.as_str() {
                    "deg" => Some(GradientShape::Angle(*n)),
                    "turn" => Some(GradientShape::Angle(n * 360.0)),
                    "rad" => Some(GradientShape::Angle(n.to_degrees())),
                    _ => None,
                },
                [[to], sides @ ..] if to.is_ident("to") => {
                    let has = |w: &str| sides.iter().any(|s| s[0].is_ident(w));
                    let x = has("right") as i32 - has("left") as i32;
                    let y = has("bottom") as i32 - has("top") as i32;
                    Some(match (x, y) {
                        (0, -1) => GradientShape::Angle(0.0),
                        (1, 0) => GradientShape::Angle(90.0),
                        (0, 1) => GradientShape::Angle(180.0),
                        (-1, 0) => GradientShape::Angle(270.0),
                        _ => GradientShape::Corner(x as f32, y as f32),
                    })
                }
                _ => None,
            };
            if shape.is_some() {
                args.remove(0);
            }
            shape.unwrap_or(GradientShape::Angle(180.0))
        }
        "radial-gradient" => {
            // The shape and place, if there are any, are taken as "farthest-corner at center".
            if Color::parse(components(args.first()?).first()?, current).is_none() {
                args.remove(0);
            }
            GradientShape::Radial
        }
        _ => return None,
    };
    let mut stops = Vec::new();
    for arg in args {
        let parts = components(arg);
        let Some(color) = parts.iter().find_map(|p| Color::parse(p, current)) else { continue };
        let places: Vec<Length> = parts.iter().filter_map(|p| units.length(p)).collect();
        if places.is_empty() {
            stops.push((color, None));
        }
        stops.extend(places.into_iter().map(|p| (color, Some(p))));
    }
    (!stops.is_empty()).then_some(BackgroundImage::Gradient(Gradient { shape, stops, repeating }))
}

fn background_size(parts: &[&[Token]], units: &Units) -> Option<BackgroundSize> {
    match parts {
        [one] if one[0].is_ident("cover") => Some(BackgroundSize::Cover),
        [one] if one[0].is_ident("contain") => Some(BackgroundSize::Contain),
        [one] => Some(BackgroundSize::Size(auto_or(one, units)?, Length::Auto)),
        [a, b] => Some(BackgroundSize::Size(auto_or(a, units)?, auto_or(b, units)?)),
        _ => None,
    }
}

pub(crate) fn background_position(parts: &[&[Token]], units: &Units) -> Option<(Length, Length)> {
    let (mut x, mut y) = (None, None);
    for part in parts {
        match keyword(part).as_deref() {
            Some("left") => x = Some(Length::ZERO),
            Some("right") => x = Some(Length::Percent(100.0)),
            Some("top") => y = Some(Length::ZERO),
            Some("bottom") => y = Some(Length::Percent(100.0)),
            Some("center") => {}
            Some(_) => return None,
            None => {
                let place = units.length(part)?;
                if x.is_none() && parts.first() == Some(part) { x = Some(place) } else { y = Some(place) }
            }
        }
    }
    Some((x.unwrap_or(Length::Percent(50.0)), y.unwrap_or(Length::Percent(50.0))))
}

fn background_repeat(parts: &[&[Token]]) -> Option<(bool, bool)> {
    let one = |part: &[Token]| match keyword(part)?.as_str() {
        "repeat" | "round" | "space" => Some(true),
        "no-repeat" => Some(false),
        _ => None,
    };
    match parts {
        [part] => match keyword(part)?.as_str() {
            "repeat-x" => Some((true, false)),
            "repeat-y" => Some((false, true)),
            _ => one(part).map(|r| (r, r)),
        },
        [x, y] => Some((one(x)?, one(y)?)),
        _ => None,
    }
}

fn font(style: &mut ComputedStyle, parts: &[&[Token]], value: &[Token], units: &Units, cx: &Context) -> Option<()> {
    let (mut weight, mut italic, mut line) = (400, false, LineHeight::Normal);
    let mut at = 0;
    let size = loop {
        let part = parts.get(at)?;
        at += 1;
        match keyword(part).as_deref() {
            Some("normal" | "small-caps") => continue,
            Some("italic" | "oblique") => {
                italic = true;
                continue;
            }
            // System fonts, such as "caption" and "menu", stand alone.
            Some("caption" | "icon" | "menu" | "message-box" | "small-caption" | "status-bar") if parts.len() == 1 => {
                style.font_family = ["system-ui".to_string()].into();
                style.font_size = 13.333;
                return Some(());
            }
            _ => {}
        }
        if let Some(w) = font_weight(part, cx.parent.font_weight) {
            weight = w;
            continue;
        }
        break font_size(part, units, cx.parent.font_size)?;
    };
    if parts.get(at).is_some_and(|p| p[0] == Token::Delim('/')) {
        line = line_height(parts.get(at + 1)?, &Units { em: size, ..*units })?;
        at += 2;
    }
    // The families are everything that is left, with the commas and spaces.
    let used = parts.get(at)?.as_ptr() as usize - value.as_ptr() as usize;
    style.font_family = families(&value[used / size_of::<Token>()..])?;
    (style.font_size, style.font_weight, style.italic, style.line_height) = (size, weight, italic, line);
    Some(())
}

fn font_size(part: &[Token], units: &Units, parent: f32) -> Option<f32> {
    Some(match keyword(part).as_deref() {
        Some("xx-small") => 9.0,
        Some("x-small") => 10.0,
        Some("small") => 13.0,
        Some("medium") => 16.0,
        Some("large") => 18.0,
        Some("x-large") => 24.0,
        Some("xx-large") => 32.0,
        Some("xxx-large") => 48.0,
        Some("smaller") => parent / 1.2,
        Some("larger") => parent * 1.2,
        Some(_) => return None,
        None => units.length(part)?.resolve(parent)?.clamp(0.0, 2000.0),
    })
}

fn font_weight(part: &[Token], parent: u16) -> Option<u16> {
    match part {
        [Token::Number(n)] if (1.0..=1000.0).contains(n) => Some(*n as u16),
        _ => match keyword(part)?.as_str() {
            "normal" => Some(400),
            "bold" => Some(700),
            "bolder" => Some(if parent < 350 { 400 } else if parent < 550 { 700 } else { 900 }),
            "lighter" => Some(if parent < 550 { 100 } else if parent < 750 { 400 } else { 700 }),
            _ => None,
        },
    }
}

fn line_height(part: &[Token], units: &Units) -> Option<LineHeight> {
    if part[0].is_ident("normal") {
        return Some(LineHeight::Normal);
    }
    if let Some(n) = units.number(part) {
        return (n >= 0.0).then_some(LineHeight::Number(n));
    }
    Some(LineHeight::Px(units.length(part)?.resolve(units.em)?.max(0.0)))
}

fn families(value: &[Token]) -> Option<std::rc::Rc<[String]>> {
    let mut out = Vec::new();
    for family in split_commas(value) {
        match family {
            [Token::Str(name)] => out.push(name.clone()),
            _ => {
                let words: Vec<&str> = family
                    .iter()
                    .filter(|t| **t != Token::Space)
                    .map(|t| if let Token::Ident(i) = t { Some(i.as_str()) } else { None })
                    .collect::<Option<_>>()?;
                if words.is_empty() {
                    return None;
                }
                out.push(words.join(" "));
            }
        }
    }
    Some(out.into())
}

fn list_style(name: &str) -> Option<ListStyle> {
    Some(match name {
        "none" => ListStyle::None,
        "disc" => ListStyle::Disc,
        "circle" => ListStyle::Circle,
        "square" => ListStyle::Square,
        "decimal" | "decimal-leading-zero" => ListStyle::Decimal,
        "lower-alpha" | "lower-latin" => ListStyle::LowerAlpha,
        "upper-alpha" | "upper-latin" => ListStyle::UpperAlpha,
        "lower-roman" => ListStyle::LowerRoman,
        "upper-roman" => ListStyle::UpperRoman,
        _ => return None,
    })
}

/// The text of a `content` value; counters are left out.
fn content(value: &[Token], cx: &Context) -> Option<String> {
    let mut out = String::new();
    for part in components(value) {
        match part {
            [Token::Str(text)] => out.push_str(text),
            [Token::Delim('/')] => break,
            _ => match keyword(part).as_deref() {
                Some("none" | "normal") => return None,
                Some("open-quote") => out.push('“'),
                Some("close-quote") => out.push('”'),
                _ => {
                    if let Some(("attr", [Token::Ident(name), ..])) = function(part) {
                        out.push_str(cx.element.and_then(|e| e.attr(&name.to_ascii_lowercase())).unwrap_or(""));
                    }
                }
            },
        }
    }
    Some(out)
}

fn flex_direction(word: &str) -> Option<FlexDirection> {
    Some(match word {
        "row" => FlexDirection::Row,
        "row-reverse" => FlexDirection::RowReverse,
        "column" => FlexDirection::Column,
        "column-reverse" => FlexDirection::ColumnReverse,
        _ => return None,
    })
}

fn flex_wrap(word: &str) -> Option<FlexWrap> {
    Some(match word {
        "nowrap" => FlexWrap::NoWrap,
        "wrap" => FlexWrap::Wrap,
        "wrap-reverse" => FlexWrap::WrapReverse,
        _ => return None,
    })
}

fn flex_basis(part: &[Token], units: &Units) -> Option<Length> {
    match keyword(part).as_deref() {
        Some("auto") => Some(Length::Auto),
        Some("content" | "max-content") => Some(Length::MaxContent),
        Some("min-content") => Some(Length::MinContent),
        Some("fit-content") => Some(Length::FitContent),
        Some(_) => None,
        None => units.length(part),
    }
}

fn gap(part: &[Token], units: &Units) -> Option<Length> {
    if part[0].is_ident("normal") { Some(Length::ZERO) } else { units.length(part) }
}

fn align(parts: &[&[Token]]) -> Option<Align> {
    // "safe", "unsafe", "first" and "last" only refine what follows.
    Some(match keyword(parts.last()?)?.as_str() {
        "auto" | "normal" => Align::Auto,
        "start" | "flex-start" | "self-start" | "left" => Align::Start,
        "end" | "flex-end" | "self-end" | "right" => Align::End,
        "center" => Align::Center,
        "stretch" => Align::Stretch,
        "baseline" => Align::Baseline,
        "space-between" => Align::SpaceBetween,
        "space-around" => Align::SpaceAround,
        "space-evenly" => Align::SpaceEvenly,
        _ => return None,
    })
}

fn breadth(part: &[Token], units: &Units) -> Option<Breadth> {
    match part {
        [Token::Dimension(n, unit)] if unit == "fr" => Some(Breadth::Fraction(n.max(0.0))),
        [Token::Ident(_)] => match keyword(part)?.as_str() {
            "auto" => Some(Breadth::Auto),
            "min-content" => Some(Breadth::MinContent),
            "max-content" => Some(Breadth::MaxContent),
            _ => None,
        },
        _ => units.length(part).map(Breadth::Length),
    }
}

fn track(part: &[Token], units: &Units) -> Option<Track> {
    match function(part) {
        Some(("minmax", args)) => {
            let args = split_commas(args);
            let [min, max] = args.as_slice() else { return None };
            Some(Track { min: breadth(min, units)?, max: breadth(max, units)? })
        }
        Some(("fit-content", _)) => Some(Track::AUTO),
        _ => {
            let size = breadth(part, units)?;
            // "1fr" is short for "minmax(auto, 1fr)".
            let min = if matches!(size, Breadth::Fraction(_)) { Breadth::Auto } else { size.clone() };
            Some(Track { min, max: size })
        }
    }
}

/// More tracks than this only come from mistakes and malice.
const MAX_TRACKS: usize = 1000;

fn tracks(parts: &[&[Token]], units: &Units) -> Option<Tracks> {
    let mut out = Tracks::default();
    if let [one] = parts
        && one[0].is_ident("none")
    {
        return Some(out);
    }
    fn line_names<'a>(part: &'a [Token]) -> impl Iterator<Item = &'a String> {
        part.iter().filter_map(|t| if let Token::Ident(name) = t { Some(name) } else { None })
    }
    for part in parts {
        if part[0] == Token::Open('[') {
            if out.repeated.is_empty() {
                let line = out.before.len() as i32;
                out.names.extend(line_names(part).map(|n| (n.clone(), line)));
            }
            continue;
        }
        let Some(("repeat", args)) = function(part) else {
            let list = if out.repeated.is_empty() { &mut out.before } else { &mut out.after };
            list.push(track(part, units)?);
            continue;
        };
        let comma = args.iter().position(|t| *t == Token::Comma)?;
        let (count, inner) = (trim(&args[..comma]), components(&args[comma + 1..]));
        if let Some(word) = keyword(count) {
            if !out.repeated.is_empty() || !matches!(word.as_str(), "auto-fill" | "auto-fit") {
                return None;
            }
            out.fit = word == "auto-fit";
            out.repeated = inner.iter().filter(|p| p[0] != Token::Open('[')).map(|p| track(p, units)).collect::<Option<_>>()?;
            continue;
        }
        for _ in 0..units.number(count)?.clamp(1.0, MAX_TRACKS as f32) as usize {
            for part in &inner {
                let list = if out.repeated.is_empty() { &mut out.before } else { &mut out.after };
                if part[0] == Token::Open('[') {
                    let line = list.len() as i32;
                    out.names.extend(line_names(part).map(|n| (n.clone(), line)));
                } else if list.len() < MAX_TRACKS {
                    list.push(track(part, units)?);
                }
            }
        }
    }
    Some(out)
}

fn areas(parts: &[&[Token]]) -> Option<Vec<GridArea>> {
    let mut out: Vec<GridArea> = Vec::new();
    for (row, part) in parts.iter().enumerate() {
        let [Token::Str(text)] = part else {
            return part[0].is_ident("none").then(Vec::new);
        };
        for (column, name) in text.split_ascii_whitespace().enumerate() {
            if name.starts_with('.') {
                continue;
            }
            let (row, column) = (row as i32, column as i32);
            match out.iter_mut().find(|a| a.name == name) {
                Some(area) => {
                    area.rows.1 = area.rows.1.max(row + 1);
                    area.columns.1 = area.columns.1.max(column + 1);
                }
                None => out.push(GridArea { name: name.to_string(), rows: (row, row + 1), columns: (column, column + 1) }),
            }
        }
    }
    Some(out)
}

fn grid_line(parts: &[&[Token]]) -> Option<GridLine> {
    let limit = MAX_TRACKS as f32;
    match parts {
        [[Token::Number(n)]] if *n != 0.0 => Some(GridLine::Line(n.clamp(-limit, limit) as i32)),
        [[Token::Ident(name)]] if name.eq_ignore_ascii_case("auto") => Some(GridLine::Auto),
        [[Token::Ident(name)]] => Some(GridLine::Name(name.clone())),
        [[span], [Token::Number(n)]] | [[Token::Number(n)], [span]] if span.is_ident("span") => Some(GridLine::Span(n.clamp(1.0, limit) as i32)),
        _ => None,
    }
}

fn grid_lines(parts: &[&[Token]]) -> Option<(GridLine, GridLine)> {
    let mut sides = parts.split(|p| p[0] == Token::Delim('/'));
    let start = grid_line(sides.next()?)?;
    let end = match sides.next() {
        Some(end) => grid_line(end)?,
        None if matches!(start, GridLine::Name(_)) => start.clone(),
        None => GridLine::Auto,
    };
    Some((start, end))
}

/// Puts the values of custom properties in place of `var()`. Nothing if one is missing.
pub(crate) fn substitute(value: &[Token], custom: &crate::Custom) -> Option<Vec<Token>> {
    /// Values that double with each step must not eat up the memory.
    const MAX_TOKENS: usize = 20_000;

    fn walk(value: &[Token], custom: &crate::Custom, out: &mut Vec<Token>, depth: usize) -> Option<()> {
        if depth > 32 || out.len() > MAX_TOKENS {
            return None;
        }
        let mut at = 0;
        while at < value.len() {
            let Token::Function(name) = &value[at] else {
                out.push(value[at].clone());
                at += 1;
                continue;
            };
            if name != "var" && name != "env" {
                out.push(value[at].clone());
                at += 1;
                continue;
            }
            let end = closing(value, at);
            let inner = &value[at + 1..end];
            let comma = inner.iter().position(|t| *t == Token::Comma);
            let (key, fallback) = match comma {
                Some(comma) => (trim(&inner[..comma]), Some(trim(&inner[comma + 1..]))),
                None => (trim(inner), None),
            };
            let Some(Token::Ident(key)) = key.first() else { return None };
            let start = out.len();
            let found = if name == "var" { custom.get(key) } else { None };
            let used = found.and_then(|v| walk(v, custom, out, depth + 1));
            if used.is_none() {
                out.truncate(start);
                match fallback {
                    Some(fallback) => walk(fallback, custom, out, depth + 1)?,
                    // The safe area of a window is all of it.
                    None if name == "env" => out.push(Token::Dimension(0.0, "px".into())),
                    None => return None,
                }
            }
            at = end + 1;
        }
        Some(())
    }
    let mut out = Vec::new();
    walk(value, custom, &mut out, 0)?;
    Some(out)
}

pub(crate) fn has_variables(value: &[Token]) -> bool {
    value.iter().any(|t| matches!(t, Token::Function(name) if name == "var" || name == "env"))
}
