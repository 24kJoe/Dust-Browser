//! What `getComputedStyle` says.

use std::fmt::Write;

use dust_css::*;
use dust_html::NodeId;
use dust_layout::LayoutBox;
use dust_svg::transform_of;

use super::Page;

fn px(v: f32) -> String {
    format!("{}px", (v * 1000.0).round() / 1000.0)
}

fn length(v: &Length) -> String {
    match v {
        Length::Auto => "auto".into(),
        Length::Px(v) => px(*v),
        Length::Percent(v) => format!("{v}%"),
        Length::Calc(_) => {
            // What it is of nothing, and what a hundredth of its base adds.
            let (none, all) = (v.or_zero(0.0), v.or_zero(100.0));
            format!("calc({}% + {})", all - none, px(none))
        }
        Length::MinContent => "min-content".into(),
        Length::MaxContent => "max-content".into(),
        Length::FitContent => "fit-content".into(),
    }
}

fn limit(v: &Length) -> String {
    if v.is_auto() { "none".into() } else { length(v) }
}

/// With two digits, if that is still the same one.
fn alpha(a: u8) -> f32 {
    let part = a as f32 / 255.0;
    let short = (part * 100.0).round() / 100.0;
    if (short * 255.0).round() == a as f32 { short } else { (part * 1000.0).round() / 1000.0 }
}

pub(super) fn color(c: Color) -> String {
    if c.a == 255 { format!("rgb({}, {}, {})", c.r, c.g, c.b) } else { format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, alpha(c.a)) }
}

