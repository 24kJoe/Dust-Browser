//! Floats. Characters are 10 wide, lines are 20 high, and the window is 400 wide.

use dust_css::{Cascade, Environment, parse_stylesheet};
use dust_layout::*;

struct Page {
    doc: dust_html::Document,
    tree: LayoutTree,
}

fn page(html: &str, css: &str) -> Page {
    let doc = dust_html::parse(&format!("<!DOCTYPE html>{html}"));
    let base = "body{margin:0; font:20px/20px x} p{margin:0} .l{float:left} .r{float:right} .l,.r{width:100px; height:50px}";
    let sheet = parse_stylesheet(&format!("{base}{css}"), &str::to_string);
    let styles = Cascade::new(&[&sheet], Environment { width: 400.0, height: 300.0, ..Environment::default() }).compute(&doc, &[]);
    let tree = layout(&Input { doc: &doc, styles: &styles, text: &FixedMeasure, images: &|_| ImageState::Ready(100.0, 50.0), viewport: (400.0, 300.0) });
    Page { doc, tree }
}

impl Page {
    fn at(&self, id: &str) -> (f32, f32, f32, f32) {
        let r = self.tree.rect_of(self.doc.by_id(id).unwrap()).unwrap_or_else(|| panic!("no box for {id}"));
        (r.x, r.y, r.width, r.height)
    }

    fn xy(&self, id: &str) -> (f32, f32) {
        (self.at(id).0, self.at(id).1)
    }

    /// Every line: where it begins, and its text.
    fn lines(&self) -> Vec<(f32, f32, String)> {
        let mut out: Vec<(f32, f32, String)> = Vec::new();
        self.tree.walk(&mut |b, rect| {
            for line in b.lines.iter().filter(|l| !l.texts.is_empty()) {
                let text = line.texts.iter().map(|t| t.text.as_str()).collect();
                out.push((rect.x + line.texts[0].rect.x, rect.y + line.y, text));
            }
        });
        out
    }

    fn starts(&self) -> Vec<(f32, f32)> {
        self.lines().iter().map(|l| (l.0, l.1)).collect()
    }
}

/// So many words of four letters.
fn words(count: usize) -> String {
    vec!["word"; count].join(" ")
}

#[test]
fn text_flows_around() {
    // 400 fits 8 words, 300 fits 6.
    let p = page(&format!("<div id=f class=l></div><p id=p>{}</p>", words(26)), "");
    assert_eq!(p.xy("f"), (0.0, 0.0));
    assert_eq!(p.starts(), [(100.0, 0.0), (100.0, 20.0), (100.0, 40.0), (0.0, 60.0)]);
    assert_eq!(p.at("p"), (0.0, 0.0, 400.0, 80.0), "the block itself lies under the float");
    let p = page(&format!("<div id=f class=r></div><p>{}</p>", words(26)), "");
    assert_eq!(p.xy("f"), (300.0, 0.0));
    assert_eq!(p.starts(), [(0.0, 0.0), (0.0, 20.0), (0.0, 40.0), (0.0, 60.0)]);
    assert_eq!(p.lines()[0].2, words(6));
    assert_eq!(p.lines()[3].2, words(8));
}

#[test]
fn alignment_counts_what_is_left() {
    let p = page("<div class=l></div><p>word</p>", "p{text-align:center}");
    assert_eq!(p.starts(), [(230.0, 0.0)]);
    let p = page("<div class=r></div><p>word</p>", "p{text-align:right}");
    assert_eq!(p.starts(), [(260.0, 0.0)]);
}

#[test]
fn text_goes_on_around_through_several_blocks() {
    let p = page("<div class=l></div><p>a</p><p>b</p><div><p>c</p><p>d</p></div>", "");
    assert_eq!(p.starts(), [(100.0, 0.0), (100.0, 20.0), (100.0, 40.0), (0.0, 60.0)]);
}

#[test]
fn floats_stand_beside_each_other_and_wrap() {
    let p = page(
        "<div id=a class=l></div><div id=b class=l></div><div id=c class=r></div><div id=d class=l></div><div id=e class=l></div><div id=f class=r></div>",
        "#a{height:80px}",
    );
    assert_eq!((p.xy("a"), p.xy("b"), p.xy("c"), p.xy("d")), ((0.0, 0.0), (100.0, 0.0), (300.0, 0.0), (200.0, 0.0)));
    assert_eq!(p.xy("e"), (100.0, 50.0), "caught by the taller one");
    assert_eq!(p.xy("f"), (300.0, 50.0));
}

#[test]
fn never_above_an_earlier_one() {
    let p = page("<div id=a class=l></div><div id=b class=l></div><div id=c class=r></div>", "#a,#b{width:250px} #c{width:50px}");
    assert_eq!((p.xy("b"), p.xy("c")), ((0.0, 50.0), (350.0, 50.0)));
}

