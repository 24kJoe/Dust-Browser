use browser_core::{Url, assistant::{Page, Turn, Who, ask_claude, ask_dust}, mended::{Broken, Ease, Mended}, news::{News, is_for_messages, is_worth_asking, waiting}};

#[test]
fn a_title_says_how_much_waits() {
    for (title, number) in [("(2) Instagram", Some(2)), ("(99+) Home", Some(99)), ("\u{200e}(1) WhatsApp", Some(1)), ("(3)", Some(3)), ("Instagram", None), ("(0) Chats", None), ("(new) Chats", None), ("(2)x", None), ("(20262) a", None), ("Chats (2)", None)] {
        assert_eq!(waiting(title), number, "{title}");
    }
}

#[test]
fn news_are_told_once_and_not_while_somebody_looks() {
    let mut n = News::default();
    assert_eq!(n.hear("Instagram", false, 0), None);
    assert_eq!(n.hear("(1) Instagram", false, 1_000), Some(1));
    // The title blinks.
    assert_eq!(n.hear("Ahmed sent a message", false, 2_000), None);
    assert_eq!(n.hear("(1) Instagram", false, 3_000), None);
    assert_eq!(n.hear("(2) Instagram", false, 4_000), Some(2));
    assert_eq!(n.hear("(3) Instagram", true, 5_000), None);
    assert_eq!(n.hear("(3) Instagram", false, 6_000), None);
    // Read on a phone, and then something new.
    assert_eq!(n.hear("Instagram", false, 7_000), None);
    assert_eq!(n.hear("(1) Instagram", false, 20_000), Some(1));
}

#[test]
fn only_sites_for_messages_are_worth_a_question() {
    let url = |u: &str| Url::parse(u).unwrap();
    assert!(is_worth_asking(&url("https://www.instagram.com/"), "(1) Instagram"));
    assert!(is_worth_asking(&url("https://www.instagram.com/direct/inbox/"), "Inbox"));
    assert!(!is_worth_asking(&url("https://www.instagram.com/"), "Instagram"));
    assert!(!is_worth_asking(&url("https://www.imdb.com/"), "(500) Days of Summer"));
    assert!(!is_for_messages(&url("https://notinstagram.com/")) && !is_for_messages(&url("https://instagram.com.evil.test/")) && !is_for_messages(&url("http://instagram.com/")));
}

#[test]
fn a_broken_site_is_blocked_less_step_by_step_and_never_for_a_demand() {
    let dir = tempfile::tempdir().unwrap();
    let mut m = Mended::open(dir.path()).unwrap();
    assert_eq!(m.broke("a.test", Broken::Empty, 10), Some(Ease::Gentle));
    assert_eq!(m.broke("a.test", Broken::Film, 20), Some(Ease::Loose));
    assert_eq!(m.broke("a.test", Broken::Film, 30), None);
    assert_eq!(m.broke("a.test", Broken::Film, 40), None);
    assert_eq!(m.broke("wall.test", Broken::Wall, 10), Some(Ease::Gentle));
    assert_eq!(m.broke("wall.test", Broken::Wall, 20), None);
    m.save().unwrap();
    let m = Mended::open(dir.path()).unwrap();
    assert_eq!(m.all(50)["wall.test"], Ease::Hopeless);
    assert!(m.all(50 + 15 * 24 * 60 * 60).is_empty());
}

#[test]
fn a_page_without_words_says_so_and_only_claude_gets_its_picture() {
    let shown = |who| Page::without_words("A map", "https://maps.test/x?key=1", Some("AAAA".into()), who);
    let turn = |page| [Turn::Asked { text: "What is this?".into(), page: Some(page) }];
    let claude = ask_claude("claude-opus-5-6", &turn(shown(Who::Claude))).to_string();
    assert!(claude.contains("image/jpeg") && claude.contains("AAAA") && !claude.contains("key=1"));
    let dust = ask_dust(&turn(shown(Who::Dust))).to_string();
    assert!(!dust.contains("AAAA") && dust.contains("no text that Dust can read"));
}

#[test]
fn a_group_takes_any_color_and_nothing_that_is_none() {
    use browser_core::groups::Group;
    assert_eq!(Group::new("a", "#A1b2C3").color, "#a1b2c3");
    assert_eq!(Group::new("a", "teal").color, "teal");
    for bad in ["#fff", "#12345g", "red;x", "url(#a)", "#1234567", ""] {
        assert_eq!(Group::new("a", bad).color, "grey", "{bad}");
    }
}
