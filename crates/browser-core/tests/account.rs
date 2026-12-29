use browser_core::{account::{Copy, Kept, Next, Offer, is_key}, look::Look, stores::{FavoritesStore, PageEntry, SettingsStore, SitesStore}};
use serde_json::json;

const DAY: u64 = 86_400;

fn page(url: &str) -> PageEntry {
    PageEntry { url: url.into(), title: "A".into(), at: 5, folder: "Work".into() }
}

fn copy(settings: serde_json::Value, look: &Look, bookmarks: Vec<PageEntry>) -> Copy {
    Copy::new(settings, serde_json::to_value(look).unwrap(), bookmarks, Vec::new(), json!({}), json!([]))
}

#[test]
fn what_happens_depends_on_who_changed_something() {
    let known = |revision, mark: &str| Kept { revision, mark: mark.into(), ..Default::default() };
    assert_eq!(known(0, "").next(0, "a"), Next::Send, "nothing there yet");
    assert_eq!(known(0, "").next(4, "a"), Next::Ask, "a new computer asks first");
    assert_eq!(known(4, "a").next(4, "a"), Next::Nothing);
    assert_eq!(known(4, "a").next(4, "b"), Next::Send, "changed here");
    assert_eq!(known(4, "a").next(5, "a"), Next::Take, "changed there");
    assert_eq!(known(4, "a").next(5, "b"), Next::Join, "changed in both");
    assert_eq!(known(4, "a").next(0, "a"), Next::Stop, "deleted on the website");
}

#[test]
fn offers_come_seldom_and_never_means_never() {
    let start = 1000 * DAY;
    let kept = Kept { since: start, ..Default::default() };
    assert_eq!(Kept::default().offer(start, false), None, "not known since when");
    assert_eq!(kept.offer(start + 2 * DAY, false), None, "too early");
    assert_eq!(kept.offer(start + 3 * DAY, false), Some(Offer::Account));
    assert_eq!(kept.offer(start + 3 * DAY, true), None, "has one already");
    assert_eq!(kept.offer(start + 7 * DAY, true), Some(Offer::Rate));
    let asked = Kept { account_at: start + 6 * DAY, account_times: 1, ..kept.clone() };
    assert_eq!(asked.offer(start + 8 * DAY, false), None, "two within three days");
    assert_eq!(asked.offer(start + 9 * DAY, false), Some(Offer::Rate), "the other one in between");
    let both = Kept { rate_at: start + 9 * DAY, ..asked.clone() };
    assert_eq!(both.offer(start + 19 * DAY, false), None);
    assert_eq!(both.offer(start + 20 * DAY, false), Some(Offer::Account));
    assert_eq!(Kept { account_times: 4, ..both.clone() }.offer(start + 20 * DAY, false), None, "less often after a while");
    let rated = Kept { rated: true, account_never: true, ..both };
    assert_eq!(rated.offer(start + 300 * DAY, false), None);
    assert_eq!(Kept { rate_never: true, ..rated }.offer(start + 5000 * DAY, false), None);
}

