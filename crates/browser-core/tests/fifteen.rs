//! The size of each website.

use browser_core::{Url, zoom::{Zooms, step}};

#[test]
fn a_site_keeps_its_size_until_it_has_the_usual_one_again() {
    let dir = tempfile::tempdir().unwrap();
    let [page, other] = ["https://www.example.com/a", "https://other.example/"].map(|u| Url::parse(u).unwrap());
    let mut zooms = Zooms::open(dir.path()).unwrap();
    zooms.set(&page, Some(121)).unwrap();
    zooms.set(&Url::parse("file:///c:/a.html").unwrap(), Some(150)).unwrap();
    let mut zooms = Zooms::open(dir.path()).unwrap();
    let same = Url::parse("http://example.com/b?c").unwrap();
    assert_eq!([zooms.of(Some(&page)), zooms.of(Some(&same)), zooms.of(Some(&other)), zooms.of(None)], [Some(121), Some(121), None, None]);
    zooms.set(&same, None).unwrap();
    assert_eq!(Zooms::open(dir.path()).unwrap().of(Some(&page)), None);
    std::fs::write(dir.path().join("zoom.json"), r#"{"a.example":0,"b.example":90}"#).unwrap();
    let zooms = Zooms::open(dir.path()).unwrap();
    assert_eq!(["https://a.example", "https://b.example"].map(|u| zooms.of(Some(&Url::parse(u).unwrap()))), [None, Some(90)]);
}

#[test]
fn steps_there_and_back_end_at_the_usual_size() {
    assert_eq!([step(1.0, 1.1, 100), step(1.1, 1.0 / 1.1, 100), step(1.21, 1.0 / 1.1, 100), step(1.3, 0.0, 100)], [Some(110), None, Some(110), None]);
    assert_eq!([step(1.1, 1.0 / 1.1, 125), step(5.0, 1.1, 100), step(0.25, 1.0 / 1.1, 100)], [Some(100), Some(500), Some(25)]);
}

#[test]
fn conversations_are_kept_newest_first_and_without_the_text_of_pages() {
    use browser_core::{assistant::{Turn, Who}, talks::{Line, Note, Talks}};
    let ask = |t: &str| Line { mine: true, text: t.into(), page: Some(Note { title: "A page".into(), words: 3, ..Note::default() }) };
    let say = |t: &str| Line { mine: false, text: t.into(), page: None };
    let mut talks = Talks::default();
    let first = talks.say(None, Who::Dust, ask("\nWhat is this?\nAnd that?"), say("This."));
    let second = talks.say(None, Who::Here, ask("Other"), say("Yes."));
    assert_ne!(first, second);
    assert_eq!(talks.say(Some(first), Who::Dust, ask("More"), say("More.")), first);
    assert_eq!(talks.all().iter().map(|t| t.id).collect::<Vec<_>>(), [first, second]);
    let read = Talks::from_text(&talks.to_text()).unwrap();
    let talk = read.get(first).unwrap();
    assert_eq!((talk.title().as_str(), talk.page(), talk.lines.len()), ("What is this?", Some("A page"), 4));
    // The page would have to go along anew.
    assert_eq!(talk.turns()[2], Turn::Asked { text: "More".into(), page: None });
    assert!(talks.remove(second) && !talks.remove(second));
    // One that was deleted while it was open begins again, under a number of its own.
    assert_ne!(talks.say(Some(second), Who::Here, ask("Again"), say("Yes.")), first);
    assert!(Talks::from_text("not from here").is_none());
    for n in 0..300 { talks.say(None, Who::Dust, ask(&n.to_string()), say("ok")); }
    assert_eq!((talks.all().len(), talks.all()[0].title().as_str()), (200, "299"));
    let long = talks.all()[0].id;
    for _ in 0..250 { talks.say(Some(long), Who::Dust, ask("again"), say("ok")); }
    let lines = &talks.get(long).unwrap().lines;
    assert!(lines.len() == 400 && lines[0].mine);
}
