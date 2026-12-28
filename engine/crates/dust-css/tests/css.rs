use dust_css::*;
use dust_html::{Document, NodeId, parse};

fn sheet(css: &str) -> Stylesheet {
    parse_stylesheet(css, &str::to_string)
}

fn styles(html: &str, css: &str, env: Environment) -> (Document, Styles) {
    let doc = parse(html);
    let sheet = sheet(css);
    let styles = Cascade::new(&[&sheet], env).compute(&doc, &[]);
    (doc, styles)
}

/// The style of the element with the id "x".
fn style(html: &str, css: &str) -> ComputedStyle {
    let (doc, styles) = styles(html, css, Environment::default());
    (**styles.get(doc.by_id("x").unwrap()).unwrap()).clone()
}

/// The style of a <p> with these declarations.
fn declared(css: &str) -> ComputedStyle {
    style(&format!("<p id=x style='{}'>", css.replace('\'', "\"")), "")
}

fn matches(html: &str, selector: &str) -> bool {
    let doc = parse(html);
    let node = doc.by_id("x").unwrap();
    parse_selectors(selector).unwrap().iter().any(|s| Matcher::new(&doc, &[]).matches(s, node))
}

#[test]
fn selectors() {
    let html = "<div class='a b'><ul><li>1<li id=x class=c data-k='one two' lang=en-US>2<li>3</ul></div>";
    for yes in [
        "li", "*", "#x", ".c", "li.c#x", "div li", ".a.b li", "ul > li", "li + li", "li:first-child ~ li", "li:nth-child(2)",
        "li:nth-child(even)", "li:nth-child(2n)", "li:nth-child(n+2)", "li:nth-child(-n + 2)", "li:nth-last-child(2)", ":nth-of-type(2)",
        "[data-k]", "[data-k~=two]", "[data-k^='one']", "[data-k$=two]", "[data-k*='e t']", "[lang|=en]", "[lang='EN-us' i]",
        ":not(.d)", ":not(p, .d)", ":is(p, .c)", ":where(li)", "div > ul > li", "body div li", "LI", "p, li", ":not(:first-child)",
    ] {
        assert!(matches(html, yes), "{yes}");
    }
    for no in [
        "p", ".a", "div > li", "li:first-child", "li:last-child", "li:nth-child(odd)", "[data-k=one]", ":not(li)", "li + li + li",
        "ul ul li", ":empty", ":only-child", ":hover", ":root", "p li",
    ] {
        assert!(!matches(html, no), "{no}");
    }
    for invalid in ["", "li,", "> li", "li >> p", "li:unheard-of", "..a", "li::unheard-of", "[=a]", "li:not(", "a > > b"] {
        assert!(parse_selectors(invalid).is_none(), "{invalid}");
    }
}

#[test]
fn specificity() {
    let of = |s: &str| parse_selectors(s).unwrap()[0].specificity;
    assert!(of("#a") > of(".a.b.c li"));
    assert!(of(".a") > of("html body div p"));
    assert_eq!(of(":where(#a) p"), of("p"));
    assert_eq!(of(":is(#a, p)"), of("#a"));
}

#[test]
fn many_descendants_do_not_take_forever() {
    let html = format!("{}<p id=x>", "<div>".repeat(150));
    assert!(!matches(&html, &format!("b {} p", "div ".repeat(40))));
}

#[test]
fn cascade_order() {
    let html = "<p id=x class=c>";
    assert_eq!(style(html, "p{color:red} .c{color:lime} p{color:blue}").color, Color::rgb(0, 255, 0));
    assert_eq!(style(html, "p{color:red} p{color:blue}").color, Color::rgb(0, 0, 255));
    assert_eq!(style(html, "p{color:red!important} #x{color:blue}").color, Color::rgb(255, 0, 0));
    assert_eq!(style("<p id=x style='color:red'>", "#x{color:blue}").color, Color::rgb(255, 0, 0));
    assert_eq!(style("<p id=x style='color:red'>", "p{color:blue !important}").color, Color::rgb(0, 0, 255));
    assert_eq!(style(html, "p{color:blue} @layer base{#x{color:red}}").color, Color::rgb(0, 0, 255));
    // A value that is not understood leaves the one before it.
    assert_eq!(style(html, "p{color:blue; color:unheard-of(1)}").color, Color::rgb(0, 0, 255));
}

