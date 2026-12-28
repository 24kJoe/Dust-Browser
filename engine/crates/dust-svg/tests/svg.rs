use dust_css::{Cascade, Color, Environment, Paint};
use dust_svg::*;

fn scene(svg: &str) -> Scene {
    Scene::parse(svg).unwrap()
}

/// Every shape with where it is in the end.
fn shapes(scene: &Scene) -> Vec<(Shape, Bounds)> {
    fn walk(nodes: &[Node], by: &Transform, out: &mut Vec<(Shape, Bounds)>) {
        for node in nodes {
            match node {
                Node::Shape(shape) => out.push((shape.clone(), shape.path.bounds(by).unwrap())),
                Node::Group(group) => walk(&group.nodes, &group.transform.then(by), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&scene.nodes, &Transform::NONE, &mut out);
    out
}

fn place(scene: &Scene, index: usize) -> [i32; 4] {
    let b = shapes(scene)[index].1;
    [b.left, b.top, b.right, b.bottom].map(|v| v.round() as i32)
}

fn color(scene: &Scene, index: usize) -> Option<Color> {
    match shapes(scene)[index].0.fill.as_ref()?.paint {
        FillPaint::Color(color) => Some(color),
        _ => None,
    }
}

const RED: Color = Color::rgb(255, 0, 0);
const BLUE: Color = Color::rgb(0, 0, 255);

#[test]
fn paths() {
    let bounds = |d: &str| {
        let b = Path::parse(d).bounds(&Transform::NONE).unwrap();
        [b.left, b.top, b.right, b.bottom].map(|v| (v * 100.0).round() / 100.0)
    };
    assert_eq!(bounds("M10 10h20v5H0z"), [0.0, 10.0, 30.0, 15.0]);
    assert_eq!(bounds("m1-1.5.5-3-4e0,2"), [-2.5, -4.5, 1.5, -1.5], "numbers without anything between them");
    assert_eq!(bounds("M0 0C0 10 10 10 10 0"), [0.0, 0.0, 10.0, 7.5], "not up to the control points");
    assert_eq!(bounds("M0 0Q5 10 10 0T20 0"), [0.0, -5.0, 20.0, 5.0]);
    assert_eq!(bounds("M0 0A5 5 0 0110 0"), [0.0, -5.0, 10.0, 0.0], "flags right before the next number");
    assert_eq!(bounds("M0 0a1 1 0 1 0 10 0"), [0.0, 0.0, 10.0, 5.0], "radii grow until they reach");
    // After "z", things go on from where the part began.
    assert_eq!(Path::parse("M1 1L5 5zl1 0").segments.last(), Some(&Segment::Line((2.0, 1.0))));
    // Up to a mistake, all is well.
    assert_eq!(Path::parse("M0 0L5 5L6 x L7 7").segments.len(), 2);
    for d in ["", "L5 5", "x", "M", "M0", "M0 0A", "M0 0z z z", "Ma", "M0 0L1e999 0", "M0 0 A 0 0 0 0 0 5 5"] {
        Path::parse(d);
    }
}

#[test]
fn sizes() {
    let size = |attrs: &str| {
        let s = scene(&format!("<svg {attrs} />"));
        (s.size, s.sized, s.shaped)
    };
    assert_eq!(size("width=20 height=10"), ((20.0, 10.0), true, true));
    assert_eq!(size("width='1in' viewBox='0 0 2 1'"), ((96.0, 48.0), true, true));
    assert_eq!(size("viewBox='0,0,24 12'"), ((24.0, 12.0), false, true));
    assert_eq!(size("width='100%' height='100%' viewBox='0 0 24 12'"), ((24.0, 12.0), false, true));
    assert_eq!(size(""), ((300.0, 150.0), false, false));
    // Into the middle of a box of another shape.
    let s = scene("<svg viewBox='10 0 10 10'/>");
    assert_eq!(s.placed((40.0, 20.0)).apply((10.0, 0.0)), (10.0, 0.0));
    let s = scene("<svg viewBox='0 0 10 10' preserveAspectRatio='none'/>");
    assert_eq!(s.placed((40.0, 20.0)).apply((10.0, 10.0)), (40.0, 20.0));
    let s = scene("<svg viewBox='0 0 10 10' preserveAspectRatio='xMinYMax slice'/>");
    assert_eq!(s.placed((40.0, 20.0)).apply((0.0, 10.0)), (0.0, 20.0));
}

#[test]
fn shapes_have_their_places() {
    let s = scene(
        "<svg viewBox='0 0 100 50'><rect x='10%' y='10%' width='50%' height='50%'/><circle cx=5 cy=5 r=5 /><ellipse cx=5 cy=5 rx=2 ry=4 />
         <polygon points='0,0 4,0 4,3'/><line x2=7 y2=8 stroke=red /><rect width=-1 height=5 /><circle r=0 />
         <g transform='translate(10 20) scale(2)'><rect width=1 height=2 transform='rotate(90)'/></g>
         <svg x=50 width=50 height=50 viewBox='0 0 10 10'><rect width=10 height=10 /></svg></svg>",
    );
    let all: Vec<_> = (0..shapes(&s).len()).map(|i| place(&s, i)).collect();
    assert_eq!(all, [[10, 5, 60, 30], [0, 0, 10, 10], [3, 1, 7, 9], [0, 0, 4, 3], [0, 0, 7, 8], [6, 20, 10, 22], [50, 0, 100, 50]]);
    let line = &shapes(&s)[4].0;
    assert!(line.fill.is_none() && line.stroke.as_ref().unwrap().width == 1.0);
}

#[test]
fn styles_come_from_everywhere() {
    let s = scene(
        "<?xml version='1.0'?><!DOCTYPE svg PUBLIC 'x' 'y' [ <!ENTITY c \"blue\"> ]>
         <svg><style><![CDATA[ .a { fill: red } ]]></style><g fill='&c;'><path class=a d='M0 0h1v1'/><path d='M0 0h1v1'/>
         <path d='M0 0h1v1' style='fill: none; stroke: currentColor; stroke-width: 3' color='red'/><path d='M0 0h1v1' fill='url(#no) blue'/>
         <path d='M0 0h1v1' fill='url(#no)'/></g><path d='M0 0h1v1' fill='context-fill'/><path d='M0 0h1v1' display=none /></svg>",
    );
    assert_eq!((color(&s, 0), color(&s, 1), color(&s, 2)), (Some(RED), Some(BLUE), None));
    let stroke = shapes(&s)[2].0.stroke.clone().unwrap();
    assert_eq!((stroke.width, stroke.fill.paint), (3.0, FillPaint::Color(RED)));
    assert_eq!((color(&s, 3), color(&s, 4), color(&s, 5)), (Some(BLUE), None, Some(Color::BLACK)));
    assert_eq!(shapes(&s).len(), 6);
}

#[test]
fn used_shapes_inherit_from_where_they_are_used() {
    let s = scene(
        "<svg fill=red><defs><g fill=blue><path id=a d='M0 0h1v1'/><path id=b fill=lime d='M0 0h1v1'/></g>
         <symbol id=c viewBox='0 0 2 2'><path d='M0 0h2v2'/></symbol></defs>
         <use href='#a'/><use xlink:href='#b' x=5 y=6 /><use href='#c' width=20 height=20 fill=blue /><use href='#none'/></svg>",
    );
    assert_eq!((color(&s, 0), color(&s, 1), color(&s, 2)), (Some(RED), Some(Color::rgb(0, 255, 0)), Some(BLUE)));
    assert_eq!((place(&s, 1), place(&s, 2)), ([5, 6, 6, 7], [0, 0, 20, 20]));
}

#[test]
fn gradients_take_from_each_other() {
    let s = scene(
        "<svg><linearGradient id=a><stop offset='10%' stop-color=red /><stop offset=.5 style='stop-color: blue; stop-opacity: .5'/><stop offset=0 stop-color=red /></linearGradient>
         <radialGradient id=b xlink:href='#a' cx=.25 gradientTransform='scale(2)' spreadMethod=reflect /><linearGradient id=c><stop stop-color=red /></linearGradient>
         <rect width=10 height=20 fill='url(#a)'/><rect width=10 height=20 fill='url(#b)'/><rect width=1 height=1 fill='url(#c)'/><rect id=d width=1 height=1 fill='url(#d)'/></svg>",
    );
    let gradient = |i: usize| match shapes(&s)[i].0.fill.clone().unwrap().paint {
        FillPaint::Gradient(g) => g,
        other => panic!("{other:?}"),
    };
    let (a, b) = (gradient(0), gradient(1));
    assert_eq!(a.stops, [(0.1, RED), (0.5, Color::rgba(0, 0, 255, 128)), (0.5, RED)]);
    assert_eq!((a.line, a.transform.apply((1.0, 1.0))), (Line::Linear { from: (0.0, 0.0), to: (1.0, 0.0) }, (10.0, 20.0)));
    assert_eq!((b.stops.len(), b.spread, b.transform.apply((1.0, 1.0))), (3, Spread::Reflect, (20.0, 40.0)));
    assert_eq!((color(&s, 2), shapes(&s)[3].0.fill.is_none()), (Some(RED), true));
}

#[test]
fn text_is_cut_into_runs() {
    let s = scene("<svg><text x=10 y=20 text-anchor=middle font-size=12>\n  one <tspan font-weight=bold>two</tspan>\n <tspan x=0 dy=1em>three</tspan> </text><text x='1 2 3'>ab</text></svg>");
    let Node::Text(runs) = &s.nodes[0] else { panic!() };
    let texts: Vec<_> = runs.iter().map(|r| (r.text.as_str(), r.x, r.y, r.shift.1, r.weight)).collect();
    assert_eq!(texts, [("one ", Some(10.0), Some(20.0), 0.0, 400), ("two", None, None, 0.0, 700), (" ", None, None, 0.0, 400), ("three", Some(0.0), None, 12.0, 400)]);
    let Node::Text(runs) = &s.nodes[1] else { panic!() };
    assert_eq!(runs.iter().map(|r| r.x).collect::<Vec<_>>(), [Some(1.0), Some(2.0)]);
}

#[test]
fn files_load_nothing() {
    let s = scene("<svg><image width=5 height=5 href='https://tracker.test/a.png'/><image width=5 height=5 href='data:image/png;base64,AA'/></svg>");
    assert_eq!(s.images, ["data:image/png;base64,AA"]);
}

#[test]
fn circles_and_floods_end() {
    let start = std::time::Instant::now();
    for svg in [
        "<svg><g id=a><use href='#a'/></g><use href='#a'/></svg>",
        "<svg><use id=a href='#b'/><use id=b href='#a'/></svg>",
        "<svg><mask id=m><rect width=1 height=1 mask='url(#m)'/></mask><rect width=1 height=1 mask='url(#m)'/></svg>",
        "<svg><pattern id=p width=1 height=1><rect width=1 height=1 fill='url(#p)'/></pattern><rect width=1 height=1 fill='url(#p)'/></svg>",
        "<svg><clipPath id=c clip-path='url(#c)'><use href='#c'/></clipPath><rect width=1 height=1 clip-path='url(#c)'/></svg>",
        "<svg><linearGradient id=g href='#h'/><linearGradient id=h href='#g'/><rect width=1 height=1 fill='url(#g)'/></svg>",
        "<svg viewBox='0 0 0 0'><rect width=1e39 height=1 /></svg>",
        "<svg",
    ] {
        Scene::parse(svg);
    }
    // Each level has ten times what is in the one before.
    let mut bomb = String::from("<svg><g id=x0><rect width=1 height=1 /></g>");
    for i in 1..20 {
        bomb += &format!("<g id=x{i}>{}</g>", format!("<use href='#x{}'/>", i - 1).repeat(10));
    }
    Scene::parse(&(bomb + "</svg>"));
    Scene::parse(&format!("<svg>{}<rect width=1 height=1 /></svg>", "<g opacity=.5>".repeat(5000)));
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

#[test]
fn undisplayed_parts_of_a_page_can_be_used() {
    let doc = dust_html::parse("<div style='display: none'><svg><path id=a d='M0 0h1v1'/></svg></div><svg id=s style='fill: red'><use href='#a'/></svg>");
    let styles = Cascade::new(&[], Environment::default()).compute(&doc, &[]);
    assert_eq!(styles.get(doc.by_id("s").unwrap()).unwrap().svg.fill, Paint::Color(RED));
    let resolve = |url: &str| url.to_string();
    let s = Reader::new(&doc, &styles, &resolve).scene(doc.by_id("s").unwrap(), Some((30.0, 30.0))).unwrap();
    assert_eq!((s.size, color(&s, 0)), ((30.0, 30.0), Some(RED)));
}

#[test]
fn knows_svg_when_it_sees_it() {
    assert!(is_svg(b"<svg xmlns='x'/>") && is_svg(b"\xef\xbb\xbf<?xml version='1.0'?>\n<!-- a --><svg/>") && is_svg(b"<!DOCTYPE svg><SVG/>"));
    assert!(!is_svg(b"<!DOCTYPE html><p>") && !is_svg(b"\x89PNG") && !is_svg(b""));
}
