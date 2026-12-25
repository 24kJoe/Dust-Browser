//! Finds pages to offer while someone types in the address bar.

use crate::stores::PageEntry;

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
        if !found.iter().any(|(_, _, p)| plain(&p.url) == plain(&page.url)) {
            found.push((rank, source, page));
        }
        // History is newest first, so enough good matches end the search early.
        if found.iter().filter(|(rank, ..)| *rank == 0).count() >= limit {
            break;
        }
    }
    found.sort_by_key(|(rank, ..)| *rank);
    found.into_iter().take(limit).map(|(_, source, page)| Found { source, page: page.clone() }).collect()
}
