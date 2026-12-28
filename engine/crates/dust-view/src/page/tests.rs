use dust_layout::FixedMeasure;

use super::*;

/// A page in a window of 200 by 100, in letters 5 wide and 10 high.
fn page(html: &str) -> Page {
    let html = format!("<!DOCTYPE html><style>* {{ margin: 0 }} body {{ font: 10px/10px x }}</style>{html}");
    let mut page = Page::new(&html, Url::parse("https://site.test/dir/page").unwrap(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    page.update();
    page
}

fn urls(page: &mut Page) -> Vec<String> {
    page.take_wanted().iter().map(|w| w.url().to_string()).collect()
}

fn sheet(page: &mut Page, wanted: &Wanted, css: &str) {
    let Wanted::Sheet(index, url) = wanted else { panic!("{wanted:?} is no sheet") };
    page.receive(Loaded::sheet(*index, Some((url.clone(), css.into()))));
}

fn picture(width: u32, height: u32) -> Image {
    Image { width, height, pixels: vec![255; (width * height * 4) as usize] }
}

#[test]
fn asks_for_what_it_needs() {
    let mut p = page(
        "<link rel=stylesheet href=a.css><link rel='alternate stylesheet' href=no.css><link rel=icon href=no.ico>
         <img src=/b.png><img src=/b.png><img srcset='c.png 1x, d.png 2x'><img src='file:///C:/secret.png'>
         <div style=\"background: url('../e.png')\">x</div><div style='display: none; background: url(no.png)'></div>",
    );
    assert_eq!(urls(&mut p), ["https://site.test/dir/a.css", "https://site.test/b.png", "https://site.test/dir/c.png", "https://site.test/e.png"]);
    p.update();
    assert!(urls(&mut p).is_empty(), "nothing is asked for twice");
}

#[test]
fn base_changes_where_links_lead() {
    let mut p = page("<base href='https://other.test/x/'><img src=a.png><a href=b>link</a>");
    assert_eq!(urls(&mut p), ["https://other.test/x/a.png"]);
    assert_eq!(p.link_at((5.0, 5.0)).unwrap().0.to_string(), "https://other.test/x/b");
}

#[test]
fn sheets_apply_in_the_order_of_the_document() {
    let mut p = page("<link rel=stylesheet href=a.css><style>#x { width: 20px }</style><div id=x>x</div>");
    let wanted = p.take_wanted();
    assert!(p.is_waiting_for_styles());
    sheet(&mut p, &wanted[0], "@import 'b.css'; @import 'print.css' print; #x { width: 10px; height: 10px }");
    assert!(p.is_waiting_for_styles(), "imports count too");
    let imports = p.take_wanted();
    assert_eq!(imports.len(), 2);
    sheet(&mut p, &imports[0], "#x { height: 50px; margin-left: 7px }");
    sheet(&mut p, &imports[1], "#x { margin-left: 99px }");
    assert!(!p.is_waiting_for_styles());
    p.update();
    let x = p.doc.by_id("x").unwrap();
    assert_eq!(p.tree.as_ref().unwrap().rect_of(x), Some(Rect::new(7.0, 0.0, 20.0, 10.0)));
}

#[test]
fn sheets_that_import_themselves_end() {
    let mut p = page("<link rel=stylesheet href=a.css>");
    let mut loaded = 0;
    loop {
        let wanted = p.take_wanted();
        if wanted.is_empty() {
            break;
        }
        for w in &wanted {
            sheet(&mut p, w, "@import 'a.css'; @import 'a.css';");
            loaded += 1;
        }
    }
    assert!(loaded <= MAX_SHEETS && !p.is_waiting_for_styles());
}

#[test]
fn images_take_their_room_once_they_are_there() {
    let mut p = page("<img src=a.png style='display: block'><p id=after>x</p>");
    let after = p.doc.by_id("after").unwrap();
    p.receive(Loaded::Image("https://site.test/dir/a.png".into(), Some(picture(30, 40))));
    p.update();
    assert_eq!(p.tree.as_ref().unwrap().rect_of(after).unwrap().y, 40.0);
}

#[test]
fn scrolls_no_further_than_the_page_goes() {
    let mut p = page("<div style='height: 500px'></div>");
    assert!(p.scroll_to((50.0, 9999.0)));
    assert_eq!(p.scroll(), (0.0, 400.0));
    assert!(!p.scroll_to((0.0, 400.0)));
    // A higher window shows more, so there is less to scroll.
    p.resize((200.0, 300.0), 1.0);
    p.update();
    assert_eq!(p.scroll(), (0.0, 200.0));
}

#[test]
fn bars_have_room_only_when_needed() {
    let p = page("<div id=x style='height: 100px'></div>");
    assert!(p.bars().is_empty());
    assert_eq!(p.view().0, 200.0);
    let mut p = page("<div id=x style='height: 1000px'></div>");
    let x = p.doc.by_id("x").unwrap();
    assert_eq!(p.tree.as_ref().unwrap().rect_of(x).unwrap().width, 200.0 - BAR);
    let bar = p.bars()[0];
    assert_eq!((bar.track.x, bar.track.height, bar.range), (200.0 - BAR, 100.0, 900.0));
    p.drag_bar(None, true, 100.0);
    assert_eq!(p.scroll().1, 900.0);
    let p = page("<style>html { overflow: hidden }</style><div style='height: 1000px'></div>");
    assert_eq!(p.view().0, 200.0);
    // What the body says counts for the window as well, unless the root says something.
    let tall = "<div style='position: absolute; top: 0; height: 1000px'></div>";
    for (css, wide, down) in [
        ("body { overflow-y: scroll }", 200.0 - BAR, 900.0),
        ("html { overflow: auto }", 200.0 - BAR, 900.0),
        ("body { overflow: hidden }", 200.0, 900.0),
    ] {
        let mut p = page(&format!("<style>html, body {{ height: 100% }} {css}</style>{tall}"));
        p.scroll_to((0.0, 5000.0));
        assert_eq!((p.view().0, p.scroll().1), (wide, down), "{css}");
    }
}

#[test]
fn the_wheel_scrolls_the_innermost_box_first() {
    let mut p = page("<div style='height: 50px; overflow: auto'><div style='height: 90px'></div></div><div style='height: 500px'></div>");
    assert!(p.scroll_at((10.0, 10.0), (0.0, 30.0)));
    assert_eq!(p.scroll(), (0.0, 0.0));
    p.update();
    assert!(p.scroll_at((10.0, 10.0), (0.0, 30.0)), "the last 10 are left");
    p.update();
    assert!(p.scroll_at((10.0, 10.0), (0.0, 30.0)));
    assert_eq!(p.scroll(), (0.0, 30.0), "then the page goes on");
}

#[test]
fn links_are_found_where_they_are_drawn() {
    let p = page("<p>ab <a href='c?d#e'>cd</a></p><a href=/f target=_blank>f</a>");
    assert!(p.link_at((2.0, 5.0)).is_none());
    assert_eq!(p.link_at((17.0, 5.0)).map(|(u, own)| (u.to_string(), own)), Some(("https://site.test/dir/c?d#e".into(), false)));
    assert!(p.link_at((2.0, 15.0)).unwrap().1);
    assert_eq!(p.cursor((17.0, 5.0)), dust_css::Cursor::Pointer);
    assert_eq!(p.cursor((2.0, 5.0)), dust_css::Cursor::Text);
    assert_eq!(p.cursor((150.0, 80.0)), dust_css::Cursor::Default);
}

#[test]
fn anchors() {
    let p = page("<div style='height: 70px'></div><p id=a>x</p><a name=b></a><p>y</p>");
    assert_eq!(p.anchor("a"), Some(70.0));
    assert_eq!(p.anchor("b"), Some(80.0));
    assert_eq!((p.anchor("top"), p.anchor("")), (Some(0.0), Some(0.0)));
    assert_eq!(p.anchor("missing"), None);
}

#[test]
fn hovering_changes_styles() {
    let mut p = page("<style>div:hover p { height: 30px }</style><div><p id=x>x</p></div>");
    let x = p.doc.by_id("x").unwrap();
    assert!(p.hover(Some((2.0, 5.0))));
    p.update();
    assert_eq!(p.tree.as_ref().unwrap().rect_of(x).unwrap().height, 30.0);
    assert!(!p.hover(Some((3.0, 5.0))), "still over the same");
    // What comes while nothing changes under the mouse is not forgotten.
    let mut q = page("<style>i:hover { color: red }</style><p>x</p><img src=a.png style='display: block'>");
    q.hover(Some((2.0, 5.0)));
    q.receive(Loaded::Image("https://site.test/dir/a.png".into(), Some(picture(30, 40))));
    q.update();
    assert_eq!(q.tree.as_ref().unwrap().rect_of(q.doc.find("img").unwrap()).unwrap().height, 40.0);
    assert!(!q.is_stale());
    assert!(p.hover(None));
}

#[test]
fn selects_text_in_both_directions() {
    let mut p = page("<p>one <b>two</b> three</p><p>four</p>");
    // From between "o" and "n" to after "fo".
    p.start_selection((5.0, 5.0));
    p.extend_selection((10.0, 15.0));
    assert_eq!(p.selected_text(), "ne two three\nfo");
    p.start_selection((10.0, 15.0));
    p.extend_selection((5.0, 5.0));
    assert_eq!(p.selected_text(), "ne two three\nfo");
    // Beside and below the text means its ends.
    p.start_selection((190.0, 5.0));
    p.extend_selection((190.0, 95.0));
    assert_eq!(p.selected_text(), "four");
    p.select_word((22.0, 5.0));
    assert_eq!(p.selected_text(), "two");
    p.select_all();
    assert_eq!(p.selected_text(), "one two three\nfour");
    p.clear_selection();
    assert_eq!(p.selected_text(), "");
}

#[test]
fn copied_lines_that_only_wrapped_stay_one() {
    let mut p = page("<p style='width: 40px'>one two three</p><pre>a\nb</pre>");
    p.select_all();
    assert_eq!(p.selected_text(), "one two three\na\nb");
}

#[test]
fn other_kinds_of_files() {
    let make = |kind: &str, body: &[u8]| {
        let url = Url::parse("https://site.test/file").unwrap();
        let response = Response { url: url.clone(), status: 200, content_type: kind.into(), headers: Vec::new(), body: body.into() };
        let mut page = Page::from_response(&response, url, Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
        page.update();
        page.select_all();
        page
    };
    assert_eq!(make("text/plain; charset=utf-8", b"<b>1 & 2</b>").selected_text(), "<b>1 & 2</b>");
    assert_eq!(make("application/json", b"{}").selected_text(), "{}");
    assert_eq!(make("", b"  <p>hi").selected_text(), "hi");
    assert_eq!(make("application/zip", b"PK").title(), "This can't be shown");
    let mut image = make("image/png", b"broken");
    assert!(image.take_wanted().is_empty(), "it is there already");
}

#[test]
fn messages_are_only_text() {
    let url = Url::parse("https://site.test/%22%3E").unwrap();
    let mut p = Page::message("Title", "<img src=x>", url, Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    assert!(p.take_wanted().is_empty() && p.doc.find("img").is_none());
}

#[test]
fn floats_can_be_clicked_and_selected() {
    let mut p = page(
        "<div style='float: right; width: 50px; height: 40px'><a href=/side>side</a></div>
         <p style='background: red'><a href=/main>main</a> and some more words to go around it</p>",
    );
    assert_eq!(p.link_at((155.0, 5.0)).unwrap().0.to_string(), "https://site.test/side", "the background of the text lies below");
    assert_eq!(p.link_at((5.0, 5.0)).unwrap().0.to_string(), "https://site.test/main");
    p.select_word((155.0, 5.0));
    assert_eq!(p.selected_text(), "side");
    // The mouse is beside the float, so the text there is what counts.
    p.start_selection((0.0, 15.0));
    p.extend_selection((140.0, 15.0));
    assert_eq!(p.selected_text(), "around it");
}

#[test]
fn drawings() {
    let mut p = page(
        "<style>i { display: block; width: 10px; height: 10px; mask: url(m.svg) } svg { display: block } svg:hover { fill: red }</style>
         <a href=/x><svg id=s width=20 height=10><rect width=20 height=10 /><image width=5 height=5 href=in.png /></svg></a><i></i><img src=v.svg style='display: block'>",
    );
    assert_eq!(urls(&mut p), ["https://site.test/dir/v.svg", "https://site.test/dir/m.svg", "https://site.test/dir/in.png"]);
    assert_eq!(p.link_at((5.0, 5.0)).unwrap().0.to_string(), "https://site.test/x");
    let key = drawing_key(p.doc.by_id("s").unwrap());
    let before = p.drawings[&key].clone();
    let url = Url::parse("https://site.test/dir/v.svg").unwrap();
    let response = Response { url: url.clone(), status: 200, content_type: "image/svg+xml".into(), headers: Vec::new(), body: b"<svg viewBox='0 0 2 1'/>".to_vec() };
    p.receive(Wanted::Image(url).finish(Ok(response)));
    p.update();
    assert!(Rc::ptr_eq(&before, &p.drawings[&key]), "what has not changed is not drawn again");
    assert_eq!(p.size().1, 113.0, "the image is as wide as the window without its scroll bar, 186");
    p.receive(Loaded::Image("https://site.test/dir/in.png".into(), Some(picture(1, 1))));
    p.update();
    assert!(!Rc::ptr_eq(&before, &p.drawings[&key]), "now there is an image in it");
}

#[test]
fn what_only_counts_for_styles_needs_no_new_layout() {
    let mut p = page("<style>.wide { width: 50px }</style><div id=x class=a>text</div><svg><g id=g></g></svg>");
    let (x, g) = (p.doc.by_id("x").unwrap(), p.doc.by_id("g").unwrap());
    let mut needs = |change: &dyn Fn(&mut Document)| {
        change(&mut p.doc);
        p.update_styles();
        let needed = p.stale == Stale::Layout;
        p.update();
        needed
    };
    assert!(!needs(&|d| d.set_attr(x, "class", "b")));
    assert!(!needs(&|d| d.set_attr(x, "aria-hidden", "true")));
    assert!(needs(&|d| d.set_attr(x, "class", "wide")));
    assert!(needs(&|d| d.set_attr(x, "style", "height: 3px")));
    assert!(!needs(&|d| d.set_attr(x, "style", "height: 3px")), "nothing has changed");
    assert!(needs(&|d| d.set_attr(g, "class", "b")), "drawings are made from more than styles");
    assert!(needs(&|d| d.detach(x)));
}

/// How far down in the window an element is drawn, as clicks find it and as scripts see it.
fn seen(p: &mut Page, name: &str) -> f32 {
    p.update();
    let x = p.doc.by_id(name).unwrap();
    let hit = p.list.hits.iter().find(|h| h.node == Some(x)).unwrap();
    if hit.fixed { hit.rect.y } else { hit.rect.y - p.scroll.1 }
}

#[test]
fn headers_stick() {
    let mut p = page(
        "<div style='height: 50px'></div><section style='z-index: 1; position: relative; padding-bottom: 5px'>
         <div id=x style='position: sticky; top: 10px; height: 20px; background: red'></div><div style='height: 200px'></div></section>
         <div style='height: 300px'></div>",
    );
    for (scroll, place) in [(0.0, 50.0), (30.0, 20.0), (40.0, 10.0), (100.0, 10.0), (240.0, 10.0), (250.0, 0.0), (300.0, -50.0), (0.0, 50.0)] {
        p.scroll_to((0.0, scroll));
        assert_eq!(seen(&mut p, "x"), place, "scrolled by {scroll}");
    }
}

#[test]
fn footers_stick_too() {
    let mut p = page("<div style='height: 300px'></div><div id=x style='position: sticky; bottom: 0; height: 20px; background: red'></div><div style='height: 100px'></div>");
    for (scroll, place) in [(0.0, 80.0), (200.0, 80.0), (250.0, 50.0)] {
        p.scroll_to((0.0, scroll));
        assert_eq!(seen(&mut p, "x"), place, "scrolled by {scroll}");
    }
}

#[test]
fn things_stick_in_what_scrolls_around_them() {
    let mut p = page(
        "<div id=box style='height: 60px; overflow: auto'><table style='border-spacing: 0'><tr><th id=x style='position: sticky; top: 0; padding: 0; height: 10px'>head
         <tr><td style='height: 200px'>cell</table></div><div style='height: 500px'></div>",
    );
    let node = p.doc.by_id("box").unwrap();
    assert_eq!(seen(&mut p, "x"), 0.0);
    p.scroll_element(node, (0.0, 70.0));
    assert_eq!(seen(&mut p, "x"), 0.0);
    p.scroll_to((0.0, 20.0));
    assert_eq!(seen(&mut p, "x"), -20.0, "the box itself moves away");
}

#[test]
fn fonts_are_asked_for_with_consent() {
    let text = Rc::new(dust_render::DirectWrite::new().unwrap());
    let html = "<style>@font-face { font-family: One; src: url(one.woff2) } @font-face { font-family: Bad; src: url(file:///C:/x.ttf), url(ok.ttf) } @font-face { font-family: Unused; src: url(no) }
        p { font-family: One } b { font-family: Bad }</style><p id=x>x</p><b>y</b>";
    let mut p = Page::new(html, Url::parse("https://site.test/dir/page").unwrap(), text, (200.0, 100.0), 1.0);
    p.update();
    let wanted = p.take_wanted();
    let mut names: Vec<String> = wanted.iter().map(|w| w.url().to_string()).collect();
    names.sort();
    assert_eq!(names, ["https://site.test/dir/ok.ttf", "https://site.test/dir/one.woff2"]);
    assert!(wanted.iter().all(|w| w.request(&p.url).script && w.holds_up()));
    p.receive(Loaded::Font("https://site.test/dir/one.woff2".into(), None));
    assert!(p.is_stale());
    p.update();
    assert!(p.take_wanted().is_empty());
}

#[test]
fn clicks_go_through_what_is_untouchable() {
    let page = page("<body style='margin: 0'><div id=back style='position: absolute; width: 100px; height: 100px'></div>
        <div id=over style='position: absolute; width: 100px; height: 100px; pointer-events: none'>text<p id=in style='margin: 0; position: absolute; top: 50px; width: 50px; height: 50px; pointer-events: auto'></p></div>");
    let at = |x, y| page.list.hit(x, y, (0.0, 0.0)).and_then(|h| h.node).and_then(|n| page.doc.attr(n, "id").map(str::to_string));
    assert_eq!((at(5.0, 5.0).as_deref(), at(20.0, 70.0).as_deref(), at(80.0, 70.0).as_deref()), (Some("back"), Some("in"), Some("back")));
}