#[test]
fn things_of_one_computer_stay_there() {
    let look = Look { buttons: vec!["downloads".into(), "ext:abc".into()], ..Default::default() };
    let copy = copy(json!({ "theme": "Dark", "download_folder": "D:\\Secret", "graphics": false }), &look, vec![page("https://a.example/")]);
    let text = copy.clone().letter(None, 3).unwrap();
    assert!(text.contains("Dark") && text.contains("\"seen\":3") && !text.contains("Secret") && !text.contains("graphics") && !text.contains("ext:abc"), "{text}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["data"]["bookmarks"][0]["folder"], "Work");
}

#[test]
fn the_mark_follows_every_change_and_nothing_else() {
    let look = Look::default();
    let one = copy(json!({ "theme": "Dark" }), &look, vec![page("https://a.example/")]);
    let with_picture = Copy { picture: Some("data:image/png;base64,AAAA".into()), ..one.clone() };
    let sent: Copy = serde_json::from_value(serde_json::from_str::<serde_json::Value>(&one.clone().letter(None, 0).unwrap()).unwrap()["data"].take()).unwrap();
    assert_eq!((one.mark(), one.mark()), (with_picture.mark(), sent.mark()), "the same after the way there and back");
    assert_ne!(one.mark(), copy(json!({ "theme": "Light" }), &look, vec![page("https://a.example/")]).mark());
    assert_ne!(one.mark(), copy(json!({ "theme": "Dark" }), &look, vec![]).mark());
}

#[test]
fn what_the_website_would_refuse_is_left_out() {
    let long = PageEntry { title: "ط".repeat(3000), ..page("https://long.example/") };
    let text = copy(json!({}), &Look::default(), vec![page(&format!("data:text/html,{}", "x".repeat(5000))), long]).letter(None, 0).unwrap();
    let sent = serde_json::from_str::<serde_json::Value>(&text).unwrap()["data"]["bookmarks"].take();
    assert_eq!((sent.as_array().unwrap().len(), sent[0]["title"].as_str().unwrap().chars().count()), (1, 300));
}

#[test]
fn a_large_picture_is_left_out_before_anything_else() {
    let one = copy(json!({ "theme": "Dark" }), &Look::default(), vec![page("https://a.example/")]);
    let small = one.clone().letter(Some("p".repeat(1_000_000)), 0).unwrap();
    assert!(small.len() > 1_000_000);
    assert!(one.letter(Some("p".repeat(2_500_000)), 0).unwrap().len() < 100_000);
}

#[test]
fn a_copy_goes_into_the_stores_and_unknown_values_cost_nothing() {
    let dir = std::env::temp_dir().join(format!("dust-account-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut settings = SettingsStore::open(&dir).unwrap();
    let theirs = json!({ "zoom": 125, "theme": "SomethingNew", "download_folder": "X:\\", "never_heard_of": 1 });
    settings.take_copy(theirs.as_object().unwrap()).unwrap();
    assert_eq!((settings.zoom(), settings.download_folder().is_some()), (125, false));
    let look = Copy::over(&Look::default(), json!({ "dim": 55, "density": 9, "picture": true }).as_object().unwrap(), &["picture"]).unwrap();
    assert_eq!((look.dim, look.density.as_str(), look.picture), (55, "normal", false));
    let mut favorites = FavoritesStore::open(&dir).unwrap();
    favorites.toggle(page("https://own.example/")).unwrap();
    favorites.replace(vec![page("https://a.example/"), page("https://a.example/")]).unwrap();
    assert_eq!(FavoritesStore::open(&dir).unwrap().all().len(), 1);
    let mut sites = SitesStore::open(&dir).unwrap();
    sites.replace(serde_json::from_value(json!([{ "name": "A", "url": "https://a.example/", "picture": "https://evil.example/x.png" }, { "name": "B", "url": "javascript:1" }])).unwrap()).unwrap();
    assert_eq!((sites.all().len(), sites.all()[0].picture.as_str()), (1, ""));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_with_something_unknown_in_it_is_still_read() {
    let read = Copy::read(json!({ "settings": { "zoom": 110 }, "bookmarks": [{ "url": "https://a.example/", "title": "A", "at": 1, "folder": "" }, 7, { "title": "no address" }], "sites": "later", "tabs": [] })).unwrap();
    assert_eq!((read.settings["zoom"].as_u64(), read.bookmarks.len(), read.sites.len()), (Some(110), 1, 0));
    assert!(Copy::read(json!(null)).is_none());
}

#[test]
fn only_real_keys_are_taken() {
    assert!(is_key(&format!("dust_{}", "aZ0_-".repeat(8) + "abc")));
    for bad in ["", "dust_", "dust_short", &format!("dust_{}", "a".repeat(44)), &format!("dust_{}\r\n", "a".repeat(41)), &format!("cust_{}", "a".repeat(43))] {
        assert!(!is_key(bad), "{bad:?}");
    }
}
