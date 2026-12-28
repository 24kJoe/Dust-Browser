use dust_layout::FixedMeasure;

use super::*;

/// Letters are 5 wide and 10 high, fields without any edges.
fn page(html: &str) -> Page {
    let html = format!("<!DOCTYPE html><style>* {{ margin: 0 }} body {{ font: 10px/10px x }} input, textarea, select, button {{ border: 0; padding: 0; font: inherit; display: block }}</style>{html}");
    let mut page = Page::new(&html, Url::parse("https://site.test/dir/page?old=1#x").unwrap(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    page.update();
    page
}

fn id(p: &Page, name: &str) -> NodeId {
    p.doc.by_id(name).unwrap()
}

fn value(p: &Page, name: &str) -> String {
    p.doc.value(id(p, name))
}

fn caret(p: &mut Page) -> (f32, f32) {
    p.update();
    let (rect, _) = p.caret().expect("a cursor");
    (rect.x, rect.y)
}

fn go(action: Action) -> Visit {
    match action {
        Action::Go(visit) => visit,
        other => panic!("{other:?}"),
    }
}

#[test]
fn typing() {
    let mut p = page("<input id=a style='width: 50px; height: 10px' value='héllo wörld'>");
    assert!(!p.insert("x"), "nothing has the focus");
    assert!(p.press((11.0, 5.0), false));
    assert_eq!(caret(&mut p), (10.0, 0.0));
    p.insert("X\nY");
    assert_eq!(value(&p, "a"), "héXYllo wörld");
    assert_eq!(caret(&mut p), (20.0, 0.0));
    p.move_caret(Move::WordRight, true);
    assert_eq!(p.selected_text(), "llo ");
    p.delete(Move::Left);
    p.delete(Move::Left);
    assert_eq!(value(&p, "a"), "héXwörld");
    p.move_caret(Move::LineEnd, false);
    p.delete(Move::WordLeft);
    assert_eq!(value(&p, "a"), "");
    assert_eq!(caret(&mut p), (0.0, 0.0));
    for (again, expected) in [(false, "héXwörld"), (false, "héXYwörld"), (false, "héXYllo wörld"), (true, "héXYwörld"), (false, "héXYllo wörld"), (false, "héllo wörld")] {
        assert!(p.undo(again));
        assert_eq!(value(&p, "a"), expected);
    }
    assert!(!p.undo(false));
    // Letters that follow each other go together.
    p.select_all();
    ["a", "b", "c"].iter().for_each(|c| assert!(p.insert(c)));
    p.undo(false);
    assert_eq!(value(&p, "a"), "a", "the first one took the place of the selection");
}

#[test]
fn long_text_scrolls_in_its_field() {
    let mut p = page("<input id=a style='width: 50px; height: 10px' value='0123456789abcdefghij'>");
    p.press((1.0, 5.0), false);
    p.move_caret(Move::End, false);
    let (x, _) = caret(&mut p);
    assert!((40.0..=50.0).contains(&x), "{x}");
    p.press((x - 10.0, 5.0), false);
    p.insert("|");
    assert_eq!(value(&p, "a"), "0123456789abcdefgh|ij");
    p.move_caret(Move::Start, false);
    assert_eq!(caret(&mut p).0, 0.0);
}

#[test]
fn several_lines() {
    let mut p = page("<textarea id=a style='width: 60px; height: 40px; resize: none'>one\n\nlonger line that wraps\n</textarea>");
    p.press((11.0, 5.0), false);
    p.move_caret(Move::Down, false);
    assert_eq!(caret(&mut p), (0.0, 10.0));
    p.move_caret(Move::Down, false);
    assert_eq!(caret(&mut p), (10.0, 20.0), "the column is kept");
    p.move_caret(Move::LineEnd, false);
    p.insert("!");
    assert!(value(&p, "a").contains('!'));
    p.undo(false);
    p.move_caret(Move::End, false);
    p.update();
    p.insert("x\ny");
    assert!(value(&p, "a").ends_with("wraps\nx\ny"));
    let (x, y) = caret(&mut p);
    assert!(x == 5.0 && y <= 30.0 && y > 10.0, "it scrolled there: {x} {y}");
    p.move_caret(Move::Start, true);
    assert!(p.selected_text().starts_with("one\n\nlonger"));
}

#[test]
fn limits_and_secrets() {
    let mut p = page("<input id=a maxlength=3><input id=b readonly value=r><input id=c disabled><input id=d type=password value=secret>");
    let press = |p: &mut Page, name: &str| {
        let place = p.place_of(id(p, name)).unwrap();
        p.press((place.x + 1.0, place.y + 5.0), false)
    };
    press(&mut p, "a");
    p.insert("abcdef");
    assert_eq!(value(&p, "a"), "abc");
    assert!(press(&mut p, "b"));
    assert!(!p.insert("x") && !p.delete(Move::Right));
    assert!(!press(&mut p, "c"));
    press(&mut p, "d");
    p.select_all();
    assert_eq!(p.selected_text(), "");
    assert!(p.list.texts.iter().all(|t| !t.text.contains("secret")));
}

#[test]
fn fields_are_no_page_text() {
    let mut p = page("<p>before</p><input id=a value=inside><p>after</p>");
    p.select_all();
    assert_eq!(p.selected_text(), "before\nafter");
}

#[test]
fn the_keyboard_goes_around() {
    let mut p = page(
        "<a id=a href=x>l</a><input id=b><input type=hidden><button disabled>n</button><input type=radio name=r id=r1><input type=radio name=r id=r2 checked>
         <div style='display: none'><input></div><div id=d tabindex=0>d</div><input id=e tabindex=1><input tabindex=-1>",
    );
    let mut seen = Vec::new();
    for _ in 0..6 {
        p.step_focus(false);
        seen.push(p.doc.attr(p.focused().unwrap(), "id").unwrap().to_string());
    }
    assert_eq!(seen, ["e", "a", "b", "r2", "d", "e"]);
    p.step_focus(true);
    assert_eq!(p.focused(), Some(id(&p, "d")));
    assert!(p.focus_ring().is_some());
    p.focus(Some(id(&p, "r2")), true);
    assert!(p.step_choice(false));
    assert!(p.doc.is_checked(id(&p, "r1")) && !p.doc.is_checked(id(&p, "r2")));
}

#[test]
fn clicks() {
    let mut p = page(
        "<style>input:checked + p { color: red } details > p { height: 20px }</style><label id=l>t <input type=checkbox id=c><p id=p>x</p></label>
         <select id=s><option>one<option disabled>two<option id=o3>three</select><details id=d><summary id=sum>s</summary><p id=in>in</p></details>",
    );
    assert_eq!(p.target_at((2.0, 5.0)), Some(id(&p, "l")));
    p.activate(id(&p, "l"));
    p.update();
    assert!(p.doc.is_checked(id(&p, "c")));
    assert_eq!(p.styles.as_ref().unwrap().get(id(&p, "p")).unwrap().color, Color::rgb(255, 0, 0));
    assert_eq!(p.activate(id(&p, "s")), Action::Menu(id(&p, "s")));
    let choices = p.choices(id(&p, "s"));
    assert_eq!(choices.iter().map(|c| (c.label.as_str(), c.enabled, c.selected)).collect::<Vec<_>>(), [("one", true, true), ("two", false, false), ("three", true, false)]);
    p.focus(Some(id(&p, "s")), true);
    p.step_choice(false);
    assert_eq!(value(&p, "s"), "three");
    p.find_choice('O');
    p.update();
    assert_eq!(value(&p, "s"), "one");
    assert!(p.list.texts.iter().any(|t| t.text == "one") && !p.list.texts.iter().any(|t| t.text == "three"));
    assert!(p.tree.as_ref().unwrap().rect_of(id(&p, "in")).is_none());
    p.activate(id(&p, "sum"));
    p.update();
    assert!(p.tree.as_ref().unwrap().rect_of(id(&p, "in")).is_some());
}

#[test]
fn sending() {
    let mut p = page(
        "<form id=f action='/find?gone=1'><input id=q name=q value='a b'><input type=checkbox name=c checked><button id=go name=how value=1>go</button>
         <button id=other formmethod=post formaction=/save>o</button><input type=reset id=r></form><form id=g><input id=n name=n required></form>",
    );
    p.focus(Some(id(&p, "q")), false);
    p.insert("&");
    let visit = go(p.enter());
    assert_eq!((visit.url.to_string().as_str(), visit.post), ("https://site.test/find?q=a+b%26&c=on&how=1", None));
    let visit = go(p.activate(id(&p, "other")));
    assert_eq!(visit.url.to_string(), "https://site.test/save");
    assert_eq!(visit.post, Some(("application/x-www-form-urlencoded".into(), b"q=a+b%26&c=on".to_vec())));
    p.activate(id(&p, "r"));
    assert_eq!(value(&p, "q"), "a b");

    p.focus(Some(id(&p, "q")), false);
    assert_eq!(p.submit(id(&p, "g"), None), Action::Refused);
    assert_eq!(p.focused(), Some(id(&p, "n")));
    p.insert("1");
    assert_eq!(go(p.enter()).url.to_string(), "https://site.test/dir/page?n=1");
}

#[test]
fn forms_stay_on_the_web() {
    let mut p = page("<form action='file:///C:/x' id=f><input id=q name=q></form><form id=g action='data:text/html,x'><button id=b>b</button></form>");
    assert_eq!((p.submit(id(&p, "f"), None), p.activate(id(&p, "b"))), (Action::Nothing, Action::Nothing));
}
