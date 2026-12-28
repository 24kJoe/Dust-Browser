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
