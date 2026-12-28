//! Draws small pages into memory and looks at the pixels.

use std::rc::Rc;

use dust_css::{Cascade, Environment, parse_stylesheet};
use dust_html::NodeId;
use dust_layout::{Font, ImageState, Input, Rect, TextMeasure, layout};
use dust_render::*;

struct Drawn {
    image: Image,
    list: DisplayList,
}

impl Drawn {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.image.width + x) * 4) as usize;
        let p = &self.image.pixels[i..];
        [p[2], p[1], p[0]]
    }

    fn is_like(&self, x: u32, y: u32, color: [u8; 3]) -> bool {
        self.at(x, y).iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 3)
    }

    /// The part of an area that is not white.
    fn ink(&self, x: u32, y: u32, width: u32, height: u32) -> f32 {
        let dark = (y..y + height).flat_map(|y| (x..x + width).map(move |x| (x, y))).filter(|&(x, y)| self.at(x, y) != WHITE).count();
        dark as f32 / (width * height) as f32
    }
}

const WHITE: [u8; 3] = [255; 3];
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 128, 0];
const BLUE: [u8; 3] = [0, 0, 255];

fn draw_with(html: &str, scale: f32, scroll: (f32, f32), selected: bool) -> Drawn {
    let doc = dust_html::parse(&format!("<!DOCTYPE html>{html}"));
    let css = doc.find("style").map_or(String::new(), |s| doc.text_content(s));
    let sheet = parse_stylesheet(&format!("body {{ margin: 0 }} {css}"), &|s| s.to_string());
    let styles = Cascade::new(&[&sheet], Environment { width: 100.0, height: 100.0, scale, ..Environment::default() }).compute(&doc, &[]);
    let text = Rc::new(DirectWrite::new().unwrap());
    // One picture for everything: 2 by 2, red and green over blue and white.
    let pixels = [[0, 0, 255, 255], [0, 128, 0, 255], [255, 0, 0, 255], [255, 255, 255, 255]].concat();
    let picture = Rc::new(Image { width: 2, height: 2, pixels });
    let tree = layout(&Input { doc: &doc, styles: &styles, text: &*text, images: &|_| ImageState::Ready(2.0, 2.0), viewport: (100.0, 100.0) });
    let input = PaintInput { image_of: &|_| Some("p".into()), frame_of: &|_| false, image_size: &|_| Some(ImageSize::fixed(2.0, 2.0)), scrolled: &|_| (0.0, 0.0), view: Rect::new(scroll.0, scroll.1, 100.0, 100.0), over: &|_, _| None, mark_of: &|_| None, order_of: &|n| n.0 };
    let list = DisplayList::new(&tree, &input);
    let selection = selected.then_some(Selection { start: (NodeId(0), 0), end: (NodeId(usize::MAX), 0), order: (0, usize::MAX) });
    let mut surface = Surface::in_memory(text, ((100.0 * scale) as u32, (100.0 * scale) as u32), scale).unwrap();
    surface.draw(&Frame { id: 0, text: None, inside: &|_, _| {}, list: &list, scroll, selection, image: &|_| Some(Graphic::Pixels(picture.clone())), overlays: &[] }).unwrap();
    Drawn { image: surface.pixels().unwrap(), list }
}

fn draw(html: &str) -> Drawn {
    draw_with(html, 1.0, (0.0, 0.0), false)
}

#[test]
fn backgrounds_and_borders() {
    let d = draw("<div style='width: 40px; height: 20px; background: red; border: 5px solid blue'></div>");
    assert_eq!((d.at(2, 2), d.at(5, 5), d.at(44, 24), d.at(49, 29)), (BLUE, RED, RED, BLUE));
    assert_eq!((d.at(50, 10), d.at(10, 30)), (WHITE, WHITE));
    let d = draw("<div style='width: 40px; height: 20px; border: solid; border-width: 10px 0 0 10px; border-color: red green green blue'></div>");
    assert_eq!((d.at(20, 5), d.at(5, 20), d.at(20, 15)), (RED, BLUE, WHITE));
    // They meet in a slanted line.
    assert_eq!((d.at(8, 2), d.at(2, 8)), (RED, BLUE));
}

#[test]
fn the_background_of_the_body_fills_the_window() {
    let d = draw("<body style='background: green'><p>x");
    assert_eq!(d.at(99, 99), GREEN);
}

#[test]
fn rounded_corners() {
    let d = draw("<div style='width: 40px; height: 40px; border-radius: 50%; background: red'></div>");
    assert_eq!((d.at(1, 1), d.at(38, 38), d.at(20, 20), d.at(20, 1)), (WHITE, WHITE, RED, RED));
    let d = draw("<div style='width: 40px; height: 40px; border-radius: 20px 0 0 0; background: red'></div>");
    assert_eq!((d.at(1, 1), d.at(38, 1), d.at(1, 38)), (WHITE, RED, RED));
    // Contents are cut off along the curve too.
    let d = draw("<div style='width: 40px; height: 40px; border-radius: 50%; overflow: hidden'><div style='background: red; height: 40px'></div></div>");
    assert_eq!((d.at(1, 1), d.at(20, 20)), (WHITE, RED));
}

