//! The files of Dust's own pages, as they are served on the Mac: the same ones as on Windows.

use browser_core::words;
use std::borrow::Cow;

/// Where Dust's own pages are. Names that end in "invalid" exist nowhere on the internet.
pub const ORIGIN: &str = "https://browser-ui.invalid/";
/// The host of that address.
pub const HOST: &str = "browser-ui.invalid";

/// The same as `UI_HEADERS` in the Windows app's `engine.rs`.
pub const HEADERS: [(&str, &str); 3] = [
    ("Content-Security-Policy", "default-src 'none'; img-src 'self' data:; style-src 'self'; script-src 'self'; font-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"),
    ("X-Content-Type-Options", "nosniff"),
    ("Cache-Control", "no-store"),
];

pub struct File {
    pub body: Cow<'static, [u8]>,
    pub kind: &'static str,
}

macro_rules! ui {
    ($name:literal) => {
        &include_bytes!(concat!("../../browser/ui/", $name))[..]
    };
}

/// The file at this path below `ORIGIN`. Only these exist.
pub fn find(path: &str) -> Option<File> {
    const HTML: &str = "text/html";
    const CSS: &str = "text/css";
    const JS: &str = "text/javascript";
    const FONT: &str = "font/ttf";
    let (body, kind) = match path {
        "" => {
            // The buttons name their keys, and a Mac has other ones.
            let page = str::from_utf8(ui!("index.html")).expect("Dust's own page is text");
            let page = page.replace("(Alt+Left)", "(\u{2318}[)").replace("(Alt+Right)", "(\u{2318}])").replace(" (Alt+Home)", "").replace("Ctrl+", "\u{2318}");
            return Some(File { body: Cow::Owned(page.into_bytes()), kind: HTML });
        }
        "menu" => (ui!("menu.html"), HTML),
        "kit.css" => (ui!("kit.css"), CSS),
        "menu.css" => (ui!("menu.css"), CSS),
        "ui.css" => return Some(File { body: Cow::Owned([ui!("ui.css"), include_bytes!("mac.css")].concat()), kind: CSS }),
        "words.js" => {
            let start = format!("const LANG = \"{}\", WORDS = {};\n", words::now().code(), serde_json::json!(words::list()));
            return Some(File { body: Cow::Owned([start.as_bytes(), ui!("words.js")].concat()), kind: JS });
        }
        "look.js" => (ui!("look.js"), JS),
        "kit.js" => (ui!("kit.js"), JS),
        "ui.js" => (ui!("ui.js"), JS),
        "panels.js" => (ui!("panels.js"), JS),
        "pages.js" => (ui!("pages.js"), JS),
        "parts.js" => (ui!("parts.js"), JS),
        "passwords.js" => (ui!("passwords.js"), JS),
        "time.js" => (ui!("time.js"), JS),
        "keys.js" => (ui!("keys.js"), JS),
        "scenes.js" => (ui!("scenes.js"), JS),
        "assist.js" => (ui!("assist.js"), JS),
        "settings.js" => (ui!("settings.js"), JS),
        "menu.js" => (ui!("menu.js"), JS),
        "icons.ttf" => (ui!("icons.ttf"), FONT),
        "manrope-regular.ttf" => (ui!("manrope-regular.ttf"), FONT),
        "manrope-bold.ttf" => (ui!("manrope-bold.ttf"), FONT),
        _ => return None,
    };
    Some(File { body: Cow::Borrowed(body), kind })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &str) -> String {
        String::from_utf8(find(path).unwrap_or_else(|| panic!("{path} is missing")).body.into_owned()).unwrap()
    }

    /// What stands between these two, everywhere in the text.
    fn between(text: &str, from: &str, to: &str) -> Vec<String> {
        text.split(from).skip(1).filter_map(|rest| rest.split_once(to)).map(|(found, _)| found.trim_matches('"').to_owned()).collect()
    }

    #[test]
    fn everything_the_pages_ask_for_is_there() {
        let mut asked = Vec::new();
        for page in ["", "menu"] {
            let html = text(page);
            asked.extend(between(&html, "<script src=\"", "\""));
            asked.extend(between(&html, "<link rel=\"stylesheet\" href=\"", "\""));
        }
        assert!(asked.len() > 15, "{asked:?}");
        for sheet in asked.clone().iter().filter(|name| name.ends_with(".css")) {
            asked.extend(between(&text(sheet), "url(", ")").into_iter().filter(|name| !name.starts_with("data:") && !name.starts_with('#')));
        }
        assert!(asked.iter().any(|name| name == "icons.ttf"));
        for name in asked {
            assert!(find(&name).is_some(), "{name} is missing");
        }
    }

    #[test]
    fn nothing_else_is_served() {
        for path in ["nothing.js", "../src/main.rs", "ui.js?x", "/ui.js", "UI.JS", "notices"] {
            assert!(find(path).is_none(), "{path}");
        }
    }

    #[test]
    fn the_buttons_name_the_keys_of_a_mac() {
        let page = text("");
        assert!(page.contains("New tab (\u{2318}T)") && page.contains("Back (\u{2318}[)"));
        assert!(!page.contains("Ctrl") && !page.contains("Alt+"));
    }

    #[test]
    fn the_words_come_first() {
        assert!(text("words.js").starts_with("const LANG = \"en\", WORDS = {"));
    }

    #[test]
    fn the_headers_are_those_of_windows() {
        let source = include_str!("../../browser/src/engine.rs").replace("\r\n", "\n");
        let written = source.split_once("const UI_HEADERS: &str = \"").and_then(|(_, rest)| rest.split_once("\";")).unwrap().0;
        // A line that ends in a backslash goes on at the next word.
        let windows: String = written.split("\\\n").map(str::trim_start).collect::<String>().replace("\\r\\n", "\r\n");
        let mac = HEADERS.map(|(name, value)| format!("{name}: {value}")).join("\r\n");
        assert_eq!(windows, mac);
    }
}