#[test]
fn all_at_once() {
    let s = style("<p id=x>", "@layer { #x { width: 9px; margin-top: 3px } } #x { height: 8px } p#x { all: unset; margin-left: 2px }");
    assert_eq!((&s.width, &s.height, &s.margin.top, &s.margin.left, s.display), (&Length::Auto, &Length::Auto, &Length::ZERO, &Length::Px(2.0), Display::Inline));
    let s = style("<p id=x>", "#x { width: 9px } p#x { all: revert }");
    assert_eq!((&s.width, s.display), (&Length::Auto, Display::Block));
}

#[test]
fn inheritance() {
    let html = "<div><p id=x>";
    let s = style(html, "div{color:red; margin:5px; font-size:20px; line-height:2}");
    assert_eq!((s.color, s.font_size, s.line_height), (Color::rgb(255, 0, 0), 20.0, LineHeight::Number(2.0)));
    assert_eq!(s.margin.left, Length::ZERO);
    let s = style(html, "div{padding:5px; color:red} p{padding:inherit; color:initial}");
    assert_eq!((s.padding.top, s.color), (Length::Px(5.0), Color::BLACK));
    assert_eq!(style(html, "div{font-size:10px} p{font-size:2em; margin:1em}").margin.top, Length::Px(20.0));
}

#[test]
fn colors() {
    for (text, color) in [
        ("#f80", Color::rgb(255, 136, 0)),
        ("#11223344", Color::rgba(17, 34, 51, 68)),
        ("rgb(1, 2, 3)", Color::rgb(1, 2, 3)),
        ("rgb(100% 0% 0% / 50%)", Color::rgba(255, 0, 0, 128)),
        ("rgba(1,2,3,.5)", Color::rgba(1, 2, 3, 128)),
        ("hsl(120, 100%, 25%)", Color::rgb(0, 128, 0)),
        ("hsl(0.5turn 100% 50%)", Color::rgb(0, 255, 255)),
        ("RebeccaPurple", Color::rgb(102, 51, 153)),
        ("oklch(1 0 0)", Color::WHITE),
        ("transparent", Color::TRANSPARENT),
    ] {
        assert_eq!(declared(&format!("background-color:{text}")).background_color, color, "{text}");
    }
    let s = declared("color:red; border:1px solid; background-color:currentcolor");
    assert_eq!((s.border.left.color, s.background_color), (s.color, s.color));
}

#[test]
fn lengths_and_calc() {
    let width = |css: &str| declared(&format!("font-size:20px; width:{css}")).width;
    assert_eq!(width("10px"), Length::Px(10.0));
    assert_eq!(width("2em"), Length::Px(40.0));
    assert_eq!(width("2rem"), Length::Px(32.0));
    assert_eq!(width("25vw"), Length::Px(256.0));
    assert_eq!(width("1in"), Length::Px(96.0));
    assert_eq!(width("50%"), Length::Percent(50.0));
    assert_eq!(width("calc(100% - 2 * (1em + 5px))").resolve(200.0), Some(150.0));
    assert_eq!(width("calc(10px*3 - 5px)"), Length::Px(25.0));
    assert_eq!(width("min(100%, 300px)").resolve(200.0), Some(200.0));
    assert_eq!(width("min(100%, 300px)").resolve(500.0), Some(300.0));
    assert_eq!(width("clamp(10px, 50%, 30px)").resolve(1000.0), Some(30.0));
    assert_eq!(width("calc(1px + 2)"), Length::Auto);
    let known = [
        ("round(calc(20px / 1.125), 1px)", 18.0),
        ("round(up, 21px, 10px)", 30.0),
        ("round(down, 29px, 10px)", 20.0),
        ("calc(50px + round(to-zero, -29px, 10px))", 30.0),
        ("mod(-7px, 5px)", 3.0),
        ("calc(50px + rem(-7px, 5px))", 48.0),
        ("abs(-3px)", 3.0),
        ("calc(1px * pow(2, 3))", 8.0),
        ("calc(50px + 1px * sqrt(16) * sign(-2px))", 46.0),
        ("calc(10px * sin(90deg) + 1px * cos(0))", 11.0),
    ];
    for (text, px) in known {
        let got = width(text).resolve(0.0).unwrap();
        assert!((got - px).abs() < 0.001, "{text}: {got}");
    }
    assert_eq!(width("round(50%, 40px)").resolve(200.0), Some(120.0));
    assert_eq!(width("round(1px, 2)"), Length::Auto);
    assert_eq!(width("12"), Length::Auto);
}