#[test]
fn widths_and_margins() {
    let p = page("<div id=a>word word</div><p id=p>x</p>", "#a{float:left; margin:5px 10px; padding:3px; border:2px solid}");
    assert_eq!(p.at("a"), (10.0, 5.0, 100.0, 30.0));
    assert_eq!(p.starts()[1], (120.0, 0.0));
    // As wide as there is room at most, and percentages are of the container.
    let p = page(&format!("<div id=a>{}</div><div id=b></div>", words(20)), "#a{float:left} #b{float:left; width:25%; height:10px}");
    assert_eq!((p.at("a").2, p.at("b").2), (400.0, 100.0));
}

#[test]
fn in_the_middle_of_a_line() {
    let float = "<span id=f class=l></span>";
    // There is room beside what the line has already.
    let p = page(&format!("<p>word {float}word word</p>"), "");
    assert_eq!((p.xy("f"), p.starts()), ((0.0, 0.0), vec![(100.0, 0.0)]));
    // Here there is none, so it waits for the next line.
    let p = page(&format!("<p>{} {float}{}</p>", words(7), words(7)), "");
    assert_eq!(p.xy("f"), (0.0, 20.0));
    assert_eq!(p.starts(), [(0.0, 0.0), (100.0, 20.0)]);
    let p = page(&format!("<p>{} {float}<span id=g class=l></span></p>", words(8)), "");
    assert_eq!((p.xy("f"), p.xy("g")), ((0.0, 20.0), (100.0, 20.0)));
}

#[test]
fn what_does_not_fit_goes_below() {
    let p = page("<div class=l></div><p>wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww</p>", "");
    assert_eq!(p.starts(), [(0.0, 50.0)]);
    // A tall box in a line needs its room all the way down.
    let p = page("<p>ab</p><div id=f class=l></div><p><img id=i></p>", "#f{margin-top:20px; width:350px} p+p{} #i{height:30px}");
    assert_eq!(p.xy("i"), (0.0, 90.0));
}

#[test]
fn clear() {
    let p = page("<div class=l></div><div class=r id=r></div><p id=a>a</p><p id=b>b</p>", "#r{height:90px} #a{clear:left} #b{clear:both; margin-top:10px}");
    assert_eq!((p.at("a").1, p.at("b").1), (50.0, 90.0));
    let p = page("<div class=l></div><p>a<br clear=all>b</p>", "");
    assert_eq!(p.starts(), [(100.0, 0.0), (0.0, 50.0)]);
    let p = page("<div class=l></div><div class=l id=b></div>", "#b{clear:left}");
    assert_eq!(p.xy("b"), (0.0, 50.0));
    let p = page("<p id=a>a</p>", "#a{clear:both; margin-top:10px}");
    assert_eq!(p.at("a").1, 10.0, "without floats it does nothing");
}

#[test]
fn who_holds_floats() {
    let height = |css: &str| page("<div id=a><div class=l></div></div><p id=p>x</p>", css).at("a").3;
    assert_eq!(height(""), 0.0);
    for css in [
        "#a{overflow:hidden}",
        "#a{display:flow-root}",
        "#a{display:inline-block}",
        "#a{float:left}",
        "#a{position:absolute}",
        "#a::after{content:''; display:block; clear:both}",
        "#a::after{content:''; display:table; clear:both}",
    ] {
        assert_eq!(height(css), 50.0, "{css}");
    }
    let p = page("<table><tr><td id=c><div class=l></div>x</table>", "td{padding:0}");
    assert_eq!(p.at("c").3, 50.0);
    let p = page("<div class=l></div>", "");
    assert_eq!(p.tree.height, 300.0);
}

#[test]
fn boxes_that_keep_clear() {
    let p = page("<div class=l></div><div id=a>x</div>", "#a{overflow:hidden}");
    assert_eq!(p.at("a"), (100.0, 0.0, 300.0, 20.0));
    let p = page("<div class=l></div><div id=a>x</div>", "#a{overflow:hidden; width:350px}");
    assert_eq!(p.xy("a"), (0.0, 50.0));
    let p = page("<div class=l></div><div class=r></div><div id=a></div>", "#a{display:flex; height:10px; margin:0 120px}");
    assert_eq!(p.at("a"), (120.0, 0.0, 160.0, 10.0), "margins may lie under floats");
    let p = page("<div class=l></div><table id=a><tr><td>word</table>", "table{border-spacing:0} td{padding:0}");
    assert_eq!(p.at("a"), (100.0, 0.0, 40.0, 20.0));
    let p = page("<div class=r></div><hr id=a>", "hr{margin:0; border:0; height:5px; overflow:hidden}");
    assert_eq!(p.at("a").2, 300.0);
}

