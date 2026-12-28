//! Fonts that pages bring along. Those of Windows stand in for them, under other names.

use std::rc::Rc;
use std::sync::Arc;

use dust_css::{Environment, FontFace, parse_stylesheet};
use dust_layout::{Font, TextMeasure};
use dust_render::{DirectWrite, unpack_font};

fn faces(css: &str) -> Vec<Arc<FontFace>> {
    parse_stylesheet(css, &str::to_string).fonts(&Environment::default()).cloned().collect()
}

fn font(families: &[&str], weight: u16, italic: bool) -> Font {
    Font { families: families.iter().map(|f| f.to_string()).collect(), size: 40.0, weight, italic, letter_spacing: 0.0, rtl: false }
}

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/Fonts/{name}", std::env::var("WINDIR").unwrap())).unwrap()
}

fn page() -> Rc<DirectWrite> {
    DirectWrite::for_page(&Rc::new(DirectWrite::new().unwrap()))
}

#[test]
fn are_asked_for_when_a_text_needs_them() {
    let text = page();
    let css = "@font-face { font-family: One; src: url(one.svg) format('svg'), url(one.woff2) format('woff2'), url(one.ttf) }
        @font-face { font-family: Two; src: url(two) }";
    let faces = faces(css);
    assert!(text.set_faces(&faces));
    assert!(!text.set_faces(&faces), "still the same");
    let one = font(&["one", "Arial"], 400, false);
    let arial = text.width("Hello", &font(&["Arial"], 400, false));
    assert!(text.take_missing().is_empty());
    assert_eq!(text.width("Hello", &one), arial, "until it is there, the next one steps in");
    text.width("Hello again", &one);
    assert_eq!(text.take_missing(), ["one.woff2"]);
    text.add_file("one.woff2", Some(b"This is no font at all."));
    assert_eq!(text.width("Hello", &one), arial);
    assert_eq!(text.take_missing(), ["one.ttf"], "then the next address");
    text.add_file("one.ttf", Some(&file("Inkfree.ttf")));
    let ink = text.width("Hello", &font(&["Ink Free"], 400, false));
    assert_eq!(text.width("Hello", &one), ink);
    assert_ne!(ink, arial);
    assert_eq!(text.metrics(&one), text.metrics(&font(&["Ink Free"], 400, false)));
    assert!(text.take_missing().is_empty());
    // Without the font, all is as before.
    assert!(text.set_faces(&[]));
    assert_eq!(text.width("Hello", &one), arial);
}

#[test]
fn belong_to_one_page() {
    let shared = Rc::new(DirectWrite::new().unwrap());
    let (a, b) = (DirectWrite::for_page(&shared), DirectWrite::for_page(&shared));
    let (one, arial) = (font(&["One", "Arial"], 400, false), font(&["Arial"], 400, false));
    a.set_faces(&faces("@font-face { font-family: One; src: url(a) }"));
    a.width("x", &one);
    a.add_file("a", Some(&file("Inkfree.ttf")));
    assert_ne!(a.width("Hello", &one), a.width("Hello", &arial));
    assert_eq!(b.width("Hello", &one), b.width("Hello", &arial));
}

#[test]
fn can_be_split_by_characters() {
    let text = page();
    text.set_faces(&faces(
        "@font-face { font-family: One; src: url(latin); unicode-range: U+0000-00FF, U+2000-206F }
         @font-face { font-family: One; src: url(lines); unicode-range: U+250?, U+2510-257F }",
    ));
    let one = font(&["One", "Arial"], 400, false);
    text.width("abc", &one);
    assert_eq!(text.take_missing(), ["latin"]);
    text.add_file("latin", Some(&file("Inkfree.ttf")));
    text.width("abc ─│┼", &one);
    assert_eq!(text.take_missing(), ["lines"]);
    text.add_file("lines", Some(&file("cour.ttf")));
    let (ink, courier) = (font(&["Ink Free"], 400, false), font(&["Courier New"], 400, false));
    assert_eq!(text.width("abc", &one), text.width("abc", &ink));
    assert!((text.width("─│┼", &one) - text.width("─│┼", &courier)).abs() < 0.1);
}

#[test]
fn come_in_weights() {
    let text = page();
    text.set_faces(&faces(
        "@font-face { font-family: Many; src: url(many); font-weight: 300 700 }
         @font-face { font-family: Lone; src: local('No Such Font'), local(Arial) }",
    ));
    for (weight, italic, expected) in [(100, false, "light"), (300, false, "light"), (450, false, "normal"), (600, false, "bold"), (900, false, "bold"), (700, true, "slanted")] {
        let text = page();
        text.set_faces(&faces(
            "@font-face { font-family: Some; src: url(light); font-weight: 300 } @font-face { font-family: Some; src: url(normal) }
             @font-face { font-family: Some; src: url(bold); font-weight: bold } @font-face { font-family: Some; src: url(slanted); font-style: italic }",
        ));
        text.width("x", &font(&["Some"], weight, italic));
        assert_eq!(text.take_missing(), [expected], "{weight}");
    }
    // One file can hold all weights.
    text.width("x", &font(&["Many"], 400, false));
    text.add_file("many", Some(&file("SegUIVar.ttf")));
    let widths: Vec<f32> = [300, 400, 700].map(|w| text.width("Hello world", &font(&["Many"], w, false))).into();
    assert!(widths[0] < widths[1] && widths[1] < widths[2], "{widths:?}");
    assert_eq!(text.width("Hello world", &font(&["Many"], 900, false)), widths[2]);
    assert_eq!(text.width("Hello", &font(&["Lone"], 400, false)), text.width("Hello", &font(&["Arial"], 400, false)));
}

/// Packs a font without making it smaller, which the format allows.
fn pack(font: &[u8]) -> Vec<u8> {
    let long = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap());
    let count = u16::from_be_bytes([font[4], font[5]]) as usize;
    let mut tables: Vec<[u32; 4]> = (0..count).map(|i| std::array::from_fn(|k| long(12 + i * 16 + k * 4))).collect();
    tables.sort_by_key(|t| t[0]);
    let mut data = Vec::new();
    let mut places = Vec::new();
    for [tag, sum, at, length] in tables {
        let start = 44 + count * 20 + data.len();
        places.extend([tag, start as u32, length, length, sum]);
        data.extend(&font[at as usize..(at + length) as usize]);
        data.resize(data.len().next_multiple_of(4), 0);
    }
    let size = 12 + count * 16 + data.len();
    let mut out = [0x774f4646, long(0), (44 + count * 20 + data.len()) as u32, (count as u32) << 16, size as u32, 0x10000, 0, 0, 0, 0, 0].map(u32::to_be_bytes).concat();
    places.iter().for_each(|p| out.extend(p.to_be_bytes()));
    out.extend(data);
    out
}

#[test]
fn are_unpacked() {
    let font = file("Inkfree.ttf");
    assert_eq!(unpack_font(&font).unwrap(), font);
    let packed = pack(&font);
    let unpacked = unpack_font(&packed).unwrap();
    assert_eq!(&unpacked[..4], &font[..4]);
    // One that says it is huge, and ones that are broken, are left alone.
    let mut huge = packed.clone();
    huge[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(unpack_font(&huge).is_none());
    let text = page();
    for cut in [0, 3, 12, 43, 60, 500, packed.len() / 2] {
        let _ = unpack_font(&packed[..cut]).map(|f| text.add_file("x", Some(&f)));
        text.add_file("x", Some(&font[..cut]));
    }
}
