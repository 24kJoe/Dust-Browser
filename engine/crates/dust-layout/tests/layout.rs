use dust_css::{Cascade, Environment, parse_stylesheet};
use dust_html::{NodeId, parse};
use dust_layout::*;

/// A page without margins, in a font where every character is 10 wide and lines are 20 high.
const BASE: &str = "body{margin:0; font:20px/20px x} p,ul{margin:0}";

struct Page {
    doc: dust_html::Document,
    tree: LayoutTree,
}

fn page_in(html: &str, css: &str, viewport: (f32, f32)) -> Page {
    let doc = parse(&format!("<!DOCTYPE html>{html}"));
    let sheet = parse_stylesheet(&format!("{BASE}{css}"), &str::to_string);
    let env = Environment { width: viewport.0, height: viewport.1, ..Environment::default() };
    let styles = Cascade::new(&[&sheet], env).compute(&doc, &[]);
    let images = |node: NodeId| match doc.attr(node, "src") {
        Some("ok") => ImageState::Ready(100.0, 50.0),
        Some("bad") => ImageState::Failed,
        _ => ImageState::Loading,
    };
    let tree = layout(&Input { doc: &doc, styles: &styles, text: &FixedMeasure, images: &images, viewport });
    Page { doc, tree }
}

fn page(html: &str, css: &str) -> Page {
    page_in(html, css, (400.0, 300.0))
}

impl Page {
    /// x, y, width and height of the element with this id.
    fn at(&self, id: &str) -> (f32, f32, f32, f32) {
        let r = self.tree.rect_of(self.doc.by_id(id).unwrap()).unwrap_or_else(|| panic!("no box for {id}"));
        let round = |v: f32| (v * 100.0).round() / 100.0;
        (round(r.x), round(r.y), round(r.width), round(r.height))
    }

    /// Every piece of text with its place.
    fn texts(&self) -> Vec<(String, f32, f32)> {
        let mut out = Vec::new();
        self.tree.walk(&mut |b, rect| {
            out.extend(b.lines.iter().flat_map(|l| &l.texts).map(|t| (t.text.clone(), rect.x + t.rect.x, rect.y + t.rect.y)));
        });
        out
    }

    fn lines(&self) -> Vec<String> {
        let mut out: Vec<(f32, String)> = Vec::new();
        for (text, _, y) in self.texts() {
            match out.last_mut() {
                Some((last, line)) if *last == y => line.push_str(&text),
                _ => out.push((y, text)),
            }
        }
        out.into_iter().map(|(_, l)| l).collect()
    }
}

#[test]
fn blocks_stack() {
    let p = page("<div id=a>one</div><div id=b><p id=c>two</div>", "#b{padding:10px; border:1px solid; margin:5px}");
    assert_eq!(p.at("a"), (0.0, 0.0, 400.0, 20.0));
    assert_eq!(p.at("b"), (5.0, 25.0, 390.0, 42.0));
    assert_eq!(p.at("c"), (16.0, 36.0, 368.0, 20.0));
}

#[test]
fn widths_and_heights() {
    let p = page(
        "<div id=a></div><div id=b></div><div id=c></div><div id=d><div id=e></div></div>",
        "#a{width:50%; height:10px; margin:0 auto} #b{width:100px; padding:10px; box-sizing:border-box; height:30px; margin-left:auto}
         #c{max-width:100px; min-height:5px} #d{height:40px} #e{height:50%; width:calc(100% - 100px)}",
    );
    assert_eq!(p.at("a"), (100.0, 0.0, 200.0, 10.0));
    assert_eq!(p.at("b"), (300.0, 10.0, 100.0, 30.0));
    assert_eq!(p.at("c"), (0.0, 40.0, 100.0, 5.0));
    assert_eq!(p.at("e"), (0.0, 45.0, 300.0, 20.0));
}

#[test]
fn margins_collapse() {
    let p = page(
        "<div id=a><p id=b>1</p></div><div></div><p id=c>2</p><div id=d><p id=e>3</p></div>",
        "#b{margin:30px 0 10px} #c{margin:20px 0} #d{overflow:hidden; margin-top:-5px} #e{margin:7px 0}",
    );
    assert_eq!(p.at("a").1, 30.0);
    assert_eq!(p.at("b").1, 30.0);
    assert_eq!(p.at("c").1, 70.0);
    // -5 takes away from the 20 above; the margins in a box that clips stay inside.
    assert_eq!(p.at("d"), (0.0, 105.0, 400.0, 34.0));
    assert_eq!(p.at("e").1, 112.0);
}