#[test]
fn shorthands() {
    let s = declared("margin:1px 2px 3px; padding:0 auto; border-width:1px 2px; border-style:solid none; border-radius:1px 2px 3px 4px");
    assert_eq!(s.margin, Sides { top: Length::Px(1.0), right: Length::Px(2.0), bottom: Length::Px(3.0), left: Length::Px(2.0) });
    assert_eq!(s.padding, Sides::all(Length::ZERO));
    assert_eq!((s.border.top.width, s.border.right.width), (1.0, 0.0));
    assert_eq!(s.radius[2], Length::Px(3.0));
    let s = declared("font: italic bold 12px/1.5 'Segoe UI', Arial, sans-serif");
    assert_eq!((s.italic, s.font_weight, s.font_size, s.line_height), (true, 700, 12.0, LineHeight::Number(1.5)));
    assert_eq!(&*s.font_family, ["Segoe UI", "Arial", "sans-serif"]);
    let s = declared("flex: 2");
    assert_eq!((s.flex_grow, s.flex_shrink, s.flex_basis), (2.0, 1.0, Length::Percent(0.0)));
    let s = declared("flex: 0 0 25%");
    assert_eq!((s.flex_grow, s.flex_shrink, s.flex_basis), (0.0, 0.0, Length::Percent(25.0)));
    let s = declared("background: url(a.png) no-repeat center / cover, linear-gradient(to right, red, blue 50%) #fff");
    assert_eq!(s.background_image.len(), 2);
    assert_eq!((s.background_size[0].clone(), s.background_repeat[0]), (BackgroundSize::Cover, (false, false)));
    assert_eq!(s.background_color, Color::WHITE);
}

#[test]
fn grid_values() {
    let s = declared("grid-template-columns: [full] 100px repeat(2, 1fr) minmax(10px, auto); grid-column: 2 / span 2; grid-row: -1");
    assert_eq!(s.grid_columns.before.len(), 4);
    assert_eq!(s.grid_columns.before[1], Track { min: Breadth::Auto, max: Breadth::Fraction(1.0) });
    assert_eq!((s.column_start, s.column_end, s.row_start), (GridLine::Line(2), GridLine::Span(2), GridLine::Line(-1)));
    let s = declared("grid-template-columns: repeat(auto-fit, minmax(100px, 1fr))");
    assert!(s.grid_columns.fit && s.grid_columns.repeated.len() == 1);
    let s = declared("grid-template-areas: 'a a' 'b c'; grid-area: a");
    assert_eq!(s.grid_areas[0], GridArea { name: "a".into(), rows: (0, 1), columns: (0, 2) });
    assert_eq!(s.column_end, GridLine::Name("a".into()));
}

#[test]
fn variables() {
    let html = "<div><p id=x>";
    let s = style(html, ":root{--c:red; --pad: 1px 2px} div{--c:lime} p{color:var(--c); padding:var(--pad); width:var(--no, 5px); height:var(--no)}");
    assert_eq!((s.color, s.padding.right, s.width, s.height), (Color::rgb(0, 255, 0), Length::Px(2.0), Length::Px(5.0), Length::Auto));
    // Circles and values that grow with each step end by themselves.
    style(html, "p{--a:var(--b); --b:var(--a); color:var(--a)}");
    let mut css = String::from("p{--v0:x x x x x x x x;");
    for i in 1..30 {
        css += &format!("--v{i}:{};", format!("var(--v{}) ", i - 1).repeat(8));
    }
    style(html, &(css + "color:var(--v29)}"));
}

#[test]
fn media_queries() {
    let env = Environment { width: 700.0, height: 500.0, ..Environment::default() };
    let applies = |query: &str| {
        let (doc, styles) = styles("<p id=x>", &format!("@media {query} {{ p {{ color: red }} }}"), env);
        styles.get(doc.by_id("x").unwrap()).unwrap().color == Color::rgb(255, 0, 0)
    };
    for yes in [
        "screen", "all and (min-width: 600px)", "(max-width: 700px)", "(min-width: 600px) and (max-width: 800px)", "print, screen",
        "not print", "(width >= 600px)", "(600px <= width < 800px)", "only screen and (orientation: landscape)", "(prefers-color-scheme: light)",
        "not (min-width: 800px)", "(min-width: 40em)", "((min-width: 900px) or (min-height: 400px))",
    ] {
        assert!(applies(yes), "{yes}");
    }
    for no in ["print", "(min-width: 701px)", "not screen", "(width < 700px)", "(prefers-color-scheme: dark)", "(unheard-of)", "not (unheard-of: 1) or"] {
        assert!(!applies(no), "{no}");
    }
}

