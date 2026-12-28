//! Draws small drawings and looks at the pixels.

use std::rc::Rc;

use dust_render::*;
use dust_svg::Scene;

struct Drawn(Image);

impl Drawn {
    /// Red, green, blue and opacity.
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.0.width + x) * 4) as usize;
        let p = &self.0.pixels[i..];
        [p[2], p[1], p[0], p[3]]
    }
}

const NOTHING: [u8; 4] = [0; 4];
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn draw_with(content: &str, image: &dyn Fn(&str) -> Option<Graphic>) -> Drawn {
    let scene = Scene::parse(&format!("<svg viewBox='0 0 10 10'>{content}</svg>")).unwrap();
    Drawn(rasterize(&scene, &DirectWrite::new().unwrap(), (100.0, 100.0), (100, 100), image).unwrap())
}

fn draw(content: &str) -> Drawn {
    draw_with(content, &|_| None)
}

#[test]
fn fills_and_outlines() {
    let d = draw("<rect x=1 y=1 width=4 height=4 fill=red stroke=blue stroke-width=1 />");
    assert_eq!((d.at(30, 30), d.at(10, 30), d.at(3, 3), d.at(80, 80)), (RED, BLUE, NOTHING, NOTHING));
    let hole = "d='M0 0h10v10H0zM3 3h4v4H3z' fill=red";
    let (winding, even_odd) = (draw(&format!("<path {hole} />")), draw(&format!("<path {hole} fill-rule=evenodd />")));
    assert_eq!((winding.at(50, 50), even_odd.at(50, 50), even_odd.at(10, 10)), (RED, NOTHING, RED));
    let d = draw("<path d='M0 5h10' stroke=red stroke-width=2 stroke-dasharray='2 3'/>");
    assert_eq!((d.at(10, 50), d.at(30, 50), d.at(60, 50)), (RED, NOTHING, RED));
    let d = draw("<path d='M2 5h6' stroke=red stroke-width=2 stroke-linecap=square />");
    assert_eq!((d.at(13, 50), d.at(5, 50)), (RED, NOTHING));
}

#[test]
fn opacity_of_a_group_counts_once() {
    let d = draw("<g opacity=.5><rect width=10 height=10 fill=red /><rect width=5 height=10 fill=red /></g>");
    assert_eq!((d.at(20, 50), d.at(80, 50)), (d.at(80, 50), d.at(80, 50)));
    assert!(d.at(20, 50)[3].abs_diff(128) <= 1);
}

#[test]
fn clips() {
    let d = draw("<clipPath id=c><rect width=3 height=10 /><path d='M7 0h3v10H7z'/></clipPath><rect width=10 height=10 fill=red clip-path='url(#c)'/>");
    assert_eq!((d.at(10, 50), d.at(50, 50), d.at(90, 50)), (RED, NOTHING, RED));
    let d = draw("<clipPath id=c /><rect width=10 height=10 fill=red clip-path='url(#c)'/><clipPath id=u clipPathUnits=objectBoundingBox><rect width=.5 height=1 /></clipPath><rect x=6 width=4 height=10 fill=blue clip-path='url(#u)'/>");
    assert_eq!((d.at(10, 50), d.at(70, 50), d.at(90, 50)), (NOTHING, BLUE, NOTHING));
}

#[test]
fn masks() {
    let red = "<rect width=10 height=10 fill=red mask='url(#m)'/>";
    // Black over white hides again.
    let d = draw(&format!("<mask id=m><rect width=10 height=10 fill=white /><rect width=5 height=10 fill=black /></mask>{red}"));
    assert_eq!((d.at(20, 50), d.at(80, 50)), (NOTHING, RED));
    let d = draw(&format!("<mask id=m style='mask-type: alpha'><rect width=5 height=10 fill=black /></mask>{red}"));
    assert_eq!((d.at(20, 50), d.at(80, 50)), (RED, NOTHING));
    let d = draw(&format!("<g transform='translate(5 0)'><mask id=m maskUnits=userSpaceOnUse x=0 y=0 width=2 height=10><rect width=10 height=10 fill=white /></mask>{red}</g>"));
    assert_eq!((d.at(20, 50), d.at(60, 50), d.at(80, 50)), (NOTHING, RED, NOTHING));
}

#[test]
fn gradients_and_patterns() {
    let stops = "<stop stop-color=red /><stop offset=1 stop-color=blue />";
    let d = draw(&format!("<linearGradient id=g>{stops}</linearGradient><rect x=5 width=5 height=10 fill='url(#g)'/>"));
    assert!(d.at(51, 50)[0] > 245 && d.at(98, 50)[2] > 245);
    let d = draw(&format!("<radialGradient id=g>{stops}</radialGradient><rect width=10 height=10 fill='url(#g)'/>"));
    assert!(d.at(50, 50)[0] > 245 && d.at(1, 1) == BLUE);
    let d = draw("<pattern id=p width=4 height=4 patternUnits=userSpaceOnUse><rect width=2 height=4 fill=red /></pattern><rect width=10 height=10 fill='url(#p)'/>");
    assert_eq!((d.at(10, 50), d.at(30, 50), d.at(50, 50), d.at(70, 50)), (RED, NOTHING, RED, NOTHING));
}

#[test]
fn text_and_images() {
    let ink = |d: &Drawn, from: u32| (0..100).flat_map(|y| (from..from + 50).map(move |x| (x, y))).filter(|&(x, y)| d.at(x, y)[3] > 0).count();
    let d = draw("<text x=5 y=6 font-size=3 fill=red>HH</text>");
    assert!(ink(&d, 0) == 0 && ink(&d, 50) > 100);
    let d = draw("<text x=5 y=6 font-size=3 text-anchor=end>HH</text>");
    assert!(ink(&d, 0) > 100 && ink(&d, 50) < 20);
    let image = "<image x=5 width=5 height=10 href='data:x'/>";
    let square = Graphic::Pixels(Rc::new(Image { width: 1, height: 1, pixels: vec![0, 0, 255, 255] }));
    let d = draw_with(image, &|_| Some(square.clone()));
    assert_eq!((d.at(20, 50), d.at(75, 50), d.at(75, 10)), (NOTHING, RED, NOTHING));
    // One that contains itself is still drawn only a few times.
    let own = Graphic::Vector(Rc::new(Scene::parse(&format!("<svg width=10 height=10><rect width=10 height=10 fill=blue />{image}</svg>")).unwrap()));
    assert_eq!(draw_with(image, &|_| Some(own.clone())).at(75, 50), BLUE);
}

#[test]
fn deep_nesting_needs_little_stack() {
    let run = || {
        let deep = format!("{}<rect width=10 height=10 fill=red />", "<g transform='scale(1)' opacity=.99>".repeat(5000));
        draw(&deep);
    };
    std::thread::Builder::new().stack_size(800 << 10).spawn(run).unwrap().join().unwrap();
}