#[test]
fn empty_blocks_let_margins_through() {
    let p = page("<p>1</p><p id=e></p><p id=x>2</p>", "p{margin:10px 0}");
    assert_eq!(p.at("x").1, 40.0);
}

#[test]
fn text_wraps_and_collapses() {
    let p = page("<div id=a>  one   two\n three <b>four</b>  five </div>", "#a{width:100px}");
    assert_eq!(p.lines(), ["one two", "three four", "five"]);
    assert_eq!(p.at("a").3, 60.0);
    let p = page("<div id=a>one <b>two</b><i>three</i></div>", "#a{width:80px}");
    // There is no space between "two" and "three", so they go to the next line together.
    assert_eq!(p.lines(), ["one", "twothree"]);
}

#[test]
fn white_space() {
    assert_eq!(page("<pre>a  b\n  c</pre>", "").lines(), ["a  b", "  c"]);
    assert_eq!(page("<div>one two three</div>", "div{width:50px; white-space:nowrap}").lines(), ["one two three"]);
    assert_eq!(page("<div>a<br>b<br><br>c</div>", "").texts().last().unwrap().2, 60.0);
    assert_eq!(page("<div>aaaaaaaaaa</div>", "div{width:45px; overflow-wrap:anywhere}").lines(), ["aaaa", "aaaa", "aa"]);
    assert_eq!(page("<div>aaaaaaaaaa b</div>", "div{width:45px}").lines(), ["aaaaaaaaaa", "b"]);
    assert_eq!(page("<div>漢字漢字漢字</div>", "div{width:45px}").lines(), ["漢字漢字", "漢字"]);
    assert_eq!(page("<div>abcdefghij</div>", "div{width:55px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis}").lines(), ["abcd…"]);
}

#[test]
fn text_alignment() {
    let x = |css: &str| page("<div>abcd</div>", css).texts()[0].1;
    assert_eq!(x("div{text-align:center}"), 180.0);
    assert_eq!(x("div{text-align:right}"), 360.0);
    assert_eq!(x("div{direction:rtl}"), 360.0);
    assert_eq!(x("div{direction:rtl; text-align:left}"), 0.0);
    assert_eq!(x("div{text-indent:30px}"), 30.0);
    let p = page("<div>aa bb cc dd</div>", "div{width:100px; text-align:justify}");
    assert_eq!(p.texts().iter().find(|t| t.0 == "cc").unwrap().1, 80.0);
}

#[test]
fn right_to_left_lines_run_backwards() {
    let p = page("<div dir=rtl>ab <b>cd</b> ef</div>", "");
    let texts = p.texts();
    assert_eq!((texts[0].1, texts[1].1), (370.0, 350.0));
    assert!(texts[2].1 < texts[1].1);
}

#[test]
fn inline_boxes() {
    let p = page("a<span id=s>bc</span>d<img id=i src=ok>e", "#s{padding:0 5px; border:1px solid; margin:0 2px}");
    assert_eq!(p.at("s"), (12.0, 33.0, 32.0, 22.0));
    assert_eq!(p.at("i"), (56.0, 0.0, 100.0, 50.0));
    // Text stands on the same baseline as the image.
    assert_eq!(p.texts().last().unwrap().2, 50.0 - 16.0);
    let p = page("a<span id=b>xx<br>yy</span>", "#b{display:inline-block; padding:5px}");
    assert_eq!(p.at("b"), (10.0, 0.0, 30.0, 50.0));
}

#[test]
fn a_block_cuts_an_inline_element() {
    let p = page("<span>a<div id=d>b</div>c</span>", "");
    assert_eq!(p.lines(), ["a", "b", "c"]);
    assert_eq!(p.at("d"), (0.0, 20.0, 400.0, 20.0));
}

