//! Decides what a page may load, which windows it may open and where it may send someone. The lists come from the web, see `Lists`.

use crate::{Url, film::Film};
use adblock::{Engine, lists::{FilterSet, ParseOptions}, request::Request};
use std::collections::HashSet;

/// Two sets of rules: one for what pages load, and one for where they may lead.
pub struct Shield {
    loads: Engine,
    leads: Engine,
    film: Film,
}

/// Names that betting sites keep while their addresses change every few days. They only count for pages nobody asked for.
const BETTING: [&str; 26] = ["1xbet", "xbet", "1xbit", "melbet", "mostbet", "betwinner", "linebet", "megapari", "888starz", "22bet", "1win", "pin-up", "pinup", "betway", "bet365", "betandyou", "paripesa",
    "parimatch", "casino", "sportsbook", "jackpot", "betting", "gamble", "roulette", "aviator-game", "888casino"];

/// What a page needs to hide advertisements, as rules for its style.
#[derive(Debug, Default, PartialEq)]
pub struct Hiding {
    pub css: String,
    /// The page's own names may be asked about too.
    pub more: bool,
    except: HashSet<String>,
}

/// What was pressed just before a window opened.
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    /// A link that can be seen, and where it leads.
    Link(Url),
    Button,
    /// A player, something invisible that covers the page, or the bare page.
    Elsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Open,
    /// Not opened, but the person can still say that they want it.
    Ask,
    Drop,
}

impl Shield {
    pub fn build(lists: &[String], betting: &str) -> Self {
        let (mut loads, mut leads) = (FilterSet::new(false), FilterSet::new(false));
        for line in lists.iter().flat_map(|l| l.lines()).filter(|l| is_useful(l)) {
            match window_rule(line) {
                Some((rule, also)) => {
                    let _ = leads.add_filter(&rule, ParseOptions::default());
                    if let Some(also) = also {
                        let _ = loads.add_filter(&also, ParseOptions::default());
                    }
                }
                None => {
                    let _ = loads.add_filter(line, ParseOptions::default());
                }
            }
        }
        for host in betting.lines().filter_map(|l| l.strip_prefix("0.0.0.0 ")).map(str::trim).filter(|h| h.contains('.') && *h != "0.0.0.0") {
            let _ = leads.add_filter(&format!("||{host}^$document"), ParseOptions::default());
        }
        Self { loads: Engine::from_filter_set(loads, true), leads: Engine::from_filter_set(leads, true), film: Film::read(lists) }
    }

    /// Ready to use again without reading the lists, which takes much longer.
    pub fn to_bytes(&self) -> Vec<u8> {
        let (film, loads, leads) = (serde_json::to_vec(&self.film).unwrap_or_default(), self.loads.serialize(), self.leads.serialize());
        [&(film.len() as u64).to_le_bytes()[..], &film, &(loads.len() as u64).to_le_bytes(), &loads, &leads].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let part = |bytes: &'_ [u8]| -> Option<(Vec<u8>, usize)> {
            let (size, rest) = bytes.split_first_chunk::<8>()?;
            let size = usize::try_from(u64::from_le_bytes(*size)).ok()?;
            Some((rest.get(..size)?.to_vec(), size + 8))
        };
        let (film, used) = part(bytes)?;
        let (first, more) = part(&bytes[used..])?;
        let second = &bytes[used + more..];
        let read = |bytes: &[u8]| {
            let mut engine = Engine::default();
            engine.deserialize(bytes).ok()?;
            Some(engine)
        };
        Some(Self { loads: read(&first)?, leads: read(second)?, film: serde_json::from_slice(&film).ok()? })
    }

    pub fn film(&self) -> &Film {
        &self.film
    }

    /// Whether this part of a page is an advertisement or follows people around. `kind` is the word that filter lists use for it.
    pub fn blocks(&self, url: &str, page: &str, kind: &str) -> bool {
        Request::new(url, page, kind).is_ok_and(|r| self.loads.check_network_request(&r).matched)
    }

    /// Whether this is a page that nobody goes to on purpose from there: an advertiser or a betting site.
    pub fn leads_astray(&self, url: &Url, from: &Url) -> bool {
        if !apart(url, from) {
            return false;
        }
        let listed = Request::new(url.as_str(), from.as_str(), "document").is_ok_and(|r| self.leads.check_network_request(&r).matched);
        listed || is_betting(url) || self.blocks(url.as_str(), from.as_str(), "subdocument")
    }

    pub fn hiding(&self, page: &str) -> Hiding {
        let found = self.loads.url_cosmetic_resources(page);
        Hiding { css: hide(found.hide_selectors), more: !found.generichide, except: found.exceptions }
    }

    /// Rules for names that this page really uses. There are far too many for a page to get them all.
    pub fn hiding_for(&self, hiding: &Hiding, classes: &[String], ids: &[String]) -> String {
        if hiding.more { hide(self.loads.hidden_class_id_selectors(classes, ids, &hiding.except)) } else { String::new() }
    }
}

