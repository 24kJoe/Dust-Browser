//! Turns what was typed in the address bar into a page to open.

use crate::words::Language;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use std::net::Ipv4Addr;
use url::{Host, Url};

const QUERY: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

/// One of Dust's own pages, written the way browsers write theirs: `dust://settings/privacy`. The names that people know from Chrome and Edge work too.
/// Gives the page and the part of it.
pub fn own_page(text: &str) -> Option<(&'static str, String)> {
    let text = text.trim().to_ascii_lowercase();
    let rest = ["dust://", "chrome://", "edge://"].iter().find_map(|s| text.strip_prefix(s))?;
    let (page, part) = rest.split_once('/').unwrap_or((rest, ""));
    let part = part.trim_matches('/');
    let page = match page {
        "settings" => "settings",
        "history" => "history",
        "bookmarks" | "favorites" => "bookmarks",
        "downloads" => "downloads",
        "extensions" => "extensions",
        "profiles" => "profiles",
        "passwords" | "password-manager" => "passwords",
        "time" => "time",
        "shortcuts" => "shortcuts",
        "newtab" | "home" => "home",
        _ => return None,
    };
    let part = match (page, part) {
        ("settings", "appearance" | "languages") => "look",
        ("settings", "onstartup") => "home",
        ("settings", "performance") => "tabs",
        ("settings", "content") => "sites",
        ("settings", "autofill") => "passwords",
        ("settings", "clearbrowserdata") => "clear",
        ("settings", "help" | "reset") => "about",
        (_, part) => part,
    };
    (part.len() < 40 && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| (page, part.to_owned()))
}

/// Only http and https are ever opened; all other text becomes a search.
pub fn resolve(text: &str, search_prefix: &str) -> Url {
    resolve_typed(text, search_prefix).0
}

/// Also gives the http version when https was only our guess, to offer if https does not work.
pub fn resolve_typed(text: &str, search_prefix: &str) -> (Url, Option<Url>) {
    let text = text.trim();
    if let Some(url) = typed_url(text) {
        return (url, None);
    }
    if let Some(url) = guessed_url(text) {
        let fallback = if url.scheme() == "https" { Url::parse(&format!("http://{text}")).ok() } else { None };
        return (url, fallback);
    }
    (search(text, search_prefix), None)
}

/// Searches for these words, even if they could be an address.
pub fn search(words: &str, search_prefix: &str) -> Url {
    Url::parse(&with_words(search_prefix, words)).expect("search prefix is a checked https address")
}

/// Puts words at the end of an address.
pub fn with_words(prefix: &str, words: &str) -> String {
    format!("{prefix}{}", utf8_percent_encode(words, QUERY))
}

/// The same search with results in this language. Every engine has its own word for it.
pub fn in_language(search_prefix: &str, language: Language) -> String {
    let engine = Url::parse(search_prefix).ok();
    let code = language.code();
    let wish = match engine.as_ref().and_then(Url::host_str) {
        Some("www.google.com") => format!("hl={code}"),
        Some("www.bing.com") => format!("setlang={code}"),
        Some("search.brave.com") => format!("lang={code}"),
        Some("duckduckgo.com") => format!("kad={}", match language { Language::En => "en_US", Language::Ar => "ar_SA", Language::Es => "es_ES" }),
        _ => return search_prefix.to_owned(),
    };
    // The words that are searched for stay at the end.
    let at = search_prefix.rfind(['?', '&']).map_or(search_prefix.len(), |at| at + 1);
    format!("{}{wish}&{}", &search_prefix[..at], &search_prefix[at..])
}

/// What was searched for, if this is a page of results from the search engine with this prefix.
pub fn search_words(url: &Url, search_prefix: &str) -> Option<String> {
    let engine = Url::parse(search_prefix).ok()?;
    let (name, _) = engine.query_pairs().last()?;
    if url.origin() != engine.origin() || url.path() != engine.path() {
        return None;
    }
    let words = url.query_pairs().find(|(n, _)| *n == name)?.1;
    // One line, however it was typed, and no characters that turn the text around.
    let plain: String = words.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let words = plain.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    (!words.is_empty()).then_some(words)
}

/// What was searched for, if this is the page on which Google wants proof that no robot is searching.
pub fn blocked_search(page: &Url) -> Option<String> {
    if page.scheme() != "https" || !page.host_str()?.starts_with("www.google.") || !page.path().starts_with("/sorry/") {
        return None;
    }
    let wanted = page.query_pairs().find(|(n, _)| n == "continue")?.1;
    let mut wanted = Url::parse(&wanted).ok()?;
    let host = wanted.host_str()?.to_owned();
    if !host.starts_with("www.google.") {
        return None;
    }
    // Every country has its own address for the same thing.
    wanted.set_host(Some("www.google.com")).ok()?;
    search_words(&wanted, crate::stores::DEFAULT_SEARCH)
}

/// The host the page really comes from, with non-ASCII letters shown as punycode.
pub fn display_host(url: &Url) -> String {
    match (url.host_str(), url.port()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_owned(),
        (None, _) => format!("{}:", url.scheme()),
    }
}

/// True for pages served by this computer.
pub fn is_local(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn typed_url(text: &str) -> Option<Url> {
    let (scheme, _) = text.split_once("://")?;
    let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
    web.then(|| Url::parse(text).ok()).flatten()
}

fn guessed_url(text: &str) -> Option<Url> {
    if text.contains(char::is_whitespace) {
        return None;
    }
    let authority = text.split(['/', '?', '#']).next()?;
    if authority.contains(['@', '\\']) || !looks_like_host(without_port(authority)?) {
        return None;
    }
    let url = Url::parse(&format!("https://{text}")).ok()?;
    if is_local(&url) { Url::parse(&format!("http://{text}")).ok() } else { Some(url) }
}

fn without_port(authority: &str) -> Option<&str> {
    let end = if authority.starts_with('[') { authority.find(']')? + 1 } else { authority.find(':').unwrap_or(authority.len()) };
    let (host, rest) = authority.split_at(end);
    let port_ok = rest.is_empty() || rest.strip_prefix(':').is_some_and(|p| p.parse::<u16>().is_ok());
    port_ok.then_some(host)
}

fn looks_like_host(host: &str) -> bool {
    if host.starts_with('[') || host.eq_ignore_ascii_case("localhost") || host.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    let labels: Vec<_> = host.trim_end_matches('.').split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty())
        && labels.last().is_some_and(|l| l.chars().count() >= 2 && l.starts_with(char::is_alphabetic))
}

#[cfg(test)]
mod own_pages {
    use super::own_page;

    #[test]
    fn are_found_by_their_address_and_by_the_names_of_other_browsers() {
        for (typed, page, part) in [("dust://settings/privacy", "settings", "privacy"), (" Chrome://Settings/Privacy/ ", "settings", "privacy"), ("chrome://settings/appearance", "settings", "look"),
            ("edge://history", "history", ""), ("dust://bookmarks", "bookmarks", ""), ("chrome://newtab", "home", "")] {
            assert_eq!(own_page(typed), Some((page, part.to_owned())), "{typed}");
        }
        for typed in ["settings", "https://settings/privacy", "dust://", "chrome://flags", "dust://settings/<b>", "dust:settings"] {
            assert_eq!(own_page(typed), None, "{typed}");
        }
    }
}