#[test]
fn at_rules_and_nesting() {
    let red = Color::rgb(255, 0, 0);
    let html = "<div class=a><p id=x class=b>";
    assert_eq!(style(html, "@supports (display: grid) and (not (display: unheard-of)) { p { color: red } }").color, red);
    assert_ne!(style(html, "@supports (display: unheard-of) { p { color: red } }").color, red);
    assert_eq!(style(html, ".a { color: blue; .b { color: red } }").color, red);
    assert_eq!(style(html, ".a { > p { &.b { color: red } } }").color, red);
    assert_eq!(style(html, "p { @media screen { color: red } }").color, red);
    assert_eq!(style(html, "@font-face { src: x } @keyframes k { from { top: 0 } } p { color: red }").color, red);
    let s = sheet("@import url(a.css) screen; @import 'b.css'; p { background: url( 'c.png' ) }");
    assert_eq!(s.imports.iter().map(|i| i.url.as_str()).collect::<Vec<_>>(), ["a.css", "b.css"]);
}

#[test]
fn broken_css() {
    let red = Color::rgb(255, 0, 0);
    assert_eq!(style("<p id=x>", "p { color } p { : ; width: ; color: red").color, red);
    assert_eq!(style("<p id=x>", "}} @ ; p {{ color: blue } p { color: red }").color, Color::BLACK);
    assert_eq!(style("<p id=x>", "/* open p{} */ <!-- p { color: red } -->").color, red);
    for css in ["{", "}", "@media", "@media {", "p{a:b", "a[", "a:not(", "\"", "\\", "/*", "url(", "p{width:calc(", "@", "#", "é{é:é}", "p{color:#é12}"] {
        style("<p id=x>", css);
    }
    style("<p id=x>", &"a{".repeat(10_000));
    style("<p id=x>", &format!("p{{width:{}", "calc(".repeat(10_000)));
}

#[test]
fn pseudo_elements_and_defaults() {
    let (doc, styles) = styles(
        "<q id=x title=T>a</q><table><tr><td id=c></table><head><title>t</title></head>",
        "#x::after { content: '[' attr(title) ']'; color: red }",
        Environment::default(),
    );
    let x = doc.by_id("x").unwrap();
    assert_eq!(styles.pseudo(x, PseudoElement::After).unwrap().content.as_deref(), Some("[T]"));
    assert_eq!(styles.pseudo(x, PseudoElement::Before).unwrap().content.as_deref(), Some("“"));
    assert_eq!(styles.get(doc.by_id("c").unwrap()).unwrap().display, Display::TableCell);
    assert_eq!(styles.get(doc.find("title").unwrap()).map(|s| s.display), Some(Display::None));
    assert!(styles.get(NodeId(0)).is_none());
}

#[test]
fn old_attributes() {
    let s = style("<table cellpadding=4><tr><td id=x width=50% bgcolor=ff0000 align=center>", "");
    assert_eq!((s.width, s.background_color, s.text_align), (Length::Percent(50.0), Color::rgb(255, 0, 0), TextAlign::Center));
    assert_eq!(s.padding.left, Length::Px(4.0));
    assert_eq!(style("<table><tr><td id=x width=50>", "td{width:auto}").width, Length::Auto);
}

#[test]
fn floats() {
    let s = style("<span id=x>", "#x{float:left; clear:both}");
    assert_eq!((s.float, s.clear, s.display), (Float::Left, Clear::Both, Display::Block));
    let s = style("<span id=x>", "#x{float:left; position:absolute}");
    assert_eq!(s.float, Float::None, "what is out of the flow does not float");
    assert_eq!(style("<div dir=rtl><p id=x></div>", "#x{float:inline-start}").float, Float::Right);
    assert_eq!(style("<div style='float:left'><p id=x></div>", "").float, Float::None, "not inherited");
    assert_eq!(style("<img id=x align=right>", "").float, Float::Right);
    assert_eq!(style("<br id=x clear=all>", "").clear, Clear::Both);
    assert_eq!(style("<p id=x>", "#x{float:left; float:center}").float, Float::Left);
}