/// One rule for each, since a browser drops a whole rule when it does not know a part of it.
fn hide(selectors: impl IntoIterator<Item = String>) -> String {
    selectors.into_iter().filter(|s| !s.contains(['{', '}'])).map(|s| format!("{s}{{display:none!important}}")).collect()
}

/// Leaves out what only works with scripts inside the page, which Dust does not add.
fn is_useful(line: &str) -> bool {
    !line.is_empty() && !line.starts_with(['!', '[']) && !["+js(", ":has-text(", ":matches-", ":upward(", ":remove(", ":style(", ":xpath(", ":-abp-", ":others(", ":watch-attr("].iter().any(|word| line.contains(word))
}

/// Rules about windows, which the filter engine does not know, as rules about pages. The second is what remains for other things.
fn window_rule(line: &str) -> Option<(String, Option<String>)> {
    if line.contains("##") {
        return None;
    }
    let (address, options) = line.rsplit_once('$')?;
    let options: Vec<&str> = options.split(',').collect();
    if !options.contains(&"popup") {
        return None;
    }
    const KINDS: [&str; 13] = ["script", "image", "stylesheet", "object", "subdocument", "frame", "xmlhttprequest", "xhr", "websocket", "media", "font", "ping", "other"];
    let (kinds, rest): (Vec<&str>, Vec<&str>) = options.into_iter().filter(|o| !matches!(*o, "popup" | "document" | "doc")).partition(|o| KINDS.contains(o));
    let with = |kinds: &[&str]| format!("{address}${}", [kinds, &rest].concat().join(","));
    Some((with(&["document"]), (!kinds.is_empty()).then(|| with(&kinds))))
}

pub fn is_betting(url: &Url) -> bool {
    url.host_str().is_some_and(|host| BETTING.iter().any(|name| host.contains(name)))
}

/// Whether two pages belong to different sites. "mail.example.com" and "example.com" are one.
pub fn apart(a: &Url, b: &Url) -> bool {
    a.host_str() != b.host_str() && Request::new(a.as_str(), b.as_str(), "document").map_or(true, |r| r.is_third_party)
}

/// What becomes of a window that a page wants to open. `frame` is the part of the page that wants it.
/// Without lists this still works, as it is mostly about whether the person asked for it.
pub fn judge(shield: Option<&Shield>, target: &Url, page: &Url, frame: Option<&Url>, press: Option<&Press>) -> Verdict {
    let chosen = matches!(press, Some(Press::Link(link)) if same_page(link, target));
    if shield.map_or_else(|| is_betting(target) && apart(target, page), |s| s.leads_astray(target, page)) {
        return if chosen { Verdict::Ask } else { Verdict::Drop };
    }
    if chosen || !apart(target, page) {
        return Verdict::Open;
    }
    // Inside a frame of another site, such as a player, Dust cannot see what was pressed.
    if let Some(frame) = frame.filter(|f| apart(f, page)) {
        return if apart(target, frame) { Verdict::Ask } else { Verdict::Open };
    }
    match press {
        None | Some(Press::Button) => Verdict::Open,
        Some(Press::Link(link)) if !apart(link, target) => Verdict::Open,
        Some(Press::Link(_) | Press::Elsewhere) => Verdict::Ask,
    }
}