#[test]
fn gradients() {
    let d = draw("<div style='width: 100px; height: 20px; background: linear-gradient(to right, red, blue)'></div>");
    assert!(d.at(2, 5)[0] > 240 && d.at(97, 5)[2] > 240);
    assert!(d.is_like(50, 5, [127, 0, 128]), "{:?}", d.at(50, 5));
    let d = draw("<div style='width: 100px; height: 20px; background: linear-gradient(90deg, red 50%, blue 50%)'></div>");
    assert_eq!((d.at(45, 5), d.at(55, 5)), (RED, BLUE));
    let d = draw("<div style='width: 100px; height: 100px; background: radial-gradient(red, blue)'></div>");
    assert!(d.at(50, 50)[0] > 240 && d.at(1, 1)[2] > 240);
    let d = draw("<div style='width: 80px; height: 10px; background: repeating-linear-gradient(90deg, red 0 10px, blue 10px 20px)'></div>");
    assert_eq!((d.at(5, 5), d.at(15, 5), d.at(45, 5), d.at(75, 5)), (RED, BLUE, RED, BLUE));
}

#[test]
fn images() {
    let d = draw("<img style='display: block; width: 100px; height: 100px'>");
    assert_eq!((d.at(5, 5), d.at(95, 5), d.at(5, 95), d.at(95, 95)), (RED, GREEN, BLUE, WHITE));
    let d = draw("<img style='display: block; width: 100px; height: 20px; object-fit: contain'>");
    assert_eq!((d.at(5, 5), d.at(42, 3), d.at(95, 5)), (WHITE, RED, WHITE));
    // Repeated every 40 pixels, or not at all.
    let d = draw("<div style='width: 100px; height: 40px; background: url(p); background-size: 40px 40px'></div>");
    assert_eq!((d.at(3, 3), d.at(43, 3), d.at(83, 3)), (d.at(43, 3), d.at(83, 3), d.at(3, 3)));
    let d = draw("<div style='width: 100px; height: 40px; background: url(p) right / 40px 40px no-repeat'></div>");
    assert_eq!(d.at(30, 10), WHITE);
    assert!(d.is_like(63, 3, RED), "{:?}", d.at(63, 3));
}

#[test]
fn what_lies_above_what() {
    let d = draw(
        "<style>div { position: absolute; width: 40px; height: 40px }</style>
         <div style='background: red; z-index: 2'></div><div style='background: blue; left: 20px; z-index: 1'></div>
         <div style='background: green; left: 40px; z-index: -1'></div><p style='background: white; width: 100px; height: 20px; margin: 0'></p>",
    );
    assert_eq!((d.at(30, 10), d.at(50, 10)), (RED, BLUE));
    assert_eq!((d.at(70, 10), d.at(70, 30)), (WHITE, GREEN), "below the flow with a negative z-index");
    // Everything in a box with a z-index stays together.
    let d = draw(
        "<style>div { position: absolute; width: 40px; height: 40px }</style>
         <div style='z-index: 1'><div style='z-index: 99; background: red'></div></div><div style='z-index: 2; background: blue'></div>",
    );
    assert_eq!(d.at(10, 10), BLUE);
}

#[test]
fn opacity_is_that_of_the_whole() {
    let d = draw("<div style='opacity: .5; width: 40px; height: 40px; background: red'><div style='background: blue; height: 20px'></div></div>");
    assert!(d.is_like(10, 10, [127, 127, 255]) && d.is_like(10, 30, [255, 127, 127]), "{:?} {:?}", d.at(10, 10), d.at(10, 30));
}

#[test]
fn clipping() {
    let html = |style: &str| format!("<div style='width: 40px; height: 40px; overflow: hidden; {style}'><div style='position: absolute; width: 90px; height: 90px; background: red'></div></div>");
    assert_eq!(draw(&html("position: relative")).at(60, 60), WHITE);
    assert_eq!(draw(&html("")).at(60, 60), RED, "it does not hang on the box that clips");
}

#[test]
fn shadows_lie_outside_only() {
    let d = draw("<div style='margin: 30px; width: 40px; height: 40px; box-shadow: 10px 10px red'></div>");
    assert_eq!((d.at(75, 75), d.at(50, 50), d.at(25, 25)), (RED, WHITE, WHITE));
    let d = draw("<div style='margin: 30px; width: 40px; height: 40px; box-shadow: 0 0 20px black'></div>");
    let (near, far) = (d.at(50, 72)[0], d.at(50, 80)[0]);
    assert!(near < far && far < 255, "{near} {far}");
}

