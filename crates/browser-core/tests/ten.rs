use browser_core::{Url, address::search_words, closed_tabs::ClosedTabs, profiles::{self, GUEST, Person, Profiles}, stores::DEFAULT_SEARCH};
use std::fs;

fn words(url: &str) -> Option<String> {
    search_words(&Url::parse(url).unwrap(), DEFAULT_SEARCH)
}

#[test]
fn a_page_of_results_tells_what_was_searched_for() {
    assert_eq!(words("https://www.google.com/search?q=what+is%20git&sei=x").as_deref(), Some("what is git"));
    assert_eq!(words("https://www.google.com/search?sei=x&q=%D8%A8%D8%AD%D8%AB").as_deref(), Some("بحث"));
    assert_eq!(words("https://www.google.com/search?q=a%0A%E2%80%AEb").as_deref(), Some("a b"), "no tricks with the direction");
}

#[test]
fn other_pages_never_pass_for_results() {
    for url in ["https://www.google.com.evil.example/search?q=git", "http://www.google.com/search?q=git", "https://www.google.com/maps?q=git",
        "https://www.google.com/search?q=", "https://www.google.com/search", "https://evil.example/https://www.google.com/search?q=git"] {
        assert_eq!(words(url), None, "{url}");
    }
}

#[test]
fn closed_tabs_are_listed_newest_first_and_can_be_taken() {
    let mut closed = ClosedTabs::default();
    for url in ["a", "b", "c", "b"] {
        closed.push(url.into(), String::new());
    }
    closed.take("b");
    closed.take("not there");
    assert_eq!(closed.newest().map(|c| c.url.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
    assert_eq!(closed.pop().as_deref(), Some("c"));
}

#[test]
fn a_guest_is_forgotten_and_the_others_are_not() {
    let root = std::env::temp_dir().join(format!("dust-guest-test-{}", std::process::id()));
    let guest = profiles::guest_folder(&root);
    fs::create_dir_all(guest.join("Engine")).unwrap();
    fs::write(guest.join("Engine/cookies"), "x").unwrap();
    fs::write(root.join("history.json"), "[]").unwrap();
    profiles::forget_guest(&root, 1).unwrap();
    profiles::forget_guest(&root, 1).unwrap(); // also when there is none
    assert!(!guest.exists() && root.join("history.json").exists());
    // Nobody on the list can take the guest's place.
    Profiles::change(&root, |p| p.list.push(Person { id: GUEST.into(), name: "Fake".into(), color: "red".into(), open: false })).unwrap();
    assert!(Profiles::load(&root).unwrap().get(GUEST).is_none());
    fs::remove_dir_all(&root).unwrap();
}