#[test]
fn margins_around_floats() {
    // The place of the text is known only once margins have joined.
    let p = page("<p id=a>a</p><div class=l id=f></div><div id=b><p id=c>c</p></div>", "#a{margin-bottom:10px} #c{margin-top:30px}");
    assert_eq!((p.at("f").1, p.at("c").1), (30.0, 50.0));
    assert_eq!(p.starts()[1], (100.0, 50.0));
    let p = page("<p>a</p><div class=l></div><div></div><p id=c>c</p>", "#c{margin-top:40px}");
    assert_eq!(p.starts()[1], (100.0, 60.0));
    // After something that was moved below floats, margins start anew.
    let p = page("<div class=l></div><p id=a>a</p><p id=b>b</p>", "#a{clear:both; margin:10px 0} #b{margin:20px 0}");
    assert_eq!((p.at("a").1, p.at("b").1), (50.0, 90.0));
}

#[test]
fn not_in_flex_and_grid_or_when_absolute() {
    for display in ["flex", "grid"] {
        let p = page("<div id=a><div class=r id=b></div></div>", &format!("#a{{display:{display}}}"));
        assert_eq!((p.xy("b"), p.at("a").3), ((0.0, 0.0), 50.0), "{display}");
    }
    let p = page("<div class=r id=b></div><p>x</p>", "#b{position:absolute}");
    assert_eq!((p.xy("b"), p.starts()), ((0.0, 0.0), vec![(0.0, 0.0)]));
}

#[test]
fn width_of_what_shrinks() {
    let p = page("<div id=a><div class=l></div><div class=l></div><p>word</p></div>", "#a{float:left}");
    assert_eq!(p.at("a").2, 200.0);
    let p = page("<div id=a><span class=l></span>word</div>", "#a{display:inline-block}");
    assert_eq!(p.at("a").2, 140.0);
}

#[test]
fn old_attributes_and_right_to_left() {
    let p = page("<img id=a align=right><p>x</p>", "");
    assert_eq!(p.xy("a"), (300.0, 0.0));
    let p = page("<div class=r></div><p dir=rtl>word</p>", "");
    assert_eq!(p.starts(), [(260.0, 0.0)]);
    let p = page("<div class=l></div><ul><li>x</ul>", "ul{margin:0; padding:0 0 0 30px}");
    assert!(p.lines()[0].0 == 100.0, "{:?}", p.lines());
}

#[test]
fn columns_of_an_old_page() {
    let p = page(
        "<div id=w><div id=a>a</div><div id=b>b</div><div id=c>c</div><div id=d>d</div></div>",
        "#w{width:300px; margin:0 auto} #a,#b{float:left; width:50%} #a{height:70px} #c{clear:both} #d{margin-left:20px}",
    );
    assert_eq!((p.xy("a"), p.xy("b")), ((50.0, 0.0), (200.0, 0.0)));
    assert_eq!((p.xy("c"), p.xy("d")), ((50.0, 70.0), (70.0, 90.0)));
}

#[test]
fn nesting_takes_no_time() {
    let start = std::time::Instant::now();
    // Empty blocks first make the place of every level a wrong guess.
    let html = format!("<div class=l></div>{}x{}", "<div class=n><i></i><b></b>".repeat(60), "<span class=l></span></div>".repeat(60));
    page(&html, ".n>i,.n>b{display:block; margin:7px 0} .n{margin:3px 0 0 1px}");
    let html = format!("<div class=l></div>{}x{}", "<div class=k><div class=l></div>".repeat(60), "</div>".repeat(60));
    page(&html, ".k{overflow:hidden}");
    let level = "<div class=k><div class=l></div><div class='l m'></div>";
    page(&format!("{}{}{}", level.repeat(40), words(40), "</div>".repeat(40)), ".k{overflow:hidden} .l{width:3px; height:30px} .m{clear:left; width:5px}");
    page(&"<div class=l></div>".repeat(3000), "");
    page(&words(20000), "");
    let html = "<div class=l></div>".repeat(3000) + &words(20000);
    page(&html, "");
    assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
}

#[test]
fn strange_sizes_end() {
    for css in ["width:0", "height:0", "width:9999px", "margin:-200px", "margin-top:-60px", "width:0;height:0", "margin:auto", "width:100%;margin-left:100%"] {
        for more in ["", ".l{clear:both}", "p{word-break:break-all;width:5px}", "p{overflow:auto}"] {
            page(&format!("<div class=l></div><p>{}<span class=r>x</span><span class=l></span></p>", words(30)), &format!(".l,.r{{{css}}}{more}"));
        }
    }
}
