//! Finds pages to offer while someone types in the address bar.

use crate::stores::PageEntry;
use std::collections::HashSet;

const LONGEST: usize = 100;

/// Whether these words may be sent to the search engine while they are still being typed.
/// What looks like an address for mail, a card or a phone number waits until the person really searches for it.
pub fn may_ask(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text.chars().count() <= LONGEST && !text.contains(['@', '\\']) && !text.contains("://")
        && text.chars().filter(|c| c.is_numeric()).count() <= 8 && !text.contains(char::is_control)
}

/// Reads the engine's answer, `["typed", ["one", "two"], ...]`. It comes from outside, so anything odd in it is left out.
pub fn guesses(answer: &[u8], typed: &str, limit: usize) -> Vec<String> {
    let Ok(answer) = serde_json::from_slice::<serde_json::Value>(answer) else { return Vec::new() };
    let mut seen = vec![typed.trim().to_lowercase()];
    let mut found = Vec::new();
    for words in answer[1].as_array().into_iter().flatten().filter_map(|w| w.as_str()) {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let odd = |c: char| c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        if words.is_empty() || words.chars().count() > LONGEST || words.contains(odd) || seen.contains(&words.to_lowercase()) {
            continue;
        }
        seen.push(words.to_lowercase());
        found.push(words);
        if found.len() == limit {
            break;
        }
    }
    found
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Tab(usize),
    Favorite,
    History,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub source: Source,
    pub page: PageEntry,
}

fn plain(url: &str) -> &str {
    let url = url.split_once("://").map_or(url, |(_, rest)| rest);
    url.strip_prefix("www.").unwrap_or(url).trim_end_matches('/')
}

/// Every word must be in the title or address. Addresses that start with the text come first, then titles
/// with a word that does. Each address is offered once, as an open tab if it is one.
pub fn find<'a>(text: &str, pages: impl Iterator<Item = (Source, &'a PageEntry)>, limit: usize) -> Vec<Found> {
    let text = text.trim().to_lowercase();
    let typed = plain(&text);
    let words: Vec<&str> = text.split_whitespace().collect();
    if typed.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u8, Source, &PageEntry)> = Vec::new();
    // A long history is looked through at every letter, so what was found already is known without going through it.
    let (mut seen, mut best) = (HashSet::new(), 0);
    for (source, page) in pages {
        let (title, url) = (page.title.to_lowercase(), page.url.to_lowercase());
        let address = plain(&url);
        let rank = if address.starts_with(typed) {
            0
        } else if !words.iter().all(|w| title.contains(w) || address.contains(w)) {
            continue;
        } else if title.split(|c: char| !c.is_alphanumeric()).any(|word| word.starts_with(words[0])) {
            1
        } else {
            2
        };
        if seen.insert(plain(&page.url)) {
            found.push((rank, source, page));
            best += usize::from(rank == 0);
        }
        // History is newest first, so enough good matches end the search early.
        if best >= limit {
            break;
        }
    }
    found.sort_by_key(|(rank, ..)| *rank);
    found.into_iter().take(limit).map(|(_, source, page)| Found { source, page: page.clone() }).collect()
}
