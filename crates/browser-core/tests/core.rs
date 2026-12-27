use browser_core::{
    Url, address,
    closed_tabs::ClosedTabs,
    download_risk::is_risky,
    rename::adopt_old_data,
    https_policy::{HttpsAction::*, HttpsPolicy},
    json_file,
    permission::{self, PermissionAction},
    stores::*,
};
use std::fs;

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

/// One named test per case, so a failure says exactly which input broke.
macro_rules! cases {
    ($check:ident: $($name:ident($($arg:expr),+);)+) => { $(#[test] fn $name() { $check($($arg),+) })+ };
}

// Address bar

fn opens(text: &str, expected: &str) {
    assert_eq!(address::resolve(text, DEFAULT_SEARCH).as_str(), expected);
}
fn searches(text: &str, query: &str) {
    opens(text, &format!("{DEFAULT_SEARCH}{query}"));
}

cases! { opens:
    opens_a_bare_domain("example.com", "https://example.com/");
    opens_a_path_with_spaces_around("  example.com/a?b=c ", "https://example.com/a?b=c");
    opens_a_port("example.com:8443/x", "https://example.com:8443/x");
    opens_localhost_over_http("localhost:3000", "http://localhost:3000/");
    opens_a_loopback_address("127.0.0.1:8080/a", "http://127.0.0.1:8080/a");
    keeps_a_typed_http_address("http://example.com", "http://example.com/");
    opens_mixed_case("HTTPS://Example.com", "https://example.com/");
}
cases! { searches:
    searches_a_question("what is node.js", "what%20is%20node.js");
    searches_a_word("cats", "cats");
    searches_escape_symbols("a&b=c #1", "a%26b%3Dc%20%231");
    searches_javascript("javascript:alert(1)", "javascript%3Aalert%281%29");
    searches_data("data:text/html,hi", "data%3Atext%2Fhtml%2Chi");
    searches_file("file:///C:/secret.txt", "file%3A%2F%2F%2FC%3A%2Fsecret.txt");
    searches_a_number("3.14", "3.14");
    searches_an_email("me@example.com", "me%40example.com");
}
#[test]
fn shows_the_real_host_when_the_address_carries_a_fake_one() {
    assert_eq!(address::display_host(&url("https://apple.com@evil.example/")), "evil.example");
}
#[test]
fn shows_lookalike_letters_as_punycode() {
    assert!(address::display_host(&url("https://\u{430}pple.com/")).starts_with("xn--"));
}
#[test]
fn shows_a_nonstandard_port() {
    assert_eq!(address::display_host(&url("https://example.com:8443/")), "example.com:8443");
}

// HTTPS first

fn allowed(text: &str) {
    assert_eq!(HttpsPolicy::default().decide(&url(text), false), Allow);
}
cases! { allowed:
    allows_https("https://example.com");
    allows_localhost("http://localhost:3000");
    allows_loopback_v4("http://127.0.0.1");
    allows_loopback_v6("http://[::1]/");
}
const INSECURE: &str = "http://a.test/page";
#[test]
fn upgrades_an_insecure_site_first() {
    assert_eq!(HttpsPolicy::default().decide(&url(INSECURE), false), Upgrade);
}
#[test]
fn warns_instead_of_looping_when_a_site_redirects_back_to_http() {
    let mut policy = HttpsPolicy::default();
    policy.decide(&url(INSECURE), false);
    assert_eq!(policy.decide(&url(INSECURE), false), Warn);
    assert_eq!(policy.decide(&url(INSECURE), false), Warn);
}
#[test]
fn warns_after_a_failed_upgrade() {
    let mut policy = HttpsPolicy::default();
    policy.upgrade_failed("A.test");
    assert_eq!(policy.decide(&url(INSECURE), false), Warn);
}
#[test]
fn continuing_applies_to_that_host_only() {
    let mut policy = HttpsPolicy::default();
    policy.allow_insecure("a.test");
    assert_eq!(policy.decide(&url(INSECURE), false), Allow);
    assert_eq!(policy.decide(&url("http://b.a.test/"), false), Upgrade);
}
#[test]
fn tries_https_again_after_a_secure_load() {
    let mut policy = HttpsPolicy::default();
    policy.decide(&url(INSECURE), false);
    policy.settle();
    assert_eq!(policy.decide(&url(INSECURE), false), Upgrade);
}
#[test]
fn warns_when_a_page_keeps_bouncing_back_to_http() {
    let mut policy = HttpsPolicy::default();
    for _ in 0..5 {
        assert_eq!(policy.decide(&url(INSECURE), false), Upgrade);
        policy.settle();
    }
    assert_eq!(policy.decide(&url(INSECURE), false), Warn);
}

// Permissions

fn asks(kind: &str) {
    assert_eq!(permission::decide(kind, &url("https://example.com")), PermissionAction::Ask);
    assert_eq!(permission::decide(kind, &url("http://localhost:3000")), PermissionAction::Ask);
    assert_eq!(permission::decide(kind, &url("http://example.com")), PermissionAction::Deny);
}
cases! { asks:
    asks_for_camera("Camera");
    asks_for_microphone("Microphone");
    asks_for_location("Geolocation");
    asks_for_notifications("Notifications");
    asks_for_clipboard("ClipboardRead");
    asks_for_several_downloads("MultipleDownloads");
}
#[test]
fn denies_kinds_it_does_not_know() {
    assert_eq!(permission::decide("SomethingNew", &url("https://example.com")), PermissionAction::Deny);
}

// Downloads

fn risky(name: &str) {
    assert!(is_risky(name));
}
fn ordinary(name: &str) {
    assert!(!is_risky(name));
}
cases! { risky:
    flags_exe("a.exe");
    flags_a_disguised_exe("invoice.pdf.exe");
    flags_upper_case("a.MSI");
    flags_powershell("a.ps1");
    flags_script("a.js");
    flags_shortcut("a.lnk");
    flags_disk_image("a.iso");
    flags_trailing_dots_and_spaces("a.exe. ");
}
cases! { ordinary:
    leaves_pdf("a.pdf");
    leaves_jpg("a.jpg");
    leaves_zip("a.zip");
    leaves_a_name_without_extension("exe");
}

// Storage

fn page(url: &str, title: &str) -> PageEntry {
    PageEntry { url: url.into(), title: title.into(), at: 0, ..Default::default() }
}
fn urls(entries: Vec<&PageEntry>) -> Vec<String> {
    entries.into_iter().map(|e| e.url.clone()).collect()
}
#[test]
fn history_survives_a_restart_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    store.add(page("https://one.test/", "")).unwrap();
    store.add(page("https://two.test/", "")).unwrap();
    assert_eq!(store.newest(), Some(&page("https://two.test/", "")));
    assert_eq!(urls(HistoryStore::open(dir.path()).unwrap().search("")), ["https://two.test/", "https://one.test/"]);
}
#[test]
fn history_search_matches_title_and_address_ignoring_case() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    store.add(page("https://one.test/", "Cat pictures")).unwrap();
    store.add(page("https://CATS.test/", "Other")).unwrap();
    store.add(page("https://three.test/", "Dogs")).unwrap();
    assert_eq!(store.search("cat").len(), 2);
}
#[test]
fn history_removes_one_entry_or_all() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    store.add(page("https://one.test/", "")).unwrap();
    store.add(page("https://two.test/", "")).unwrap();
    store.remove(&page("https://one.test/", "")).unwrap();
    assert_eq!(urls(HistoryStore::open(dir.path()).unwrap().search("")), ["https://two.test/"]);
    store.clear().unwrap();
    assert!(HistoryStore::open(dir.path()).unwrap().search("").is_empty());
}
#[test]
fn history_drops_the_oldest_past_ten_thousand() {
    let dir = tempfile::tempdir().unwrap();
    let full: Vec<_> = (0..10_000).map(|i| page(&format!("https://{i}.test/"), "")).collect();
    json_file::save(&dir.path().join("history.json"), &full).unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    store.add(page("https://new.test/", "")).unwrap();
    let all = urls(store.search(""));
    assert_eq!(all.len(), 10_000);
    assert_eq!(all[0], "https://new.test/");
    assert_eq!(all[9_999], "https://9998.test/");
}
#[test]
fn favorites_toggle_on_and_off_and_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    FavoritesStore::open(dir.path()).unwrap().toggle(page("https://one.test/", "")).unwrap();
    let mut store = FavoritesStore::open(dir.path()).unwrap();
    assert!(store.contains("https://one.test/"));
    store.toggle(page("https://one.test/", "Renamed")).unwrap();
    assert!(FavoritesStore::open(dir.path()).unwrap().search("").is_empty());
}
#[test]
fn settings_have_defaults_and_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(dir.path()).unwrap();
    assert_eq!(store.search_prefix(), "https://www.google.com/search?q=");
    assert_eq!(store.theme(), Theme::System);
    assert!(store.restore_tabs());
    store.set_search_prefix("https://www.google.com/search?q=").unwrap();
    store.set_theme(Theme::Dark).unwrap();
    store.set_restore_tabs(false).unwrap();
    let again = SettingsStore::open(dir.path()).unwrap();
    assert_eq!(again.search_prefix(), "https://www.google.com/search?q=");
    assert_eq!(again.theme(), Theme::Dark);
    assert!(!again.restore_tabs());
}
#[test]
fn a_search_address_that_is_not_https_falls_back_to_the_default() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("settings.json"), r#"{"search_prefix":"http://evil.test/?q="}"#).unwrap();
    assert_eq!(SettingsStore::open(dir.path()).unwrap().search_prefix(), DEFAULT_SEARCH);
}
#[test]
fn session_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let session = Session { urls: vec!["https://one.test/".into(), "https://two.test/".into()], active: 1, pinned: 1, grouped: vec![None, None], ..Default::default() };
    SessionStore::open(dir.path()).save(&session).unwrap();
    assert_eq!(SessionStore::open(dir.path()).load().unwrap(), session);
}
fn survives_damage(content: &str) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("history.json"), content).unwrap();
    let mut store = HistoryStore::open(dir.path()).unwrap();
    assert!(store.search("").is_empty());
    store.add(page("https://one.test/", "")).unwrap();
    assert_eq!(HistoryStore::open(dir.path()).unwrap().search("").len(), 1);
}
cases! { survives_damage:
    survives_broken_json("{ not json");
    survives_an_empty_file("");
    survives_null("null");
    survives_a_null_entry("[null]");
}
#[test]
fn a_damaged_file_is_kept_as_bad() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("settings.json"), "{ not json").unwrap();
    assert_eq!(SettingsStore::open(dir.path()).unwrap().theme(), Theme::System);
    assert_eq!(fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), "{ not json");
}
#[test]
fn closed_tabs_come_back_latest_first_and_keep_25() {
    let mut closed = ClosedTabs::default();
    assert_eq!(closed.pop(), None);
    for i in 0..30 {
        closed.push(i.to_string(), String::new());
    }
    assert_eq!(closed.pop().as_deref(), Some("29"));
    assert_eq!(std::iter::from_fn(|| closed.pop()).count(), 24);
}
#[test]
fn an_insecure_request_may_be_sent_only_after_continuing() {
    let mut policy = HttpsPolicy::default();
    assert!(!policy.may_send(&url(INSECURE)));
    policy.decide(&url(INSECURE), false);
    assert!(!policy.may_send(&url(INSECURE)));
    policy.allow_insecure("a.test");
    assert!(policy.may_send(&url(INSECURE)));
    assert!(policy.may_send(&url("https://b.test/")) && policy.may_send(&url("http://localhost:3000/")));
}
#[test]
fn a_secure_page_on_another_host_settles_the_upgrade() {
    let mut policy = HttpsPolicy::default();
    policy.decide(&url("http://a.test/"), false);
    policy.settle(); // https://www.a.test/ loaded
    assert_eq!(policy.decide(&url("http://a.test/"), false), Upgrade);
}
#[test]
fn clicking_a_second_link_to_the_same_host_does_not_warn() {
    let mut policy = HttpsPolicy::default();
    assert_eq!(policy.decide(&url("http://a.test/1"), true), Upgrade);
    assert_eq!(policy.decide(&url("http://a.test/2"), true), Upgrade);
}
#[test]
fn tabs_share_what_was_allowed_but_not_their_attempts() {
    let mut first = HttpsPolicy::default();
    let mut second = first.for_another_tab();
    first.decide(&url(INSECURE), false);
    assert_eq!(second.decide(&url(INSECURE), false), Upgrade);
    first.allow_insecure("a.test");
    assert_eq!(second.decide(&url(INSECURE), false), Allow);
}
#[test]
fn a_guessed_scheme_keeps_the_http_address_as_a_fallback() {
    let fallback = |text| address::resolve_typed(text, DEFAULT_SEARCH).1.map(String::from);
    assert_eq!(fallback("192.168.1.1").as_deref(), Some("http://192.168.1.1/"));
    assert_eq!(fallback("router.test:8080/x").as_deref(), Some("http://router.test:8080/x"));
    assert_eq!(fallback("https://example.com"), None);
    assert_eq!(fallback("localhost:3000"), None);
    assert_eq!(fallback("cats"), None);
}
#[test]
fn an_unreadable_file_is_an_error_not_an_empty_list() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("favorites.json")).unwrap();
    assert!(FavoritesStore::open(dir.path()).is_err());
}
cases! { risky:
    flags_a_deployment_link("a.appref-ms");
    flags_a_diagnostic_package("a.diagcab");
    flags_a_windows_update_file("a.msu");
    flags_a_remote_desktop_file("a.rdp");
}