#[test]
fn images() {
    let size = |attrs: &str, css: &str| {
        let r = page(&format!("<img id=i {attrs}>"), css).at("i");
        (r.2, r.3)
    };
    assert_eq!(size("src=ok", ""), (100.0, 50.0));
    assert_eq!(size("src=ok width=50", ""), (50.0, 25.0));
    assert_eq!(size("src=ok", "img{height:100px}"), (200.0, 100.0));
    assert_eq!(size("src=ok width=1000", "img{max-width:100%; height:auto}"), (400.0, 200.0));
    assert_eq!(size("src=wait width=40 height=30", ""), (40.0, 30.0));
    assert_eq!(size("src=wait width=800 height=400", "img{max-width:100%; height:auto}"), (400.0, 200.0));
    assert_eq!(page("<img src=bad alt='a cat'>", "").lines(), ["a cat"]);
    // One that is a box has the size it is given, picture or not.
    assert_eq!(size("src=bad alt=x", "body{margin:0} img{display:inline-block; width:100%; height:40px}"), (400.0, 40.0));
    // Parts of an unknown width count as much as no width while that is found out.
    let p = page("<div id=f><p><img id=i src=ok></p></div>", "* {margin:0} #f {display:flex} img {display:block; width:100%; height:100%; aspect-ratio:2; min-width:10%}");
    assert_eq!((p.at("i").2, p.at("i").3), (100.0, 50.0));
}

#[test]
fn lists() {
    let p = page("<ol start=3><li>a<li value=9>b<li>c</ol>", "");
    let mut markers = Vec::new();
    p.tree.walk(&mut |b, _| markers.extend(b.marker.as_ref().map(|m| (m.text.clone(), m.rect.x < 0.0))));
    assert_eq!(markers, [("3.".into(), true), ("9.".into(), true), ("10.".into(), true)]);
}

#[test]
fn relative_and_absolute() {
    let p = page(
        "<div id=a><div id=b></div><div id=c>x</div><div id=d></div><div id=e></div></div>",
        "#a{position:relative; margin:10px; height:100px; border:5px solid} #b{position:relative; left:3px; top:4px; height:10px}
         #c{position:absolute; right:10px; bottom:0} #d{position:absolute; inset:10px 20px; margin:1px} #e{position:absolute; width:10px; height:10px}",
    );
    assert_eq!(p.at("a"), (10.0, 10.0, 380.0, 110.0));
    assert_eq!(p.at("b"), (18.0, 19.0, 370.0, 10.0));
    assert_eq!(p.at("c"), (365.0, 95.0, 10.0, 20.0));
    assert_eq!(p.at("d"), (36.0, 26.0, 328.0, 78.0));
    assert_eq!(p.at("e"), (15.0, 25.0, 10.0, 10.0));
}

#[test]
fn centered_by_translate_and_by_margins() {
    let css = "#a{position:absolute; top:50%; left:50%; width:100px; height:50px; transform:translate(-50%, -50%)}
               #b{position:fixed; inset:0; margin:auto; width:100px; height:50px}";
    let p = page("<div id=a></div><div id=b></div>", css);
    assert_eq!(p.at("a"), (150.0, 125.0, 100.0, 50.0));
    assert_eq!(p.at("b"), (150.0, 125.0, 100.0, 50.0));
}

#[test]
fn flex_grow_shrink_and_basis() {
    let html = "<div id=f><div id=a>a</div><div id=b>b</div><div id=c>c</div></div>";
    let p = page(html, "#f{display:flex; gap:10px} #a{flex:1} #b{flex:2} #c{width:80px}");
    assert_eq!((p.at("a"), p.at("b"), p.at("c")), ((0.0, 0.0, 100.0, 20.0), (110.0, 0.0, 200.0, 20.0), (320.0, 0.0, 80.0, 20.0)));
    let p = page(html, "#f{display:flex} #a{width:300px} #b{width:300px} #c{width:100px; flex-shrink:0}");
    assert_eq!((p.at("a").2, p.at("b").2, p.at("c").2), (150.0, 150.0, 100.0));
    let p = page(html, "#f{display:flex} #a{flex:1; max-width:50px} #b{flex:1} #c{flex:1; min-width:200px}");
    assert_eq!((p.at("a").2, p.at("b").2, p.at("c").2), (50.0, 150.0, 200.0));
}

#[test]
fn flex_items_do_not_shrink_below_their_words() {
    let p = page("<div id=f><div id=a>abcdefghij</div><div id=b></div></div>", "#f{display:flex; width:100px} #a{width:200px} #b{width:900px}");
    assert_eq!(p.at("a").2, 100.0);
}