/// Numbers that look random, and are the same each time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        (self.0 >> 33) as usize % sides
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.roll(list.len())]
    }

    fn name(&mut self) -> &'static str {
        self.pick(&["div", "p", "b", "a", ".k", ".l", ".m", "#i", "#j", "*"])
    }

    fn selector(&mut self) -> String {
        let mut out = self.name().to_string();
        for _ in 0..self.roll(4) {
            out += self.pick(&[" ", " > ", " + ", " ~ "]);
            let name = self.name();
            out += &match self.roll(6) {
                0 => format!(":is({name})"),
                1 => format!(":is({name} {})", self.name()),
                2 => format!(":is({name} + {}, .m)", self.name()),
                3 => format!(":not({name})"),
                _ => name.to_string(),
            };
        }
        out
    }

    /// Changes an element of the document, or adds one.
    fn change(&mut self, doc: &mut Document) {
        let nodes: Vec<NodeId> = doc.descendants(doc.body().unwrap()).filter(|&n| doc.element(n).is_some()).collect();
        let node = nodes[self.roll(nodes.len())];
        match self.roll(6) {
            0 => doc.set_attr(node, "class", self.pick(&["k", "l", "k l", "m", ""])),
            1 => doc.set_attr(node, "id", self.pick(&["i", "j", ""])),
            2 => doc.set_attr(node, "style", self.pick(&["color: red", "--v: 9px", "font-size: 2em", "display: none", "background: url(a.png)"])),
            3 => doc.set_attr(node, "title", self.pick(&["one", "two"])),
            4 => doc.remove_attr(node, "style"),
            _ => {
                let name = self.pick(&["div", "p", "b", "a"]);
                let new = doc.create_element(name, Vec::new());
                doc.append(node, new);
            }
        }
    }
}

#[test]
fn remembered_styles_are_the_right_ones() {
    let mut dice = Dice(7);
    let mut doc = parse("<body><div><p><b>x</b></p></div><p>y</p>");
    let mut sheets: Vec<Stylesheet> = Vec::new();
    let mut memory = Memory::default();
    let mut env = Environment::default();
    for round in 0..400 {
        (0..=dice.roll(3)).for_each(|_| dice.change(&mut doc));
        if dice.roll(8) == 0 {
            let mut css = String::new();
            for _ in 0..4 {
                let body = dice.pick(&[
                    "--v: 1px", "--w: var(--v)", "--v: initial", "padding: var(--w, 3px)", "color: inherit; margin: 1em", "font-size: 1.5rem",
                    "display: none", "position: absolute !important", "width: 50vw", "border: var(--v) solid; --v: 4px",
                ]);
                let selector = dice.selector();
                css += &match dice.roll(6) {
                    0 => format!("@layer one {{ {selector} {{ {body} }} }}"),
                    1 => format!("{selector}::before {{ content: attr(title); {body} }}"),
                    2 => format!("{selector}::after {{ content: 'x'; {body} }}"),
                    3 => format!("html {{ {body} }}"),
                    _ => format!("{selector} {{ {body} }}"),
                };
            }
            let at = dice.roll(sheets.len() + 1);
            sheets.insert(at, sheet(&css));
        }
        if dice.roll(20) == 0 && !sheets.is_empty() {
            sheets.remove(dice.roll(sheets.len()));
        }
        if dice.roll(30) == 0 {
            env.width = 500.0 + dice.roll(3) as f32;
        }
        let all: Vec<&Stylesheet> = sheets.iter().collect();
        let cascade = Cascade::new(&all, env);
        let (again, fresh) = (cascade.compute_again(&doc, &[], &mut memory), cascade.compute(&doc, &[]));
        assert!(again == fresh, "round {round}: {}", doc.to_html(Document::ROOT));
    }
}

/// Selectors are sorted out by the names they need before they are tried.
#[test]
fn no_match_is_overlooked() {
    let mut dice = Dice(3);
    let mut found = 0;
    for _ in 0..60 {
        let mut doc = parse("<body><div><p><b>x</b></p></div><p>y</p>");
        (0..25).for_each(|_| dice.change(&mut doc));
        let nodes: Vec<NodeId> = doc.descendants(Document::ROOT).filter(|&n| doc.element(n).is_some()).collect();
        nodes.iter().for_each(|&n| doc.remove_attr(n, "style"));
        let selectors: Vec<String> = (0..20).map(|_| dice.selector()).collect();
        let mut css = String::new();
        for (i, selector) in selectors.iter().enumerate() {
            css += &format!(":where(*) {{ --r{i}: initial }} {selector} {{ --r{i}: 1 }}");
        }
        let sheet = sheet(&css);
        let styles = Cascade::new(&[&sheet], Environment::default()).compute(&doc, &[]);
        for (i, selector) in selectors.iter().enumerate() {
            let parsed = parse_selectors(selector).unwrap();
            for &node in &nodes {
                let Some(style) = styles.get(node) else { continue };
                let matches = Matcher::new(&doc, &[]).matches(&parsed[0], node);
                found += matches as usize;
                assert_eq!(style.custom.get(&format!("--r{i}")).is_some(), matches, "{selector} in {}", doc.to_html(Document::ROOT));
            }
        }
    }
    assert!(found > 500, "{found}");
}