/// `SpaceBetween` as `space-between`: the names here are those of CSS.
fn name(v: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for c in format!("{v:?}").chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn sides<T: Clone>(s: &Sides<T>, side: &str) -> Option<T> {
    Some(match side {
        "top" => s.top.clone(),
        "right" => s.right.clone(),
        "bottom" => s.bottom.clone(),
        "left" => s.left.clone(),
        _ => return None,
    })
}

/// All four, as short as they can be written.
fn four(all: [String; 4]) -> String {
    let [a, b, c, d] = &all;
    if b == d && a == c {
        return if a == b { a.clone() } else { format!("{a} {b}") };
    }
    all.join(" ")
}

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

fn images(list: &[BackgroundImage]) -> String {
    let all: Vec<String> = list
        .iter()
        .map(|i| match i {
            BackgroundImage::None => "none".into(),
            BackgroundImage::Url(url) => format!("url(\"{url}\")"),
            BackgroundImage::Gradient(g) => {
                let stops: Vec<String> = g.stops.iter().map(|(c, at)| at.as_ref().map_or(color(*c), |at| format!("{} {}", color(*c), length(at)))).collect();
                let kind = if matches!(g.shape, GradientShape::Radial) { "radial" } else { "linear" };
                format!("{kind}-gradient({})", stops.join(", "))
            }
        })
        .collect();
    if all.is_empty() { "none".into() } else { all.join(", ") }
}

fn tracks(t: &Tracks) -> String {
    let breadth = |b: &Breadth| match b {
        Breadth::Length(l) => length(l),
        Breadth::Fraction(f) => format!("{f}fr"),
        other => name(other),
    };
    let all: Vec<String> = t.before.iter().chain(&t.repeated).chain(&t.after).map(|t| if t.min == t.max { breadth(&t.min) } else { format!("minmax({}, {})", breadth(&t.min), breadth(&t.max)) }).collect();
    if all.is_empty() { "none".into() } else { all.join(" ") }
}

/// One property; empty for those that are not known here.
fn property(s: &ComputedStyle, laid: Option<&LayoutBox>, what: &str) -> String {
    let side = what.rsplit('-').next().unwrap_or("");
    let edge = |o: &str| if o == "auto" { "0px".to_string() } else { o.to_string() };
    match what {
        "display" => match s.display {
            Display::Block if s.list_item => "list-item".into(),
            Display::Block if s.flow_root => "flow-root".into(),
            Display::TableRowGroup => "table-row-group".into(),
            other => name(other),
        },
        "position" => name(s.position),
        "float" => name(s.float),
        "clear" => name(s.clear),
        "container-type" => name(s.container),
        "container-name" if s.container_names.is_empty() => "none".into(),
        "container-name" => s.container_names.join(" "),
        "visibility" => if s.visible { "visible" } else { "hidden" }.into(),
        "opacity" => s.opacity.to_string(),
        "color" => color(s.color),
        "background-color" => color(s.background_color),
        "background-image" => images(&s.background_image),
        "background-size" => s.background_size.first().map_or("auto".into(), |b| match b {
            BackgroundSize::Cover => "cover".into(),
            BackgroundSize::Contain => "contain".into(),
            BackgroundSize::Size(w, h) if w.is_auto() && h.is_auto() => "auto".into(),
            BackgroundSize::Size(w, h) => format!("{} {}", length(w), length(h)),
        }),
        "background-position" => s.background_position.first().map_or("0% 0%".into(), |(x, y)| format!("{} {}", length(x), length(y))),
        "font-family" => s.font_family.iter().map(|f| if f.contains(' ') { format!("\"{f}\"") } else { f.clone() }).collect::<Vec<_>>().join(", "),
        "font-size" => px(s.font_size),
        "font-weight" => s.font_weight.to_string(),
        "font-style" => if s.italic { "italic" } else { "normal" }.into(),
        "font" => format!("{}{} {} {}", if s.italic { "italic " } else { "" }, s.font_weight, px(s.font_size), property(s, laid, "font-family")),
        "line-height" => match s.line_height {
            LineHeight::Normal => "normal".into(),
            LineHeight::Number(n) => px(n * s.font_size),
            LineHeight::Px(v) => px(v),
        },
        "letter-spacing" => if s.letter_spacing == 0.0 { "normal".into() } else { px(s.letter_spacing) },
        "text-align" => name(s.text_align),
        "text-transform" => name(s.text_transform),
        "text-indent" => length(&s.text_indent),
        "text-overflow" => if s.ellipsis { "ellipsis" } else { "clip" }.into(),
        "text-decoration" | "text-decoration-line" => {
            let d = &s.decoration;
            let all: Vec<&str> = [(d.underline, "underline"), (d.overline, "overline"), (d.line_through, "line-through")].into_iter().filter(|l| l.0).map(|l| l.1).collect();
            if all.is_empty() { "none".into() } else { all.join(" ") }
        }
        "white-space" => match s.white_space {
            WhiteSpace::NoWrap => "nowrap".into(),
            other => name(other),
        },
        "word-break" => if s.break_all { "break-all" } else { "normal" }.into(),
        "overflow-wrap" | "word-wrap" => if s.break_word { "break-word" } else { "normal" }.into(),
        "direction" => if s.rtl { "rtl" } else { "ltr" }.into(),
        "cursor" => name(s.cursor),
        "list-style-type" => name(&s.list_style),
        "vertical-align" => match &s.vertical_align {
            VerticalAlign::Px(v) => px(*v),
            other => name(other),
        },
        "z-index" => s.z_index.map_or("auto".into(), |z| z.to_string()),
        "box-sizing" => if s.border_box { "border-box" } else { "content-box" }.into(),
        "overflow-x" => overflow(s.overflow_x),
        "overflow-y" => overflow(s.overflow_y),
        "overflow" => {
            let (x, y) = (overflow(s.overflow_x), overflow(s.overflow_y));
            if x == y { x } else { format!("{x} {y}") }
        }
        "width" | "height" => match laid.filter(|_| s.display != Display::Inline) {
            Some(b) => {
                let (size, extra) = match what {
                    "width" => (b.rect.width, b.border.left + b.border.right + b.padding.left + b.padding.right),
                    _ => (b.rect.height, b.border.top + b.border.bottom + b.padding.top + b.padding.bottom),
                };
                px(if s.border_box { size } else { (size - extra).max(0.0) })
            }
            None => length(if what == "width" { &s.width } else { &s.height }),
        },
        "min-width" => length(&s.min_width),
        "min-height" => length(&s.min_height),
        "max-width" => limit(&s.max_width),
        "max-height" => limit(&s.max_height),
        "aspect-ratio" => s.aspect_ratio.map_or("auto".into(), |r| r.to_string()),
        "top" | "right" | "bottom" | "left" => sides(&s.inset, what).map_or(String::new(), |v| length(&v)),
        "margin" | "padding" | "border-width" => {
            let one = |side: &str| property(s, laid, &if what == "border-width" { format!("border-{side}-width") } else { format!("{what}-{side}") });
            four(SIDES.map(one))
        }
        _ if what.starts_with("margin-") => match laid.map(|b| &b.margin) {
            Some(m) => sides(m, side).map_or(String::new(), px),
            None => sides(&s.margin, side).map_or(String::new(), |v| edge(&length(&v))),
        },
        _ if what.starts_with("padding-") => match laid.map(|b| &b.padding) {
            Some(p) => sides(p, side).map_or(String::new(), px),
            None => sides(&s.padding, side).map_or(String::new(), |v| edge(&length(&v))),
        },
        "border-radius" => four([0, 1, 2, 3].map(|i| length(&s.radius[i]))),
        "border-top-left-radius" => length(&s.radius[0]),
        "border-top-right-radius" => length(&s.radius[1]),
        "border-bottom-right-radius" => length(&s.radius[2]),
        "border-bottom-left-radius" => length(&s.radius[3]),
        "border-collapse" => if s.border_collapse { "collapse" } else { "separate" }.into(),
        "border-spacing" => px(s.border_spacing),
        "border-color" | "border-style" => four(SIDES.map(|side| property(s, laid, &format!("border-{side}-{}", &what[7..])))),
        "border" => property(s, laid, "border-top"),
        _ if what.starts_with("border-") => {
            let mut parts = what[7..].splitn(2, '-');
            let (Some(border), part) = (parts.next().and_then(|side| sides(&s.border, side)), parts.next()) else { return String::new() };
            let (width, style) = (px(if border.style == BorderStyle::None { 0.0 } else { border.width }), name(border.style));
            match part {
                Some("width") => width,
                Some("style") => style,
                Some("color") => color(border.color),
                None => format!("{width} {style} {}", color(border.color)),
                _ => String::new(),
            }
        }
        "box-shadow" => {
            let all: Vec<String> = s.shadows.iter().map(|b| format!("{} {} {} {} {}", color(b.color), px(b.x), px(b.y), px(b.blur), px(b.spread))).collect();
            if all.is_empty() { "none".into() } else { all.join(", ") }
        }
        "transform" => {
            if s.transform.is_empty() {
                return "none".into();
            }
            let size = laid.map_or((0.0, 0.0), |b| (b.rect.width, b.rect.height));
            let t = transform_of(s, size);
            let round = |v: f32| (v * 1e4).round() / 1e4 + 0.0;
            let all = [t.a, t.b, t.c, t.d, t.e, t.f].map(|v| round(v).to_string());
            format!("matrix({})", all.join(", "))
        }
        "rotate" => if s.rotate == 0.0 { "none".into() } else { format!("{}deg", s.rotate) },
        "scale" => match s.scale {
            (1.0, 1.0) => "none".into(),
            (x, y) if x == y => x.to_string(),
            (x, y) => format!("{x} {y}"),
        },
        "object-fit" => name(s.object_fit),
        "content" => s.content.as_ref().map_or("normal".into(), |c| format!("{c:?}")),
        "flex-direction" => name(s.flex_direction),
        "flex-wrap" => if s.flex_wrap == FlexWrap::NoWrap { "nowrap".into() } else { name(s.flex_wrap) },
        "flex-grow" => s.flex_grow.to_string(),
        "flex-shrink" => s.flex_shrink.to_string(),
        "flex-basis" => length(&s.flex_basis),
        "order" => s.order.to_string(),
        "justify-content" | "align-content" | "align-items" | "align-self" | "justify-items" | "justify-self" => {
            let v = match what {
                "justify-content" => s.justify_content,
                "align-content" => s.align_content,
                "align-items" => s.align_items,
                "align-self" => s.align_self,
                "justify-items" => s.justify_items,
                _ => s.justify_self,
            };
            match v {
                Align::Auto if what.ends_with("self") => "auto".into(),
                Align::Auto => "normal".into(),
                other => name(other),
            }
        }
        "row-gap" => length(&s.row_gap),
        "column-gap" => length(&s.column_gap),
        "gap" => four([length(&s.row_gap), length(&s.column_gap), length(&s.row_gap), length(&s.column_gap)]),
        "grid-template-columns" => tracks(&s.grid_columns),
        "grid-template-rows" => tracks(&s.grid_rows),
        _ if what.starts_with("transition-") => moves(s.transition.as_deref(), &what[11..], "all"),
        _ if what.starts_with("animation-") => moves(s.animation.as_deref(), &what[10..], "none"),
        // Things that nothing here does.
        "filter" | "backdrop-filter" | "will-change" | "clip-path" => "none".into(),
        "pointer-events" => if s.untouchable { "none" } else { "auto" }.into(),
        "user-select" | "touch-action" => "auto".into(),
        "zoom" => "1".into(),
        _ => String::new(),
    }
}

/// One of the lists of `transition` or `animation`.
fn moves(all: Option<&Moves>, what: &str, or: &str) -> String {
    let empty = Moves::default();
    let all = all.unwrap_or(&empty);
    fn list<T>(list: &[T], or: &str, f: impl Fn(&T) -> String) -> String {
        if list.is_empty() { or.into() } else { list.iter().map(f).collect::<Vec<_>>().join(", ") }
    }
    let time = |ms: &f32| format!("{}s", ms / 1000.0);
    match what {
        "property" | "name" => list(&all.names, or, String::clone),
        "duration" => list(&all.durations, "0s", time),
        "delay" => list(&all.delays, "0s", time),
        "timing-function" => list(&all.timings, "ease", |t| match t {
            Timing::Cubic([0.0, 0.0, 1.0, 1.0]) => "linear".into(),
            Timing::Cubic(n) if *t == Timing::EASE || n.is_empty() => "ease".into(),
            Timing::Cubic([a, b, c, d]) => format!("cubic-bezier({a}, {b}, {c}, {d})"),
            Timing::Steps(n, first, last) => format!("steps({n}, {})", match (first, last) {
                (true, true) => "jump-both",
                (true, false) => "jump-start",
                (false, true) => "end",
                (false, false) => "jump-none",
            }),
            Timing::Lines(points) => format!("linear({})", points.iter().map(|(at, v)| format!("{v} {}%", at * 100.0)).collect::<Vec<_>>().join(", ")),
        }),
        "iteration-count" => list(&all.counts, "1", |n| if n.is_finite() { n.to_string() } else { "infinite".into() }),
        "direction" => list(&all.directions, "normal", |d| match d {
            (false, false) => "normal",
            (true, false) => "reverse",
            (false, true) => "alternate",
            (true, true) => "alternate-reverse",
        }.into()),
        "fill-mode" => list(&all.fills, "none", |f| match f {
            (false, false) => "none",
            (true, false) => "backwards",
            (false, true) => "forwards",
            (true, true) => "both",
        }.into()),
        "play-state" => list(&all.paused, "running", |p| if *p { "paused" } else { "running" }.into()),
        _ => String::new(),
    }
}

fn overflow(v: Overflow) -> String {
    name(v)
}

/// A value of a custom property as it can be written in CSS.
fn text(tokens: &[Token]) -> String {
    let mut out = String::new();
    for t in tokens {
        let _ = match t {
            Token::Range(from, to) => write!(out, "U+{from:X}-{to:X}"),
            Token::Ident(s) => write!(out, "{s}"),
            Token::Function(s) => write!(out, "{s}("),
            Token::At(s) => write!(out, "@{s}"),
            Token::Hash(s) => write!(out, "#{s}"),
            Token::Str(s) => write!(out, "{s:?}"),
            Token::Url(s) => write!(out, "url({s:?})"),
            Token::Number(v) => write!(out, "{v}"),
            Token::Percent(v) => write!(out, "{v}%"),
            Token::Dimension(v, unit) => write!(out, "{v}{unit}"),
            Token::Delim(c) | Token::Open(c) | Token::Close(c) => write!(out, "{c}"),
            Token::Space => write!(out, " "),
            Token::Colon => write!(out, ":"),
            Token::Semicolon => write!(out, ";"),
            Token::Comma => write!(out, ","),
        };
    }
    out.trim().to_string()
}

impl Page {
    pub(super) fn computed_style(&mut self, node: NodeId, pseudo: &str, what: &str) -> String {
        // Most of them do not depend on where things are.
        let laid = matches!(what, "width" | "height" | "margin" | "padding" | "transform") || what.starts_with("margin-") || what.starts_with("padding-");
        if laid { self.update_own() } else { self.update_styles() }
        let Some(styles) = &self.styles else { return String::new() };
        let style = match pseudo {
            "" => styles.get(node),
            other => styles.pseudo(node, if other == "before" { PseudoElement::Before } else { PseudoElement::After }),
        };
        let Some(style) = style else {
            // Something in what is not displayed.
            return if what == "display" && !self.doc.is_attached(node) { String::new() } else if what == "display" { "block".into() } else { String::new() };
        };
        if what.starts_with("--") {
            return style.custom.get(what).map_or(String::new(), |v| text(v));
        }
        let place = self.tree.as_ref().filter(|_| laid && pseudo.is_empty()).and_then(|t| Some(t.get(self.places.get(&node)?.1?)));
        property(style, place, what)
    }
}