#[test]
fn flex_alignment() {
    let html = "<div id=f><div id=a></div><div id=b></div></div>";
    let place = |css: &str| {
        let p = page(html, &format!("#f{{display:flex; height:100px; {css}}} #a,#b{{width:50px; height:20px}}"));
        (p.at("a").0, p.at("a").1, p.at("b").0, p.at("b").1)
    };
    assert_eq!(place("justify-content:center; align-items:center"), (150.0, 40.0, 200.0, 40.0));
    assert_eq!(place("justify-content:space-between; align-items:flex-end"), (0.0, 80.0, 350.0, 80.0));
    assert_eq!(place("justify-content:space-around"), (75.0, 0.0, 275.0, 0.0));
    assert_eq!(place("flex-direction:row-reverse"), (350.0, 0.0, 300.0, 0.0));
    assert_eq!(place("flex-direction:column; justify-content:flex-end; align-items:center"), (175.0, 60.0, 175.0, 80.0));
    assert_eq!(place("direction:rtl"), (350.0, 0.0, 300.0, 0.0));
    let p = page(html, "#f{display:flex} #a,#b{width:50px; height:20px} #b{margin-left:auto}");
    assert_eq!(p.at("b").0, 350.0);
}

#[test]
fn flex_stretch_and_wrap() {
    let html = "<div id=f><div id=a>a</div><div id=b>b<br>b</div><div id=c>c</div></div>";
    let p = page(html, "#f{display:flex}");
    assert_eq!((p.at("a").3, p.at("f").3), (40.0, 40.0));
    let p = page(html, "#f{display:flex; flex-wrap:wrap; gap:5px} #f>div{width:180px}");
    assert_eq!((p.at("b").0, p.at("c")), (185.0, (0.0, 45.0, 180.0, 20.0)));
}

#[test]
fn a_page_with_a_footer_at_the_bottom() {
    let p = page(
        "<main id=m><section id=a>a</section><footer id=b>b</footer></main>",
        "#m{display:flex; flex-direction:column; min-height:100vh} #a{flex:1}",
    );
    assert_eq!((p.at("a").3, p.at("b").1), (280.0, 280.0));
}

#[test]
fn grid_tracks() {
    let html = "<div id=g><div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div></div>";
    let p = page(html, "#g{display:grid; grid-template-columns:100px 1fr 2fr; gap:10px 5px}");
    assert_eq!((p.at("a"), p.at("b"), p.at("c")), ((0.0, 0.0, 100.0, 20.0), (105.0, 0.0, 96.67, 20.0), (206.67, 0.0, 193.33, 20.0)));
    assert_eq!(p.at("d"), (0.0, 30.0, 100.0, 20.0));
    let p = page(html, "#g{display:grid; grid-template-columns:repeat(auto-fill, minmax(120px, 1fr))}");
    assert_eq!((p.at("c").0, p.at("d").1), (266.67, 20.0));
    let p = page(html, "#g{display:grid; grid-template-columns:auto auto; grid-template-rows:50px; grid-auto-rows:30px}");
    assert_eq!((p.at("b"), p.at("d")), ((200.0, 0.0, 200.0, 50.0), (200.0, 50.0, 200.0, 30.0)));
}

#[test]
fn grid_placement() {
    let html = "<div id=g><div id=a>a</div><div id=b>b</div><div id=c>c</div></div>";
    let p = page(html, "#g{display:grid; grid-template-columns:repeat(4, 100px)} #a{grid-column:2 / span 2} #b{grid-column:1 / -1} #c{grid-row:1; grid-column:4}");
    assert_eq!((p.at("a"), p.at("b"), p.at("c")), ((100.0, 0.0, 200.0, 20.0), (0.0, 20.0, 400.0, 20.0), (300.0, 0.0, 100.0, 20.0)));
    let p = page(
        html,
        "#g{display:grid; grid-template:'h h' 40px 's m' auto / 100px 1fr} #a{grid-area:m} #b{grid-area:h} #c{grid-area:s}",
    );
    assert_eq!((p.at("a"), p.at("b"), p.at("c")), ((100.0, 40.0, 300.0, 20.0), (0.0, 0.0, 400.0, 40.0), (0.0, 40.0, 100.0, 20.0)));
}

#[test]
fn wide_items_over_flexible_tracks() {
    // The wide one does not push the tracks apart that it lies over.
    let html = "<div id=g><div id=a><p style='width: 380px'></p></div><div id=b>b</div></div>";
    let p = page(html, "#g{display:grid; grid-template-columns:[all-start] 1fr [in-start] minmax(0, 200px) [in-end] 1fr [all-end]} #a{grid-column:all} #b{grid-column:in}");
    assert_eq!((p.at("a").2, p.at("b").0, p.at("b").2), (400.0, 100.0, 200.0));
}

