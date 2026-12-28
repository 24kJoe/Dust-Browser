//! What is offered while someone types, and the way out when an engine asks for proof that no robot is searching.

use super::*;
use crate::{guesses, popup::Offer};

const PAGES: usize = 4;
const REMEMBERED: usize = 60;

/// What the list below the address bar needs while it is open.
#[derive(Default)]
pub struct Typing {
    place: Option<(Anchor, i32)>,
    /// The arrow keys are on one of the lines, so the list must not change under them.
    pub(super) marked: bool,
    /// Answers of the engine: what was asked, with the engine in front, and what it said.
    known: Vec<(String, Vec<String>)>,
}

impl App {
    /// Where searches go. Private windows can have an engine of their own.
    pub(super) fn search_prefix(&self, private: bool) -> &str {
        self.settings.private_prefix().filter(|_| private).unwrap_or(self.settings.search_prefix())
    }

    /// The same with what was chosen about the engine's own AI. Only for searches that go out: the engine is known by the other one.
    pub(super) fn search_start(&self, private: bool) -> String {
        let start = self.settings.searching(self.search_prefix(private));
        self.search_language().map_or_else(|| start.to_owned(), |l| address::in_language(start, l))
    }

    /// Engines answer in the language of Dust. Where Windows speaks one that Dust doesn't, they decide by themselves.
    fn search_language(&self) -> Option<Language> {
        self.settings.language().or_else(window::known_language)
    }

    /// Offers open tabs, favorites and visited pages for what is being typed, and what the engine thinks it may become.
    pub(super) fn suggest(&mut self, window: WindowId, text: String, x: i32, y: i32, width: i32) {
        let Some((hwnd, private)) = self.window(window).map(|w| (w.hwnd, w.private)) else { return };
        if text.trim().is_empty() {
            return self.close_suggestions();
        }
        self.typing.marked = false;
        self.typing.place = Some((Anchor { x, y: y + window::top_strip(hwnd), side: Side::Left }, width));
        if self.asks(&text, private) && !self.typing.known.iter().any(|(asked, _)| *asked == self.question(&text)) {
            guesses::ask(guesses::Question { prefix: self.search_prefix(private).to_owned(), language: self.search_language(), text: text.clone(), window: dispatcher().0 as isize });
        }
        self.show_suggestions(window, text);
    }

    /// Whether this may go to the engine before it is searched for. Never in private windows, and never an address.
    fn asks(&self, text: &str, private: bool) -> bool {
        !private && self.settings.live_search() && guesses::knows(self.search_prefix(private)) && suggest::may_ask(text) && self.is_search(text, private)
    }

    fn is_search(&self, text: &str, private: bool) -> bool {
        let prefix = self.search_prefix(private);
        address::resolve_typed(text, prefix).0.as_str().starts_with(prefix) && !text.trim().starts_with("https://")
    }

    fn question(&self, text: &str) -> String {
        format!("{}{}", self.search_prefix(false), text.trim().to_lowercase())
    }

    pub(super) fn guessed(&mut self, prefix: &str, text: String, words: Vec<String>) {
        if self.typing.known.len() >= REMEMBERED {
            self.typing.known.remove(0);
        }
        self.typing.known.push((format!("{prefix}{}", text.trim().to_lowercase()), words));
        // The answer may be late: more was typed, a line was chosen, or the list is closed.
        if let Some(window) = self.popup.open().filter(|o| matches!(&o.kind, Kind::Suggestions(typed, _) if *typed == text)).map(|o| o.window)
            && !self.typing.marked
        {
            self.show_suggestions(window, text);
        }
    }

    pub(super) fn forget_guesses(&mut self) {
        self.typing.known.clear();
    }

    /// The engine's words for this text. Until they are here, those for its beginning that still fit.
    fn guesses(&self, text: &str) -> Vec<String> {
        let question = self.question(text);
        let typed = text.trim().to_lowercase();
        let known = |q: &str| self.typing.known.iter().find(|(asked, _)| asked == q).map(|(_, words)| words);
        if let Some(words) = known(&question) {
            return words.clone();
        }
        let earlier = question.char_indices().rev().map(|(at, _)| &question[..at]).take(typed.chars().count()).find_map(|q| known(q.trim_end()));
        earlier.into_iter().flatten().filter(|w| w.to_lowercase().starts_with(&typed) && w.to_lowercase() != typed).cloned().collect()
    }