// Homepage, icons, pinned tabs and the move to the new name

fn visit(history: &mut HistoryStore, url: &str, times: usize) {
    for at in 0..times {
        history.add(PageEntry { url: url.into(), title: "t".into(), at: at as u64, ..Default::default() }).unwrap();
    }
}
#[test]
fn frequent_sites_come_most_visited_first_and_open_their_front_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut history = HistoryStore::open(dir.path()).unwrap();
    visit(&mut history, "https://www.video.test/watch?v=secret", 3);
    visit(&mut history, "https://news.test/a", 2);
    visit(&mut history, "https://news.test/b", 2);
    visit(&mut history, "https://once.test/", 1);
    visit(&mut history, "https://saved.test/", 9);
    let sites = history.frequent(8, &["saved.test".into()]);
    let shown: Vec<_> = sites.iter().map(|s| (s.url.as_str(), s.title.as_str())).collect();
    assert_eq!(shown, [("https://news.test/", "news.test"), ("https://www.video.test/", "video.test")]);
    assert_eq!(history.frequent(1, &[]).len(), 1);
}
#[test]
fn icons_survive_a_restart_and_are_forgotten_with_history() {
    let dir = tempfile::tempdir().unwrap();
    let mut icons = IconStore::open(dir.path()).unwrap();
    icons.set("a.test", "data:image/png;base64,AAAA").unwrap();
    icons.set("b.test", "data:image/png;base64,BBBB").unwrap();
    let mut icons = IconStore::open(dir.path()).unwrap();
    assert_eq!(icons.get("a.test"), Some("data:image/png;base64,AAAA"));
    icons.keep_only(&["b.test".into()]).unwrap();
    let icons = IconStore::open(dir.path()).unwrap();
    assert_eq!((icons.get("a.test"), icons.get("b.test").is_some()), (None, true));
}
#[test]
fn old_sessions_without_pinned_tabs_still_open() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("session.json"), r#"{"urls":["https://a.test/"],"active":0}"#).unwrap();
    assert_eq!(SessionStore::open(dir.path()).load().unwrap().pinned, 0);
}
#[test]
fn data_from_the_old_name_is_moved_once_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("Browser"), dir.path().join("Dust"));
    adopt_old_data(&old, &new).unwrap();
    assert!(!new.exists());
    fs::create_dir(&old).unwrap();
    fs::write(old.join("history.json"), "[]").unwrap();
    adopt_old_data(&old, &new).unwrap();
    assert!(new.join("history.json").exists() && !old.exists());
    fs::create_dir(&old).unwrap();
    fs::write(old.join("history.json"), "old").unwrap();
    adopt_old_data(&old, &new).unwrap();
    assert_eq!(fs::read_to_string(new.join("history.json")).unwrap(), "[]");
}
#[test]
fn a_folder_that_is_not_ours_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("Browser"), dir.path().join("Dust"));
    fs::create_dir(&old).unwrap();
    fs::write(old.join("something else.txt"), "x").unwrap();
    adopt_old_data(&old, &new).unwrap();
    assert!(old.exists() && !new.exists());
}

