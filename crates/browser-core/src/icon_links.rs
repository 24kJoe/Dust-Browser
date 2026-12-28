//! Finds the sharpest picture that a website offers of itself. The one in a tab is often only 16 dots wide.

use url::Url;

const MOST: usize = 6;

/// The addresses of a site's pictures, the best first. `html` is its front page, and `page` where that is.
pub fn icon_links(html: &str, page: &Url) -> Vec<Url> {
    let mut found: Vec<(u32, Url)> = Vec::new();
    // Text in ASCII letters stays at the same places when it gets small.
    let small = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = small[from..].find("<link").map(|i| from + i) {
        let Some(end) = small[at..].find('>').map(|i| at + i) else { break };
        from = end;
        let (tag, low) = (&html[at..end], &small[at..end]);
        let rel = value(low, low, "rel").unwrap_or_default();
        let kinds: Vec<&str> = rel.split_ascii_whitespace().collect();
        let apple = kinds.iter().any(|k| k.starts_with("apple-touch-icon"));
        if !apple && !kinds.contains(&"icon") {
            continue;
        }
        let Some(url) = value(tag, low, "href").and_then(|href| page.join(&href.replace("&amp;", "&")).ok()).filter(|u| matches!(u.scheme(), "http" | "https")) else { continue };
        let size = value(low, low, "sizes").unwrap_or_default().split_ascii_whitespace().filter_map(|s| s.split('x').next()?.parse::<u32>().ok()).max();
        let drawn = url.path().ends_with(".svg") || value(low, low, "type").is_some_and(|t| t.contains("svg"));
        // Something drawn is sharp at any size. More than 512 dots only take time.
        let worth = if drawn { 400 } else { match size { Some(s) if s > 512 => 100, Some(s) => s, None if apple => 180, None => 32 } };
        if !found.iter().any(|(_, u)| *u == url) {
            found.push((worth, url));
        }
    }
    // Where many sites have one without saying so.
    for (worth, path) in [(120, "/apple-touch-icon.png"), (20, "/favicon.ico")] {
        if let Ok(url) = page.join(path) && !found.iter().any(|(_, u)| *u == url) {
            found.push((worth, url));
        }
    }
    found.sort_by_key(|(worth, _)| std::cmp::Reverse(*worth));
    found.into_iter().map(|(_, url)| url).take(MOST).collect()
}

/// What a tag says about one thing. `low` is the same tag in small letters.
fn value<'a>(tag: &'a str, low: &str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    loop {
        let at = from + low[from..].find(name)?;
        from = at + name.len();
        if !low[..at].ends_with(|c: char| c.is_ascii_whitespace() || c == '"' || c == '\'') {
            continue;
        }
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=').map(str::trim_start) else { continue };
        return match rest.chars().next()? {
            q @ ('"' | '\'') => rest[1..].split(q).next(),
            _ => rest.split(|c: char| c.is_ascii_whitespace()).next(),
        };
    }
}

/// What kind of picture a file is, by how it begins. Nothing for what can't be shown.
pub fn picture_kind(file: &[u8]) -> Option<&'static str> {
    let text = || std::str::from_utf8(&file[..file.len().min(600)]).map_or(false, |t| t.contains("<svg"));
    match file {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [0, 0, 1, 0, ..] => Some("image/x-icon"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ if text() => Some("image/svg+xml"),
        _ => None,
    }
}