#[test]
fn custom_properties_in_layers() {
    let html = "<div id=a><div id=b><div id=c><div id=x></div></div></div></div>";
    let css = "#a { --one: 1px; --two: 2px; --three: 3px } #b { --two: 20px } #c { --one: initial; --four: var(--two) } #x { --two: 5px;
        margin: var(--one, 9px) var(--two) var(--three) var(--four) }";
    let x = style(html, css);
    assert_eq!([&x.margin.top, &x.margin.right, &x.margin.bottom, &x.margin.left], [&Length::Px(9.0), &Length::Px(5.0), &Length::Px(3.0), &Length::Px(20.0)]);
    let unset = style("<div style='--a: 1px'><p id=x>", "#x { --a: 2px } #x { --a: inherit; width: var(--a) }");
    assert_eq!(unset.width, Length::Px(1.0));
}

#[test]
fn fonts_of_the_page() {
    let css = "@font-face { font-family: 'My Font'; src: url(a.eot); src: local('My Font Bold'), url(a.svg#x) format('svg'), url('a.woff2') format('woff2'), url(a.ttf) format(truetype);
            font-weight: 100 900; font-style: italic; unicode-range: U+0-7F, u+1E00-1E9F,U+4??, U+20AC }
        @media print { @font-face { font-family: No; src: url(no) } } @font-face { font-family: No } @font-face { src: url(no) }
        @font-face { font-family: Two Words; src: url(b) } u+a { color: red } a { width: 1px }";
    let sheet = sheet(css);
    let fonts: Vec<_> = sheet.fonts(&Environment::default()).collect();
    assert_eq!(fonts.len(), 2);
    let url = |u: &str| FontSource::Url(u.into());
    let expected = FontFace {
        family: "My Font".into(),
        sources: vec![FontSource::Local("My Font Bold".into()), url("a.woff2"), url("a.ttf")],
        weight: (100, 900),
        italic: true,
        ranges: vec![(0, 0x7f), (0x1e00, 0x1e9f), (0x400, 0x4ff), (0x20ac, 0x20ac)],
    };
    assert_eq!(**fonts[0], expected);
    assert_eq!((fonts[1].family.as_str(), fonts[1].weight, fonts[1].covers('Ω')), ("Two Words", (400, 400), true));
    assert_eq!(sheet.rules.len(), 2);
}

/// How the element with the id `x` looks.
fn look(css: &str, html: &str) -> ComputedStyle {
    let doc = dust_html::parse(html);
    let sheet = parse_stylesheet(css, &str::to_string);
    let styles = Cascade::new(&[&sheet], Environment::default()).compute(&doc, &[]);
    let x = doc.by_id("x").unwrap();
    (**styles.get(x).unwrap()).clone()
}

#[test]
fn pseudo_elements_and_hosts_do_not_spoil_the_rest() {
    let css = ":root, :host { --a: 5px } *, ::backdrop, ::file-selector-button, ::-webkit-scrollbar { width: var(--a) } p, ::nonsense { width: 9px }";
    assert_eq!(look(css, "<p id=x>").width, Length::Px(5.0));
}

#[test]
fn registered_properties() {
    let css = "@property --w { syntax: '<length>'; inherits: false; initial-value: 7px } @property --i { syntax: '*'; inherits: true; initial-value: 3px } @property --n { syntax: '*'; inherits: false }
        #a { --w: 20px; --i: 30px; --n: 1px } #x { width: var(--w); height: var(--i); margin-top: var(--n, 4px) } #x.y { --i: initial; --w: 8px }";
    let s = look(css, "<div id=a><p id=x></div>");
    assert_eq!((s.width, s.height, s.margin.top), (Length::Px(7.0), Length::Px(30.0), Length::Px(4.0)));
    let s = look(css, "<div id=a><p id=x class=y></div>");
    assert_eq!((s.width, s.height), (Length::Px(8.0), Length::Px(3.0)));
}

#[test]
fn has() {
    let hit = |selector: &str| look(&format!("{selector} {{ width: 1px }}"), "<main><div id=x><p><b class=k></b></p></div><i></i><u></u></main>").width == Length::Px(1.0);
    for yes in ["div:has(b)", "div:has(> p)", "div:has(p .k)", "div:has(+ i)", "div:has(~ u)", "div:has(a, b)", "div:has(> p > b)", "main:has(> div .k) > div", "div:has(+ i + u)", "div:has(p:has(b))", "main:has(.k) > div", "div:not(:has(a))"] {
        assert!(hit(yes), "{yes}");
    }
    for no in ["div:has(> b)", "div:has(> b > .k)", "div:has(main b)", "div:has(> main b)", "div:has(+ u ~ i)", "div:has(p:has(p))", "div:has(+ u)", "div:has(main)", "div:has(div)", "div:not(:has(b))"] {
        assert!(!hit(no), "{no}");
    }
}