pub fn same_page(a: &Url, b: &Url) -> bool {
    let plain = |u: &Url| { let mut u = u.clone(); u.set_fragment(None); u };
    plain(a) == plain(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn shield() -> Shield {
        let list = "! a comment\n||ads.example^\n||tracker.example^$third-party\n||pop.example^$popup\n||both.example^$popup,script\n@@||pop.example/fine^$popup\n##.banner\nnews.example##.sponsored\n@@||calm.example^$generichide\nnews.example##+js(no, thanks)\n###ad_top";
        Shield::build(&[list.into()], "# hosts\n0.0.0.0 0.0.0.0\n0.0.0.0 lucky.example")
    }

    #[test]
    fn blocks_what_is_listed_and_nothing_else() {
        for s in [shield(), Shield::from_bytes(&shield().to_bytes()).unwrap()] {
            assert!(s.blocks("https://ads.example/a.js", "https://news.example/", "script"));
            assert!(s.blocks("https://both.example/a.js", "https://news.example/", "script"));
            assert!(!s.blocks("https://both.example/a.png", "https://news.example/", "image"));
            assert!(s.blocks("https://cdn.tracker.example/t.gif", "https://news.example/", "image"));
            assert!(!s.blocks("https://tracker.example/t.gif", "https://tracker.example/", "image"));
            assert!(!s.blocks("https://pop.example/a.js", "https://news.example/", "script"));
            assert!(!s.blocks("https://news.example/a.js", "https://news.example/", "script"));
        }
        assert!(Shield::from_bytes(b"not a file").is_none());
        assert!(Shield::from_bytes(&[255; 40]).is_none());
    }

    #[test]
    fn knows_where_nobody_wants_to_go() {
        let (s, from) = (shield(), url("https://films.example/watch"));
        for bad in ["https://pop.example/x", "https://both.example/", "https://lucky.example/", "https://1xbet-88812.example/", "https://ads.example/click"] {
            assert!(s.leads_astray(&url(bad), &from), "{bad}");
        }
        for good in ["https://pop.example/fine/", "https://other.example/", "https://films.example/next"] {
            assert!(!s.leads_astray(&url(good), &from), "{good}");
        }
        // A site may lead to its own pages.
        assert!(!s.leads_astray(&url("https://lucky.example/b"), &url("https://lucky.example/a")));
    }

    #[test]
    fn hides_what_is_listed_for_the_page() {
        let s = shield();
        assert!(s.hiding("https://news.example/").css.contains(".sponsored{display:none!important}"));
        assert!(!s.hiding("https://films.example/").css.contains(".sponsored"));
        let h = s.hiding("https://films.example/");
        assert_eq!(s.hiding_for(&h, &["banner".into(), "text".into()], &["ad_top".into()]).matches("display:none").count(), 2);
        let calm = s.hiding("https://calm.example/");
        assert!(!calm.more);
        assert_eq!(s.hiding_for(&calm, &["banner".into()], &[]), "");
    }

    #[test]
    fn opens_only_windows_that_were_asked_for() {
        let s = shield();
        let page = url("https://films.example/watch");
        let ask = |target: &str, frame: Option<&str>, press: Option<Press>| judge(Some(&s), &url(target), &page, frame.map(url).as_ref(), press.as_ref());
        let link = |to: &str| Some(Press::Link(url(to)));
        assert_eq!(ask("https://other.example/a", None, link("https://other.example/a#top")), Verdict::Open);
        assert_eq!(ask("https://other.example/b", None, link("https://other.example/a")), Verdict::Open);
        // The link leads elsewhere than the window that opens.
        assert_eq!(ask("https://other.example/", None, link("https://films.example/next")), Verdict::Ask);
        assert_eq!(ask("https://films.example/next", None, Some(Press::Elsewhere)), Verdict::Open);
        assert_eq!(ask("https://other.example/", None, Some(Press::Elsewhere)), Verdict::Ask);
        // Signing in with another site.
        assert_eq!(ask("https://accounts.example.org/", None, Some(Press::Button)), Verdict::Open);
        assert_eq!(ask("https://other.example/", None, None), Verdict::Open);
        assert_eq!(ask("https://pop.example/", None, Some(Press::Button)), Verdict::Drop);
        assert_eq!(ask("https://melbet-7.example/", None, None), Verdict::Drop);
        assert_eq!(ask("https://lucky.example/", None, link("https://lucky.example/")), Verdict::Ask);
        // A player of another site.
        assert_eq!(ask("https://video.example.org/full", Some("https://www.example.org/embed"), None), Verdict::Open);
        assert_eq!(ask("https://other.example/", Some("https://www.example.org/embed"), None), Verdict::Ask);
        // Before the lists have arrived.
        assert_eq!(judge(None, &url("https://1xbet.example/"), &page, None, None), Verdict::Drop);
    }
}