#[test]
fn text_is_drawn_where_it_was_laid_out() {
    let d = draw("<p style='margin: 0; font: 20px Arial'>Hill</p>");
    let rect = d.list.texts[0].rect;
    assert!(rect.width > 20.0 && rect.width < 50.0, "{rect:?}");
    assert!(d.ink(0, 0, rect.width as u32, rect.height as u32) > 0.1);
    assert_eq!(d.ink(rect.width as u32 + 2, 0, 40, 100), 0.0);
    assert_eq!(d.ink(0, rect.height as u32 + 2, 100, 50), 0.0);
    let d = draw("<p style='margin: 0; font: 20px Arial; color: red; text-decoration: underline'>&nbsp;&nbsp;&nbsp;&nbsp;</p>");
    assert!((15..24).any(|y| d.at(10, y) == RED));
    assert_eq!(draw("<p style='visibility: hidden'>Hill</p>").ink(0, 0, 100, 100), 0.0);
}

#[test]
fn selected_text_has_a_background() {
    let d = draw_with("<p style='margin: 0; font: 20px Arial'>&nbsp;x</p>", 1.0, (0.0, 0.0), true);
    let [r, _, b] = d.at(2, 10);
    assert!(b > 220 && r < 200);
}

#[test]
fn scale_and_scrolling() {
    let html = "<div style='height: 50px'></div><div style='height: 20px; background: red'></div><div style='height: 200px'></div>
                <div style='position: fixed; top: 0; right: 0; width: 10px; height: 10px; background: blue'></div>";
    let d = draw_with(html, 2.0, (0.0, 0.0), false);
    assert_eq!((d.image.width, d.at(20, 99), d.at(20, 100), d.at(20, 139), d.at(20, 140)), (200, WHITE, RED, RED, WHITE));
    let d = draw_with(html, 1.0, (0.0, 40.0), false);
    assert_eq!((d.at(20, 9), d.at(20, 10), d.at(20, 30)), (WHITE, RED, WHITE));
    assert_eq!(d.at(95, 5), BLUE, "fixed boxes stay");
}

#[test]
fn measuring_text() {
    let text = DirectWrite::new().unwrap();
    let font = |rtl: bool| Font { families: ["Arial".to_string()].into(), size: 16.0, weight: 400, italic: false, letter_spacing: 0.0, rtl };
    let f = font(false);
    assert!(text.width("W", &f) > text.width("i", &f));
    assert!((text.width("ab ", &f) - text.width("ab", &f)) > 2.0, "spaces at the end count");
    let spaced = Font { letter_spacing: 5.0, ..f.clone() };
    assert!((text.width("abcd", &spaced) - text.width("abcd", &f) - 20.0).abs() < 0.1);
    let m = text.metrics(&f);
    assert!(m.ascent > 10.0 && m.descent > 2.0 && m.ascent + m.descent < 24.0);
    // Places in the text are in bytes, whatever the characters.
    for sample in ["hello", "héllo wörld", "日本語", "a🎉b"] {
        assert_eq!(text.offset_at(sample, &f, -5.0), 0);
        assert_eq!(text.offset_at(sample, &f, 1000.0), sample.len(), "{sample}");
        for (at, _) in sample.char_indices().skip(1) {
            let x: f32 = text.ranges(sample, &f, 0..at).iter().map(|r| r.0 + r.1).fold(0.0, f32::max);
            assert_eq!(text.offset_at(sample, &f, x + 0.5), at, "{sample} at {at}");
        }
    }
    // Right to left, the start is at the right.
    let hebrew = "שלום";
    assert_eq!(text.offset_at(hebrew, &font(true), 1000.0), 0);
    assert_eq!(text.offset_at(hebrew, &font(true), -5.0), hebrew.len());
    // Unknown fonts and strange sizes are no reason to fail.
    for size in [0.0, 0.01, 1e9] {
        text.width("x", &Font { families: ["No such font".to_string()].into(), size, ..f.clone() });
    }
}

