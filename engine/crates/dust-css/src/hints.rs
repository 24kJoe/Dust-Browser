//! Attributes from the time before CSS that still set how things look, such as `bgcolor`.

use dust_html::{Document, NodeData, NodeId};

/// `12`, `12px` and `50%` as CSS writes them.
fn dimension(value: &str) -> Option<String> {
    let value = value.trim();
    let digits: String = value.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let number: f32 = digits.parse().ok()?;
    Some(if value[digits.len()..].starts_with('%') { format!("{number}%") } else { format!("{number}px") })
}

fn color(value: &str) -> String {
    let value = value.trim();
    // "bgcolor=ff0000" was allowed to go without its "#".
    if value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()) { format!("#{value}") } else { value.to_string() }
}

/// Whether an attribute in SVG is the same as the property of that name.
fn is_presentation(name: &str) -> bool {
    matches!(
        name,
        "fill" | "fill-opacity" | "fill-rule" | "clip-rule" | "stroke" | "stroke-opacity" | "stroke-width" | "stroke-linecap" | "stroke-linejoin"
            | "stroke-miterlimit" | "stroke-dasharray" | "stroke-dashoffset" | "text-anchor" | "dominant-baseline" | "vector-effect" | "color"
            | "opacity" | "display" | "visibility" | "stop-color" | "stop-opacity" | "clip-path" | "mask" | "transform-origin" | "font-family"
            | "font-size" | "font-weight" | "font-style" | "letter-spacing" | "cursor" | "pointer-events"
    )
}

/// They come as text. `in_svg` is for `<svg>` and all that is in one.
pub(crate) fn of(doc: &Document, node: NodeId, in_svg: bool) -> String {
    let mut css = String::new();
    let Some(element) = doc.element(node) else { return css };
    if element.attrs.is_empty() && !matches!(element.name.as_str(), "td" | "th" | "table") {
        return css;
    }
    let name = element.name.as_str();
    let mut add = |property: &str, value: &str| {
        // The value comes from an attribute; it must stay one value.
        if !value.contains([';', '{', '}']) {
            css.push_str(&format!("{property}:{value};"));
        }
    };
    let sized = matches!(name, "img" | "table" | "td" | "th" | "svg" | "video" | "iframe" | "embed" | "object" | "hr" | "col");
    if name == "table" && !doc.children(Document::ROOT).iter().any(|&n| matches!(doc.node(n).data, NodeData::Doctype(_))) {
        // Pages without a doctype count on tables not taking these from around them.
        add("text-align", "start");
        add("font-size", "medium");
        add("font-weight", "normal");
    }
    for (attribute, value) in &element.attrs {
        if in_svg && is_presentation(attribute) {
            let bare = matches!(attribute.as_str(), "font-size" | "letter-spacing") && value.trim().parse::<f32>().is_ok();
            if bare { add(attribute, &format!("{}px", value.trim())) } else { add(attribute, value) }
            continue;
        }
        match attribute.as_str() {
            // These can have units, unlike those of HTML.
            "width" | "height" if name == "svg" => {
                if value.trim().parse::<f32>().is_ok() { add(attribute, &format!("{}px", value.trim())) } else { add(attribute, value) }
            }
            "width" | "height" if sized => {
                if let Some(value) = dimension(value) {
                    add(attribute, &value);
                }
            }
            "bgcolor" if matches!(name, "body" | "table" | "tr" | "td" | "th" | "tbody" | "thead" | "tfoot") => {
                add("background-color", &color(value));
            }
            "text" if name == "body" => add("color", &color(value)),
            "color" if name == "font" => add("color", &color(value)),
            "face" if name == "font" => add("font-family", value),
            "size" if name == "font" => {
                let relative = value.starts_with(['+', '-']);
                if let Ok(n) = value.trim_start_matches('+').parse::<i32>() {
                    let size = if relative { 3 + n } else { n };
                    let names = ["x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large"];
                    add("font-size", names[(size.clamp(1, 7) - 1) as usize]);
                }
            }
            "size" if name == "input" => {
                if let Some(n) = value.trim().parse::<u32>().ok().filter(|n| (1..1000).contains(n)) {
                    add("width", &format!("{}em", n as f32 * 0.55 + 0.6));
                }
            }
            "cols" if name == "textarea" => {
                if let Some(n) = value.trim().parse::<u32>().ok().filter(|n| (1..1000).contains(n)) {
                    add("width", &format!("{}em", n as f32 * 0.55));
                }
            }
            "align" => match (name, value.to_ascii_lowercase().as_str()) {
                ("table", "center") => add("margin-inline", "auto"),
                ("img" | "table" | "iframe" | "object" | "embed", side @ ("left" | "right")) => add("float", side),
                ("img" | "table" | "iframe" | "object" | "embed", _) => {}
                (_, "middle" | "center") => add("text-align", "center"),
                (_, value @ ("left" | "right" | "justify")) => add("text-align", value),
                _ => {}
            },
            "frameborder" if name == "iframe" && matches!(value.trim(), "0" | "no") => add("border-width", "0"),
            "valign" => add("vertical-align", value),
            "clear" if name == "br" => add("clear", if value.eq_ignore_ascii_case("all") { "both" } else { value }),
            "nowrap" => add("white-space", "nowrap"),
            "border" if name == "table" || name == "img" => {
                if let Some(width) = dimension(if value.is_empty() { "1" } else { value }) {
                    add("border-width", &width);
                    add("border-style", "solid");
                }
            }
            "cellspacing" if name == "table" => {
                if let Some(value) = dimension(value) {
                    add("border-spacing", &value);
                }
            }
            "dir" => {
                if matches!(value.as_str(), "rtl" | "ltr") {
                    add("direction", value);
                }
            }
            _ => {}
        }
    }
    if matches!(name, "td" | "th")
        && let Some(table) = doc.ancestors(node).find(|&n| doc.name(n) == "table")
    {
        if let Some(padding) = doc.attr(table, "cellpadding").and_then(dimension) {
            add("padding", &padding);
        }
        if doc.attr(table, "border").is_some_and(|b| b.trim() != "0") {
            add("border", "1px solid gray");
        }
    }
    css
}