#[test]
fn grid_alignment() {
    let p = page(
        "<div id=g><div id=a>a</div><div id=b>b</div></div>",
        "#g{display:grid; height:100px; grid-template-columns:1fr 1fr; place-items:center} #b{justify-self:end; align-self:start}",
    );
    assert_eq!((p.at("a"), p.at("b")), ((95.0, 40.0, 10.0, 20.0), (390.0, 0.0, 10.0, 20.0)));
}

#[test]
fn tables() {
    let p = page(
        "<table id=t cellspacing=0 cellpadding=0><tr><td id=a>aa<td id=b>bbbb<tr><td id=c colspan=2>c<tr><td id=d rowspan=2>d<td>e<tr><td id=f>f</table>",
        "",
    );
    assert_eq!(p.at("t"), (0.0, 0.0, 60.0, 80.0));
    assert_eq!((p.at("b"), p.at("c")), ((20.0, 0.0, 40.0, 20.0), (0.0, 20.0, 60.0, 20.0)));
    assert_eq!((p.at("d"), p.at("f")), ((0.0, 40.0, 20.0, 40.0), (20.0, 60.0, 40.0, 20.0)));
    let p = page("<table width=100% cellspacing=0 cellpadding=0><tr><td id=a width=25%>a<td id=b>b</table>", "");
    assert_eq!((p.at("a").2, p.at("b").2), (100.0, 300.0));
}

#[test]
fn how_far_a_page_reaches() {
    let p = page("<div style='height:1000px'></div>", "");
    assert_eq!((p.tree.width, p.tree.height), (400.0, 1000.0));
    let p = page("<div style='width:500px'></div><div style='width:50px; overflow:hidden'><p style='width:900px'>x</div>", "");
    assert_eq!(p.tree.width, 500.0);
}

#[test]
fn deep_and_nested_pages_finish_on_a_small_stack() {
    // The main thread of a Windows program has one megabyte, and the caller needs some of it.
    let work = || {
        for css in ["", "div{display:flex}", "div{display:flex; flex-direction:column}", "div{display:grid}", "div{display:inline-block}", "div{position:absolute}"] {
            page(&"<div>x".repeat(1000), css);
        }
        page(&"<table><tr><td>".repeat(300), "");
        page(&"<ul><li>".repeat(300), "");
        page(&"<b><i>".repeat(300), "");
    };
    std::thread::Builder::new().stack_size(800 << 10).spawn(work).unwrap().join().unwrap();
}

#[test]
fn odd_sizes_do_no_harm() {
    page("<table><tr><td colspan=99999999 rowspan=99999999>a</table>", "");
    page("<div style='display:grid; grid-template-columns:repeat(99999999, 1px)'><p style='grid-column:99999999 / span 99999'>a</div>", "");
    page("<div style='display:grid; grid-template-columns:repeat(auto-fill, 0px)'>a<p>b</div>", "");
    page("<div style='width:1e30px; margin:-1e30px; padding:1e30px; font-size:1e30px'>a</div>", "");
    page_in("<div>one two</div>", "", (0.0, 0.0));
}

#[test]
fn drawings_with_only_a_shape_fill_their_place() {
    let p = page("<div id=w><svg id=a viewBox='0 0 20 10'></svg></div><svg id=b viewBox='0 0 20 10' width=2em></svg>", "#w{width:200px} svg{vertical-align:top}");
    assert_eq!(p.at("a"), (0.0, 0.0, 200.0, 100.0));
    assert_eq!((p.at("b").2, p.at("b").3), (40.0, 20.0));
    let p = page("<svg id=a></svg><svg id=b height=30 viewBox='0 0 10 10'></svg>", "");
    assert_eq!((p.at("a").2, p.at("a").3, p.at("b").2), (300.0, 150.0, 30.0));
    let p = page("<div id=f><svg id=a viewBox='0 0 20 10'></svg></div>", "#f{float:left}");
    assert_eq!(p.at("f").2, 300.0, "nothing to fill");
}