#[test]
fn pictures_survive_being_written_and_read() {
    let image = Image { width: 2, height: 1, pixels: vec![1, 2, 3, 255, 200, 100, 0, 255] };
    let path = std::env::temp_dir().join(format!("dust-render-test-{}.png", std::process::id()));
    save_png(&image, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(decode_image(&bytes).unwrap() == image);
    assert!(decode_image(&bytes[..20]).is_err());
    assert!(decode_image(b"no picture").is_err());
}

#[test]
fn floats_lie_over_backgrounds_and_under_what_is_positioned() {
    let d = draw(
        "<div style='float: left; width: 40px; height: 40px; background: red'></div><div style='background: blue; height: 40px'></div>
         <div style='position: absolute; left: 0; top: 20px; width: 20px; height: 20px; background: green'></div>",
    );
    assert_eq!((d.at(30, 10), d.at(60, 10), d.at(10, 30)), (RED, BLUE, GREEN));
    let d = draw("<div style='overflow: hidden; width: 30px'><div style='float: left; width: 60px; height: 40px; background: red'></div></div>");
    assert_eq!((d.at(20, 10), d.at(40, 10)), (RED, WHITE));
}

#[test]
fn masks_of_boxes() {
    // The picture has no transparent part, so where it is not repeated is what counts.
    let d = draw("<div style='width: 60px; height: 40px; background: red; mask: url(p) 0 0 / 20px 20px no-repeat'></div>");
    assert_eq!((d.at(10, 10), d.at(30, 10), d.at(10, 30)), (RED, WHITE, WHITE));
    let d = draw("<div style='width: 100px; height: 40px; background: red; -webkit-mask-image: linear-gradient(90deg, black 50%, transparent 50%)'>x</div>");
    assert_eq!((d.at(40, 30), d.at(60, 30)), (RED, WHITE));
    let d = draw_with("<div style='height: 50px'></div><div style='width: 100px; height: 300px; background: red; mask-image: linear-gradient(black, black)'></div>", 1.0, (0.0, 100.0), false);
    assert_eq!((d.at(50, 0), d.at(50, 99)), (RED, RED), "scrolled");
    let d = draw("<div style='width: 40px; height: 40px; background: red; mask: none'></div>");
    assert_eq!(d.at(10, 10), RED);
}

#[test]
fn turned_and_stretched() {
    // A bar of 40 by 10 around (50, 50), stood up.
    let bar = |css: &str| draw(&format!("<style>#x {{ position: absolute; left: 30px; top: 45px; width: 40px; height: 10px; background: red; {css} }}</style><div id=x></div>"));
    let d = bar("transform: rotate(90deg)");
    assert_eq!((d.at(50, 32), d.at(50, 68), d.at(32, 50), d.at(68, 50)), (RED, RED, WHITE, WHITE));
    assert!(d.list.hit(50.0, 32.0, (0.0, 0.0)).unwrap().node != d.list.hit(32.0, 50.0, (0.0, 0.0)).and_then(|h| h.node));
    let d = bar("rotate: 90deg; scale: 1 2");
    assert_eq!((d.at(41, 50), d.at(59, 50), d.at(38, 50)), (RED, RED, WHITE));
    let d = bar("transform: scale(.5); transform-origin: 0 0");
    assert_eq!((d.at(31, 46), d.at(48, 48), d.at(52, 48), d.at(40, 52)), (RED, RED, WHITE, WHITE));
    let d = bar("transform: scale(0)");
    assert_eq!((d.at(50, 50), d.ink(0, 0, 100, 100)), (WHITE, 0.0));
    // The last one comes first.
    let d = bar("transform: translate(0, 30px) rotate(90deg)");
    assert_eq!((d.at(50, 62), d.at(50, 98), d.at(50, 58)), (RED, RED, WHITE));
    // What it can't make sense of is left out.
    assert_eq!(bar("transform: translate(0, 30px); transform: spin(3)").at(50, 80), RED);
}

#[test]
fn turned_with_what_is_inside() {
    let html = "<div style='transform: rotate(90deg); width: 100px; height: 100px; overflow: hidden'>
        <div style='width: 50px; height: 200px; background: red'></div><div style='opacity: .5'></div></div>";
    let d = draw(html);
    assert_eq!((d.at(50, 25), d.at(2, 25), d.at(97, 25), d.at(50, 75)), (RED, RED, RED, WHITE));
    let d = draw("<div style='transform: rotate(45deg); width: 100px; height: 100px'><div style='overflow: hidden; width: 100px; height: 100px'><div style='width: 300px; height: 300px; background: red'></div></div></div>");
    assert_eq!((d.at(50, 50), d.at(5, 5), d.at(95, 95)), (RED, WHITE, WHITE), "cut off along its own edges");
}

#[test]
fn round_borders_in_two_colors() {
    let d = draw("<div style='width: 60px; height: 60px; margin: 10px; border: 10px solid blue; border-top-color: red; border-radius: 50%'></div>");
    // In the middle of the ring: at the top, on the left, and on both sides of where they meet.
    let on_ring = |degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        d.at((50.0 + 35.0 * cos) as u32, (50.0 - 35.0 * sin) as u32)
    };
    assert_eq!([90.0, 60.0, 125.0, 180.0, 270.0, 145.0, 35.0].map(on_ring), [RED, RED, RED, BLUE, BLUE, BLUE, BLUE]);
    assert_eq!((d.at(50, 50), d.at(11, 11)), (WHITE, WHITE));
}