mod connection {
    use browser_core::connection::Connection;

    fn message(state: &str, certificate: &str) -> String {
        format!(r#"{{"visibleSecurityState":{{"securityState":"{state}","securityStateIssueIds":[]{certificate}}}}}"#)
    }
    const CERTIFICATE: &str = r#","certificateSecurityState":{"protocol":"TLS 1.3","keyExchange":"","keyExchangeGroup":"X25519","cipher":"AES_128_GCM",
        "certificate":["AA=="],"subjectName":"example.com","issuer":"Test CA","validFrom":1000,"validTo":2000.5,"certificateHasWeakSignature":false}"#;

    #[test]
    fn a_checked_page_is_secure_and_says_why() {
        let c = Connection::parse(&message("secure", CERTIFICATE));
        assert!(c.secure);
        let found = c.certificate.unwrap();
        assert_eq!((found.subject.as_str(), found.issuer.as_str(), found.protocol.as_str(), found.cipher.as_str(), found.valid_to),
            ("example.com", "Test CA", "TLS 1.3", "AES_128_GCM", 2000.5));
    }

    #[test]
    fn anything_else_is_not_secure() {
        for state in ["neutral", "insecure", "insecure-broken", "unknown", "info"] {
            let c = Connection::parse(&message(state, CERTIFICATE));
            assert!(!c.secure && c.certificate.is_some(), "{state}");
        }
        assert!(!Connection::parse(&message("secure", "")).secure, "no certificate");
        assert!(!Connection::parse("nonsense").secure);
    }
}