#[test]
fn fields_have_their_own_size() {
    let css = "input, textarea, select { font: 10px/10px x; border: 0; padding: 5px } input { width: 40px } option { padding: 0 }";
    let p = page(
        "<div id=l>a<input id=i><input id=t style='height: 30px' value=x></div><textarea id=a rows=3>1 2 3</textarea>
         <select id=s size=2><option>1<option>2<option>3</select>",
        css,
    );
    // Empty or not, a line high; and on the line of the text next to it.
    assert_eq!((p.at("i").2, p.at("i").3), (50.0, 20.0));
    assert_eq!(p.at("t").3, 40.0);
    assert_eq!(p.at("i").1 + 10.0, p.at("t").1 + 20.0);
    assert_eq!((p.at("a").3, p.at("s").3), (40.0, 30.0));
}

#[test]
fn grid_items_may_be_smaller_than_their_content() {
    let html = "<div id=g><div id=a>a</div><div id=b><div id=c>c</div></div></div>";
    let wide = |css: &str| page(html, &format!("#g {{ display: grid; grid-template-columns: 100px auto }} #c {{ width: 900px }} {css}")).at("b").2;
    assert_eq!(wide(""), 900.0);
    assert_eq!(wide("#b { min-width: 0 }"), 300.0);
    assert_eq!(wide("#b { min-width: 350px }"), 350.0);
    assert_eq!(wide("#b { overflow: hidden }"), 300.0);
    assert_eq!(wide("#g { grid-template-columns: 100px min-content } #b { min-width: 0 }"), 900.0);
}

#[test]
fn growing_in_a_column_of_open_height() {
    let css = "#c { display: flex; flex-direction: column } #a { flex: 1 1; overflow: auto } #b { flex: 1 1 0px; overflow: hidden }";
    let p = page("<div id=c><div id=a><p style='height: 40px; margin: 0'></div><div id=b><p style='height: 40px; margin: 0'></div></div>", css);
    assert_eq!((p.at("a").3, p.at("b").3), (40.0, 0.0));
}

#[test]
fn containers_do_not_ask_what_is_inside() {
    let css = "#g { display: grid } #c { container-type: inline-size } #w { width: 900px; height: 30px } #f { float: left; container: box / size } #i { width: 50px; height: 50px }";
    let p = page("<div id=g><div id=c><div id=w></div></div></div><div id=f><div id=i></div></div>", css);
    assert_eq!((p.at("c"), p.at("f")), ((0.0, 0.0, 400.0, 30.0), (0.0, 30.0, 0.0, 0.0)));
}

#[test]
fn texts_cut_off_after_some_lines() {
    const CSS: &str = "p{margin:0} #d{display:-webkit-box; -webkit-box-orient:vertical; -webkit-line-clamp:2; overflow:hidden; width:100px}";
    let text = "aaaa bbbb cccc dddd eeee ffff";
    let one = page(&format!("<div id=d>{text}</div>"), CSS);
    let height = |p: &Page| p.at("d").3;
    let line = height(&page("<div id=d>a</div>", CSS));
    assert_eq!((height(&one), &one.lines()[..2]), (2.0 * line, &["aaaa bbbb".to_string(), "cccc dddd…".into()][..]));
    assert_eq!(page(&format!("<div id=d>{text}</div>"), &format!("{CSS} #d{{width:95px}}")).lines()[1], "cccc ddd…");
    // Room for the dots, elements inside, and a text that is short enough.
    assert_eq!(page("<div id=d>aaaa bbbb cccc <b>ddd</b> eeee ffff</div>", CSS).lines()[1], "cccc ddd…");
    assert_eq!(page("<div id=d>aaaa bbbb cccc dddd </div>", CSS).lines(), ["aaaa bbbb", "cccc dddd"]);
    // Blocks inside count together.
    assert_eq!(height(&page("<div id=d><p>aaaa</p><p>bbbb</p><p>cccc</p></div>", CSS)), 2.0 * line);
    // The three only work together.
    assert_eq!(height(&page(&format!("<div id=d>{text}</div>"), &format!("{CSS} #d{{display:block}}"))), 3.0 * line);
}

#[test]
fn white_space_is_no_flex_item() {
    let p = page("<div id=f>\n\n  <i></i>\n  <b id=b>x</b> </div>", "#f{display:flex; white-space:pre}");
    let f = p.at("f");
    assert_eq!((p.at("b").0, p.at("b").3), (f.0, f.3));
    assert_eq!(p.lines(), ["x"]);
}