    fn show_suggestions(&mut self, window: WindowId, text: String) {
        let Some((anchor, width)) = self.typing.place else { return };
        let Some((private, active)) = self.window(window).map(|w| (w.private, w.active)) else { return };
        let asks = self.asks(&text, private);
        let tabs: Vec<(Source, PageEntry)> = self.tabs_for(window).into_iter()
            .filter(|t| t.id != active && t.is_web())
            .filter_map(|t| Some((Source::Tab(t.id), entry(t.page()?, t.label()))))
            .collect();
        // Private windows show neither visited sites nor bookmarks.
        let history = self.history.all().filter(|_| !private).map(|p| (Source::History, p));
        let favorites = self.favorites.search("").into_iter().filter(|_| !private).map(|p| (Source::Favorite, p));
        let found = suggest::find(&text, tabs.iter().map(|(s, p)| (*s, p)).chain(favorites).chain(history), if asks { PAGES } else { SUGGESTIONS });
        let mut offers: Vec<Offer> = found.into_iter().map(Offer::Page).collect();
        if asks {
            let room = SUGGESTIONS - offers.len();
            offers.extend(self.guesses(&text).into_iter().take(room).map(Offer::Search));
        }
        let engine = engine_name(self.search_prefix(private)).unwrap_or("the web");
        let mut rows = vec![if self.is_search(&text, private) {
            json!({ "id": 0, "icon": "search", "title": text.trim(), "detail": say!("Search {0~}", engine) })
        } else {
            json!({ "id": 0, "icon": "globe", "title": text.trim(), "detail": tr("Open website") })
        }];
        let mut fills = vec![text.clone()];
        for (i, offer) in offers.iter().enumerate() {
            match offer {
                Offer::Page(f) => {
                    let host = Url::parse(&f.page.url).map(|u| display_host(&u)).unwrap_or_default();
                    let icon = match f.source { Source::Tab(_) => "tab", Source::Favorite => "favorite_on", Source::History => "history" };
                    rows.push(json!({ "id": i + 1, "icon": icon, "image": self.icon_for(&f.page.url), "title": if f.page.title.is_empty() { &host } else { &f.page.title },
                        "detail": f.page.url, "tab": matches!(f.source, Source::Tab(_)) }));
                    fills.push(f.page.url.clone());
                }
                Offer::Search(words) => {
                    rows.push(json!({ "id": i + 1, "icon": "search", "title": words, "typed": text.trim(), "detail": "" }));
                    fills.push(words.clone());
                }
            }
        }
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "suggestions", "typed": text, "fills": fills }));
        }
        self.open_popup(window, anchor, Kind::Suggestions(text, offers), json!({ "type": "suggestions", "rows": rows, "width": width }));
    }

    pub(super) fn close_suggestions(&mut self) {
        if self.popup.shows_suggestions() {
            self.popup.close();
        }
    }

    pub(super) fn pick(&mut self, window: WindowId, typed: &str, offers: &[Offer], index: usize) {
        let Some(index) = index.checked_sub(1) else { return self.command(window, Command::Go { text: typed.to_owned(), new_tab: false }) };
        match offers.get(index) {
            Some(Offer::Page(Found { source: Source::Tab(tab), .. })) => self.go_to_tab(*tab),
            Some(Offer::Page(f)) => self.command(window, Command::Open { url: f.page.url.clone() }),
            Some(Offer::Search(words)) => {
                let private = self.window(window).is_some_and(|w| w.private);
                let url = address::search(words, &self.search_start(private));
                self.command(window, Command::Open { url: url.into() });
            }
            None => {}
        }
    }

    /// Searches for the same words with another engine, in the tab where Google asks for proof.
    pub(super) fn search_elsewhere(&mut self, window: WindowId, name: &str) {
        let Some(words) = self.window(window).and_then(|w| w.tab()).and_then(|t| address::blocked_search(t.committed.as_ref().filter(|_| t.is_web())?)) else { return };
        if let Some((_, prefix)) = ENGINES.iter().find(|(n, _)| *n == name) {
            self.command(window, Command::Open { url: address::search(&words, prefix).into() });
        }
    }
}

pub(super) fn engine_name(prefix: &str) -> Option<&'static str> {
    ENGINES.iter().find(|(_, p)| *p == prefix).map(|(n, _)| *n)
}