mod suggest {
    use browser_core::{stores::PageEntry, suggest::{Source, find}};

    fn page(url: &str, title: &str) -> PageEntry {
        PageEntry { url: url.into(), title: title.into(), at: 0, ..Default::default() }
    }
    fn urls(text: &str, pages: &[(Source, PageEntry)], limit: usize) -> Vec<String> {
        find(text, pages.iter().map(|(s, p)| (*s, p)), limit).into_iter().map(|f| f.page.url).collect()
    }

    #[test]
    fn addresses_that_start_with_the_text_come_first() {
        let pages = [
            (Source::History, page("https://news.test/about-dust", "All about it")),
            (Source::History, page("https://other.test/", "Dusty shelves")),
            (Source::History, page("https://www.dust.test/", "Home")),
        ];
        assert_eq!(urls("Dust", &pages, 5), ["https://www.dust.test/", "https://other.test/", "https://news.test/about-dust"]);
        assert_eq!(urls("https://www.dust", &pages, 5), ["https://www.dust.test/"]);
        assert_eq!(urls("dust", &pages, 1), ["https://www.dust.test/"]);
    }

    #[test]
    fn every_word_must_match_and_nothing_gives_nothing() {
        let pages = [(Source::Favorite, page("https://a.test/", "Green apple pie")), (Source::Favorite, page("https://b.test/", "Apple news"))];
        assert_eq!(urls("apple pie", &pages, 5), ["https://a.test/"]);
        assert!(urls("  ", &pages, 5).is_empty() && urls("https://", &pages, 5).is_empty() && urls("zebra", &pages, 5).is_empty());
    }

