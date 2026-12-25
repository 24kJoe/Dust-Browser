use browser_core::{Url, address::{blocked_search, search}, stores::{DEFAULT_SEARCH, SITES_LIMIT, SettingsStore, SitesStore}, suggest::{guesses, may_ask}};

#[test]
fn guesses_come_as_plain_words() {
    let answer = r#"["git",["git","GIT","github","git  clone\n","git\u202eevil","", 5, "gitlab", "github"],[],{"x":1}]"#;
    assert_eq!(guesses(answer.as_bytes(), " Git ", 8), ["github", "git clone", "gitlab"]);
    assert_eq!(guesses(answer.as_bytes(), "git", 1), ["github"]);
    assert_eq!(guesses(r#"["بح",["بحث","بحر"]]"#.as_bytes(), "بح", 8), ["بحث", "بحر"]);
}

#[test]
fn an_answer_that_is_not_one_gives_nothing() {
    for odd in ["", "<html>", "{}", "[]", "5", r#"["a"]"#, r#"["a","b"]"#, r#"["a",{"b":"c"}]"#] {
        assert!(guesses(odd.as_bytes(), "a", 8).is_empty(), "{odd}");
    }
    assert!(guesses(format!(r#"["a",["{}"]]"#, "x".repeat(101)).as_bytes(), "a", 8).is_empty());
}

#[test]
fn private_looking_text_is_not_sent_while_typing() {
    for text in ["", "  ", "me@example.com", "4111 1111 1111 1111", "٤١١١١١١١١", "01012345678", "https://example.com/secret", "C:\\Users\\me"] {
        assert!(!may_ask(text), "{text}");
    }
    assert!(!may_ask(&"a ".repeat(60)));
    for text in ["weather", "world cup 2026", "طقس القاهرة"] {
        assert!(may_ask(text), "{text}");
    }
}

#[test]
fn words_that_look_like_an_address_can_still_be_searched_for() {
    assert_eq!(search("example.com & more", DEFAULT_SEARCH).as_str(), "https://www.google.com/search?q=example.com%20%26%20more");
}

#[test]
fn the_words_are_found_on_the_page_that_asks_for_proof() {
    let words = |u: &str| blocked_search(&Url::parse(u).unwrap());
    assert_eq!(words("https://www.google.com/sorry/index?continue=https://www.google.com/search%3Fq%3Dwhat%2Bis%2Bgit%26sei%3Dx&q=EgT").as_deref(), Some("what is git"));
    assert_eq!(words("https://www.google.com.eg/sorry/index?continue=https://www.google.com.eg/search%3Fq%3Dgit").as_deref(), Some("git"));
    for other in ["https://www.google.com/search?q=git", "https://evil.example/sorry/index?continue=https://www.google.com/search%3Fq%3Dgit",
        "http://www.google.com/sorry/index?continue=https://www.google.com/search%3Fq%3Dgit", "https://www.google.com/sorry/index", "https://www.google.com/sorry/index?continue=https://evil.example/search%3Fq%3Dgit"] {
        assert_eq!(words(other), None, "{other}");
    }
}

#[test]
fn sites_are_kept_in_order_changed_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let url = |u: &str| Url::parse(u).unwrap();
    let mut sites = SitesStore::open(dir.path()).unwrap();
    sites.put(None, " My mail ", &url("https://mail.example/")).unwrap().unwrap();
    sites.put(None, "", &url("https://www.news.example/today")).unwrap().unwrap();
    assert!(sites.put(None, "again", &url("https://mail.example/")).is_err());
    assert!(sites.put(None, "bad", &url("javascript:alert(1)")).is_err());
    sites.put(Some("https://mail.example/"), "Post", &url("https://post.example/")).unwrap().unwrap();
    assert!(sites.put(Some("https://post.example/"), "x", &url("https://www.news.example/today")).is_err());
    let names = |s: &SitesStore| s.all().iter().map(|s| (s.name.clone(), s.url.clone())).collect::<Vec<_>>();
    let expected = vec![("Post".to_owned(), "https://post.example/".to_owned()), ("news.example".into(), "https://www.news.example/today".into())];
    assert_eq!(names(&sites), expected);
    assert_eq!(names(&SitesStore::open(dir.path()).unwrap()), expected, "after a restart");
    sites.remove("https://post.example/").unwrap();
    assert_eq!(sites.all().len(), 1);
    for i in 1..SITES_LIMIT {
        sites.put(None, "", &url(&format!("https://{i}.example/"))).unwrap().unwrap();
    }
    assert!(sites.put(None, "", &url("https://one-more.example/")).is_err());
}

#[test]
fn a_changed_file_cannot_bring_in_other_addresses() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("sites.json"), r#"[{"name":"a","url":"file:///c:/x"},{"name":"b","url":"https://b.example/"}]"#).unwrap();
    assert_eq!(SitesStore::open(dir.path()).unwrap().all().len(), 1);
}

#[test]
fn private_windows_can_have_their_own_engine() {
    let dir = tempfile::tempdir().unwrap();
    let mut settings = SettingsStore::open(dir.path()).unwrap();
    assert!(settings.live_search() && settings.private_prefix().is_none());
    settings.set_private_prefix(Some("https://duckduckgo.com/?q=")).unwrap();
    settings.set_live_search(false).unwrap();
    let settings = SettingsStore::open(dir.path()).unwrap();
    assert_eq!((settings.private_prefix(), settings.live_search()), (Some("https://duckduckgo.com/?q="), false));
}