#[test]
fn many_has_end_soon() {
    let html = format!("<p id=x>{}", "<b><i>".repeat(200).repeat(20));
    let css: String = (0..200).map(|i| format!("*:has(*:has(.a{i})) {{ width: 1px }} ")).collect();
    look(&css, &html);
}

#[test]
fn newer_colors() {
    let near = |css: &str, wanted: (u8, u8, u8, u8)| {
        let c = look(&format!("#x {{ color: #010203; background-color: {css} }}"), "<p id=x>").background_color;
        let off = [(c.r, wanted.0), (c.g, wanted.1), (c.b, wanted.2), (c.a, wanted.3)].iter().map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(off <= 1, "{css}: {c:?}");
    };
    near("lab(54.29 80.8 69.89)", (255, 0, 0, 255));
    near("lch(100% 0 0 / 50%)", (255, 255, 255, 128));
    near("color(srgb 1 .5 0)", (255, 128, 0, 255));
    near("color-mix(in srgb, red, blue)", (128, 0, 128, 255));
    near("color-mix(in oklab, red 25%, transparent)", (255, 0, 0, 64));
    near("color-mix(in oklab, currentcolor 100%, white)", (1, 2, 3, 255));
    near("color-mix(in srgb, red 20%, blue 20%)", (128, 0, 128, 102));
    near("rgb(from #336699 r g b / 50%)", (0x33, 0x66, 0x99, 128));
    near("rgb(from #336699 b calc(g * 2) 0)", (0x99, 0xcc, 0, 255));
    near("hsl(from #336699 h s calc(l + 20))", (0x66, 0x99, 0xcc, 255));
    near("oklch(from #336699 l c h)", (0x33, 0x66, 0x99, 255));
    near("lab(from #336699 l a b)", (0x33, 0x66, 0x99, 255));
    for bad in ["color-mix(red, blue)", "color-mix(in srgb, red)", "rgb(from red r g)", "rgb(from red q g b)", "rgb(from red calc(r +) g b)", "rgb(from)", "color(x 1 1 1)", "color-mix(in srgb, red 0%, blue 0%)"] {
        assert_eq!(look(&format!("#x {{ background-color: {bad} }}"), "<p id=x>").background_color, Color::TRANSPARENT, "{bad}");
    }
}

#[test]
fn rules_are_kept() {
    // Sheets that come and go give the same as if they were all new.
    let doc = parse("<p id=x class=a>");
    let x = doc.by_id("x").unwrap();
    let sheet = |css: &str| parse_stylesheet(css, &|u| u.to_string());
    let (a, b, c) = (sheet("@layer l { p { width: 1px } } p { height: 1px }"), sheet("p { width: 2px }"), sheet("@layer m { p { height: 9px } } @layer l { .a { margin-top: 3px } }"));
    let mut longer = b.clone();
    longer.append(sheet("p { width: 3px }"));
    let mut sorted = dust_css::Sorted::default();
    let env = Environment::default();
    for sheets in [vec![&a], vec![&a, &b], vec![&a, &longer], vec![&a, &longer, &c], vec![&c, &a], vec![&b], vec![], vec![&b, &a]] {
        let kept = Cascade::again(&sheets, env, &mut sorted).compute(&doc, &[]);
        let new = Cascade::new(&sheets, env).compute(&doc, &[]);
        assert!(kept == new, "{:?}", kept.get(x));
        let width = if sheets.iter().any(|s| std::ptr::eq(*s, &longer)) { 3.0 } else if sheets.iter().any(|s| std::ptr::eq(*s, &b)) { 2.0 } else { 1.0 };
        assert_eq!(kept.get(x).unwrap().width, if sheets.is_empty() { Length::Auto } else { Length::Px(width) });
    }
}

