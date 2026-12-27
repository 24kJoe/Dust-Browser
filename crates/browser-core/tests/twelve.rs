//! Permissions of single sites, focus sessions, and the newer settings.

use browser_core::{Url, focus::{Session, within, LATER_LIMIT}, site_rules::*, stores::*};

fn url(u: &str) -> Url {
    Url::parse(u).unwrap()
}

#[test]
fn a_site_keeps_its_own_rules() {
    let dir = tempfile::tempdir().unwrap();
    let mut rules = SiteRules::open(dir.path()).unwrap();
    let site = site_of(&url("https://a.example/some/page?x=1")).unwrap();
    assert_eq!(site, "https://a.example");
    assert_eq!(rules.answer(&site, "Camera"), None);
    rules.set(&site, "Camera", Some(true)).unwrap();
    rules.used(&site, "Camera", 77).unwrap();
    rules.set(&site, "Sound", Some(false)).unwrap();
    rules.block_everywhere("Camera", true).unwrap();
    let mut rules = SiteRules::open(dir.path()).unwrap();
    assert_eq!((rules.answer(&site, "Camera"), rules.answer("https://b.example", "Camera")), (Some(true), Some(false)), "its own rule wins");
    assert_eq!(rules.rule(&site, "Camera").unwrap().used, Some(77));
    assert_eq!(rules.answer("http://a.example", "Camera"), Some(false), "another scheme is another site");
    rules.set(&site, "Camera", None).unwrap();
    assert_eq!(rules.answer(&site, "Camera"), Some(false));
    rules.forget_sites().unwrap();
    assert_eq!((rules.all().count(), rules.is_blocked("Camera")), (0, true));
}

#[test]
fn an_open_connection_is_never_allowed_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let mut rules = SiteRules::open(dir.path()).unwrap();
    for (site, kind) in [("http://a.example", "Camera"), ("file:///c:/x", "Camera"), ("https://a.example/path", "Camera"), ("https://a.example", "Everything")] {
        rules.set(site, kind, Some(true)).unwrap();
        assert_eq!(rules.answer(site, kind), None, "{site} {kind}");
    }
    rules.set("http://a.example", "Camera", Some(false)).unwrap();
    rules.set("http://127.0.0.1:3000", "Microphone", Some(true)).unwrap();
    assert_eq!((rules.answer("http://a.example", "Camera"), rules.answer("http://127.0.0.1:3000", "Microphone")), (Some(false), Some(true)));
}

#[test]
fn a_changed_file_cannot_allow_more() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("site-rules.json"), r#"{"blocked":["Nothing"],"sites":{"http://a.example":{"Camera":{"allow":true}},"https://b.example":{"Camera":{"allow":true},"Other":{"allow":true}}}}"#).unwrap();
    let rules = SiteRules::open(dir.path()).unwrap();
    assert_eq!(rules.all().map(|(s, r)| (s.to_owned(), r.len())).collect::<Vec<_>>(), [("https://b.example".to_owned(), 1)]);
}

#[test]
fn a_focus_session_ends_and_can_go_on() {
    let mut s = Session::new("  Write the report ", 25, true, Some(&url("https://www.docs.example/a")), 1000, 60_000);
    assert_eq!((s.goal.as_str(), s.ends, s.sites.clone()), ("Write the report", Some(1_501_000), vec!["docs.example".to_owned()]));
    assert!(s.check(1_500_999, 60_000).is_none() && s.check(1_501_000, 60_000).is_some() && s.check(1_502_000, 60_000).is_none(), "says so once");
    s.extend(5, 2_000_000, 60_000);
    assert_eq!((s.over, s.ends), (false, Some(2_300_000)));
    s.extend(5, 2_100_000, 60_000);
    assert_eq!(s.ends, Some(2_600_000), "added to what is left");
    assert!(!Session::new("", 0, false, None, 5, 60_000).check(u64::MAX, 60_000).is_some(), "no limit");
}

#[test]
fn it_stays_on_its_sites() {
    let sites = vec!["docs.example".to_owned()];
    for inside in ["https://docs.example/", "https://www.docs.example/", "https://api.docs.example/x", "about:blank"] {
        assert!(within(&sites, &url(inside)), "{inside}");
    }
    for outside in ["https://example/", "https://evildocs.example/", "https://docs.example.evil/", "https://news.example/"] {
        assert!(!within(&sites, &url(outside)), "{outside}");
    }
    assert!(within(&[], &url("https://news.example/")));
    let mut s = Session::new("", 0, true, None, 0, 1);
    s.arrived(&url("https://a.example/"));
    s.arrived(&url("https://b.example/"));
    assert_eq!(s.sites, ["a.example"], "only the first");
}

#[test]
fn links_wait_until_it_is_over() {
    let mut s = Session::new("", 0, false, None, 0, 1);
    assert!(s.keep(url("https://a.example/")) && s.keep(url("https://a.example/")) && !s.keep(url("javascript:alert(1)")));
    assert_eq!(s.later.len(), 1);
    for i in 1..LATER_LIMIT {
        assert!(s.keep(url(&format!("https://{i}.example/"))));
    }
    assert!(!s.keep(url("https://more.example/")));
}

#[test]
fn newer_settings_are_kept_within_limits_and_can_be_reset() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("settings.json"), r#"{"theme":"Dark"}"#).unwrap();
    let mut s = SettingsStore::open(dir.path()).unwrap();
    assert_eq!((s.theme(), s.tracking(), s.sleep_after(), s.zoom(), s.focus_minutes()), (Theme::Dark, Tracking::Balanced, 5, 100, 25), "from an older version");
    for json in [r#"{"tracking":"Strict"}"#, r#"{"zoom":9000}"#, r#"{"sleep_after":0}"#, r#"{"ask_download":true}"#] {
        s.choose(serde_json::from_str(json).unwrap()).unwrap();
    }
    s.set_download_folder(Some(dir.path())).unwrap();
    let mut s = SettingsStore::open(dir.path()).unwrap();
    assert_eq!((s.tracking(), s.zoom(), s.sleep_after(), s.ask_download()), (Tracking::Strict, 300, 1, true));
    assert_eq!(s.download_folder(), Some(dir.path()));
    s.reset().unwrap();
    assert_eq!((s.theme(), s.tracking(), s.download_folder()), (Theme::System, Tracking::Balanced, None));
}

#[test]
fn only_the_last_hours_can_be_forgotten() {
    let dir = tempfile::tempdir().unwrap();
    let mut history = HistoryStore::open(dir.path()).unwrap();
    for at in [10, 20, 30] {
        history.add(PageEntry { url: format!("https://{at}.example/"), title: String::new(), at, ..Default::default() }).unwrap();
    }
    history.clear_since(20).unwrap();
    assert_eq!(history.all().map(|p| p.at).collect::<Vec<_>>(), [10]);
    history.clear().unwrap();
    assert_eq!(history.all().count(), 0);
}

#[test]
fn whoever_let_trackers_through_keeps_a_light_setting() {
    for (before, tracking, watches) in [(r#"{"ads_level":0}"#, Tracking::Basic, true), (r#"{"ads_level":0,"tracking":"Off","block_ads":false}"#, Tracking::Off, false), (r#"{"ads_level":2,"block_ads":false}"#, Tracking::Balanced, true)] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), before).unwrap();
        let s = SettingsStore::open(dir.path()).unwrap();
        assert_eq!((s.tracking(), s.watches(), s.ads_level() > 1), (tracking, watches, before.contains(":2")), "{before}");
    }
}