    #[test]
    fn a_page_is_offered_once_as_the_open_tab() {
        let pages = [(Source::Tab(7), page("https://a.test", "A")), (Source::Favorite, page("https://a.test/", "A")), (Source::History, page("http://www.a.test/", "A"))];
        let found = find("a.test", pages.iter().map(|(s, p)| (*s, p)), 5);
        assert_eq!(found.iter().map(|f| f.source).collect::<Vec<_>>(), [Source::Tab(7)]);
    }
}

mod reader {
    use browser_core::reader::{Article, Kind};

    fn article(paragraphs: usize, extra: &str) -> String {
        let long = "A sentence that is long enough to count as something to read. ".repeat(4);
        let blocks: Vec<String> = (0..paragraphs).map(|_| format!(r#"{{"kind":"text","text":"{long}"}}"#)).collect();
        format!(r#"{{"title":"T","blocks":[{}{extra}]}}"#, blocks.join(","))
    }

    #[test]
    fn reads_an_article_and_drops_empty_parts() {
        let a = Article::parse(&article(3, r#",{"kind":"heading","text":"  "},{"kind":"code","text":"x"}"#)).unwrap();
        assert_eq!((a.title.as_str(), a.blocks.len(), a.blocks[3].kind), ("T", 4, Kind::Code));
    }

    #[test]
    fn refuses_pages_with_little_to_read_and_anything_odd() {
        assert!(Article::parse(&article(2, "")).is_none());
        for odd in ["null", "", "[]", r#"{"title":1}"#, &article(3, r#",{"kind":"script","text":"x"}"#)] {
            assert!(Article::parse(odd).is_none(), "{odd}");
        }
    }

    #[test]
    fn a_huge_page_is_cut_short() {
        assert!(Article::parse(&article(9000, "")).unwrap().blocks.len() <= 3000);
    }
}