/// Only what was touched is matched again, and that has to be all that can look different.
#[test]
fn nothing_that_was_touched_is_missed() {
    let tests = [
        "", "", "", ":hover", ":first-child", ":last-child", ":nth-child(2n+1)", ":empty", ":not(:empty)", ":has(> .k)", ":has(+ .l)", "[title=one]", "[data-x]",
        ":nth-of-type(2)", ":only-child", ":checked", ":focus-within", ":focus", ":disabled", ":defined", ":popover-open",
    ];
    let mut looked_again = 0;
    for seed in 1..=12 {
        let mut dice = Dice(seed);
        let mut doc = parse("<body><div><p><b>x</b><input></p></div><p>y</p><x-a><b slot=s>1</b><i>2</i></x-a><x-a><p>3</p></x-a>");
        let hosts: Vec<NodeId> = doc.descendants(Document::ROOT).filter(|&n| doc.name(n) == "x-a").collect();
        let mut roots = Vec::new();
        for host in hosts {
            let root = doc.attach_shadow(host, false).unwrap();
            let html = "<div class=k part=a><slot name=s></slot></div><p><slot></slot></p><b part='b'>z</b>";
            for new in dust_html::parse_fragment(&mut doc, html, "div") {
                doc.append(root, new);
            }
            roots.push(root);
        }
        let mut css = [String::new(), String::new()];
        for i in 0..40 {
            let mut selector = String::new();
            for part in 0..=dice.roll(3) {
                if part > 0 {
                    selector += dice.pick(&[" ", " > ", " + ", " ~ "]);
                }
                selector += dice.name();
                selector += dice.pick(&tests);
            }
            let body = dice.pick(&["color: red", "color: blue", "margin: 1em", "font-size: 1.2em", "display: none", "--v: 3px", "padding: var(--v, 1px)"]);
            let shadow = i % 3 == 0;
            let selector = match (shadow, dice.roll(6)) {
                (true, 0) => format!(":host({}{})", dice.name(), dice.pick(&tests)),
                (true, 1) => format!(":host(.l) {selector}"),
                (true, 2) => format!("{} ::slotted({}{})", dice.name(), dice.name(), dice.pick(&tests)),
                (true, 3) => format!(":host-context(.m) {selector}"),
                (false, 0) => format!("x-a{}::part(a)", dice.pick(&tests)),
                _ => selector,
            };
            // Each says its own word, so that no difference is covered by another.
            css[shadow as usize] += &format!("{selector} {{ {body}; --r{i}: 1 }}\n");
        }
        let (page, inner) = (sheet(&css[0]), sheet(&css[1]));
        // The rules stay the same, or everything would count as touched.
        let (mut memory, mut sorted) = (Memory::default(), Sorted::default());
        let mut hovered = Vec::new();
        for round in 0..150 {
            for _ in 0..=dice.roll(2) {
                let nodes: Vec<NodeId> = doc.everything(doc.body().unwrap()).filter(|&n| doc.element(n).is_some() && doc.name(n) != "body").collect();
                let (node, other) = (nodes[dice.roll(nodes.len())], nodes[dice.roll(nodes.len())]);
                match dice.roll(16) {
                    11 => doc.set_focus(Some(node), true),
                    12 => doc.set_focus(None, false),
                    13 if round > 60 => doc.define("x-a"),
                    14 => doc.pop(node, dice.roll(2) == 0),
                    0 | 1 => dice.change(&mut doc),
                    2 => doc.set_attr(node, "class", dice.pick(&["k", "l", "k l", "m", "other", ""])),
                    3 => doc.set_attr(node, "data-x", ""),
                    4 => doc.remove_attr(node, "data-x"),
                    5 if nodes.len() > 14 && !doc.descendants(node).any(|n| doc.name(n) == "x-a") => doc.detach(node),
                    6 | 7 if !doc.composed_ancestors(other).any(|n| n == node) => {
                        let first = doc.children(other).first().copied();
                        if dice.roll(2) == 0 || first.is_none() { doc.append(other, node) } else { doc.insert_before(other, node, first.unwrap()) }
                    }
                    8 => hovered = doc.shown_ancestors(node).collect(),
                    9 => doc.set_attr(node, "slot", dice.pick(&["s", "", "none"])),
                    10 => doc.set_attr(node, "part", dice.pick(&["a", "b", ""])),
                    _ => doc.set_attr(node, "disabled", ""),
                }
            }
            doc.fill_slots();
            let shadows: Vec<_> = roots.iter().map(|&r| (r, vec![&inner])).collect();
            let cascade = Cascade::again(&[&page], Environment::default(), &mut sorted).with_shadows(&shadows, &mut sorted);
            let fresh = cascade.compute(&doc, &hovered);
            for _ in 0..2 {
                let again = cascade.compute_again(&doc, &hovered, &mut memory);
                looked_again += 1;
                assert!(again == fresh, "seed {seed}, round {round}: {}\n{}", doc.to_html(Document::ROOT), css.join("---\n"));
            }
        }
    }
    assert!(looked_again > 1000);
}
