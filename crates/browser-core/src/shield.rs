//! Decides what a page may load, which windows it may open and where it may send someone. The lists come from the web, see `Lists`.

use crate::{Url, film::{Film, is_film_site}, stand::{Instead, is_lure, resources}, stores::Tracking};
use adblock::{Engine, lists::{FilterSet, ParseOptions}, request::Request};
use std::collections::HashSet;

/// Two sets of rules: one for what pages load, and one for where they may lead.
pub struct Shield {
    loads: Engine,
    /// What follows people around without being an advertisement.
    trackers: Engine,
    leads: Engine,
    film: Film,
}

/// What kind of thing was stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Ad,
    Tracker,
}

/// How much was stopped since Dust began to count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Totals {
    pub ads: u64,
    pub trackers: u64,
    /// Windows and visits nobody asked for.
    pub windows: u64,
    /// Pages between a link and where it leads.
    pub between: u64,
    /// In seconds since 1970.
    pub since: u64,
}

/// Rules that the person wrote. They come before those of the lists.
pub struct Own {
    engine: Engine,
    /// Lines that Dust cannot use, by their number from 1.
    pub bad: Vec<usize>,
    pub good: usize,
}

impl Own {
    pub fn read(text: &str) -> Self {
        let (mut rules, mut bad, mut good) = (FilterSet::new(true), Vec::new(), 0);
        for (at, line) in text.lines().map(str::trim).enumerate().filter(|(_, l)| !l.is_empty() && !l.starts_with('!')) {
            if is_useful(line) && !line.contains("+js(") && rules.add_filter(line, ParseOptions::default()).is_ok() { good += 1 } else { bad.push(at + 1) }
        }
        Self { engine: Engine::from_filter_set(rules, true), bad, good }
    }

    /// Whether a rule says that this may load, or that it may not. Nothing when none is about it.
    pub fn says(&self, url: &str, page: &str, kind: &str) -> Option<bool> {
        let found = self.engine.check_network_request_subset(&Request::new(url, page, kind).ok()?, false, true);
        if found.exception.is_some() { Some(true) } else { found.matched.then_some(false) }
    }

    pub fn hiding(&self, page: &str) -> Hiding {
        let found = self.engine.url_cosmetic_resources(page);
        Hiding { css: hide(found.hide_selectors), more: !found.generichide, except: found.exceptions, steps: in_order(found.procedural_actions) }
    }

    pub fn hiding_for(&self, hiding: &Hiding, classes: &[String], ids: &[String]) -> String {
        if hiding.more { hide_names(self.engine.hidden_class_id_selectors(classes, ids, &hiding.except)) } else { String::new() }
    }
}

impl Hiding {
    /// Shows again what a rule of the person's own says must stay.
    pub fn spare(&self, css: String) -> String {
        self.except.iter().fold(css, |css, s| css.replace(&hide([s.clone()]), "").replace(&hide_names([s.clone()]), ""))
    }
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
    /// Rules that are more than a style, as the filter engine writes them down. `steps.js` carries them out.
    pub steps: Vec<String>,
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

impl std::fmt::Debug for Shield {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shield")
    }
}

impl Shield {
    pub fn build(lists: &[String], betting: &str) -> Self {
        Self::build_with(lists, &[], betting)
    }

    /// The second lists are about trackers.
    pub fn build_with(lists: &[String], following: &[String], betting: &str) -> Self {
        let (mut loads, mut leads, mut trackers) = (FilterSet::new(false), FilterSet::new(false), FilterSet::new(false));
        for line in following.iter().flat_map(|l| l.lines()).filter(|l| is_useful(l)) {
            let _ = trackers.add_filter(line, ParseOptions::default());
            if line.starts_with("@@") {
                let _ = loads.add_filter(line, ParseOptions::default());
            }
        }
        for line in lists.iter().flat_map(|l| l.lines()).filter(|l| is_useful(l)) {
            // What one list allows, another must not stop.
            if line.starts_with("@@") {
                let _ = trackers.add_filter(line, ParseOptions::default());
            }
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
        Self { loads: ready(Engine::from_filter_set(loads, true)), trackers: ready(Engine::from_filter_set(trackers, true)), leads: Engine::from_filter_set(leads, true), film: Film::read(lists) }
    }

    /// Ready to use again without reading the lists, which takes much longer.
    pub fn to_bytes(&self) -> Vec<u8> {
        let (film, loads, trackers, leads) = (serde_json::to_vec(&self.film).unwrap_or_default(), self.loads.serialize(), self.trackers.serialize(), self.leads.serialize());
        [&(film.len() as u64).to_le_bytes()[..], &film, &(loads.len() as u64).to_le_bytes(), &loads, &(trackers.len() as u64).to_le_bytes(), &trackers, &leads].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let part = |bytes: &'_ [u8]| -> Option<(Vec<u8>, usize)> {
            let (size, rest) = bytes.split_first_chunk::<8>()?;
            let size = usize::try_from(u64::from_le_bytes(*size)).ok()?;
            Some((rest.get(..size)?.to_vec(), size + 8))
        };
        let (film, used) = part(bytes)?;
        let (first, more) = part(&bytes[used..])?;
        let (follow, last) = part(&bytes[used + more..])?;
        let second = &bytes[used + more + last..];
        let read = |bytes: &[u8]| {
            let mut engine = Engine::default();
            engine.deserialize(bytes).ok()?;
            Some(engine)
        };
        Some(Self { loads: ready(read(&first)?), trackers: ready(read(&follow)?), leads: read(second)?, film: serde_json::from_slice(&film).ok()? })
    }

    pub fn film(&self) -> &Film {
        &self.film
    }

    /// Whether this part of a page is an advertisement or follows people around. `kind` is the word that filter lists use for it.
    pub fn blocks(&self, url: &str, page: &str, kind: &str) -> bool {
        Request::new(url, page, kind).is_ok_and(|r| self.loads.check_network_request(&r).matched)
    }

    /// What this part of a page is, if it should not load, and what the page gets in its place. Without anything it is refused.
    pub fn stops(&self, url: &str, page: &str, kind: &str, ads: bool, trackers: Tracking) -> Option<(What, Option<Instead>)> {
        let request = Request::new(url, page, kind).ok()?;
        let ad = self.loads.check_network_request(&request);
        let asked = match trackers {
            Tracking::Off => false,
            Tracking::Basic => request.is_third_party,
            Tracking::Balanced | Tracking::Strict => true,
        };
        // The lists let some trackers through where a site needs them. Only the strictest level doesn't.
        let follows = asked.then(|| self.trackers.check_network_request(&request)).filter(|f| f.matched || trackers == Tracking::Strict && f.filter.is_some());
        let named = |found: Option<String>| found.and_then(|data| Instead::read(&data));
        if ads && ad.matched {
            let said = named(ad.redirect).or_else(|| named(follows.and_then(|f| f.redirect)));
            if said.is_none() && kind == "script" && is_lure(url, !request.is_third_party) {
                return None;
            }
            return Some((What::Ad, said.or_else(|| Instead::usual(url, kind)).map(|i| i.filled(kind))));
        }
        // Pages get along without these. Something empty in their place would only confuse the ones that use them, except for pictures: they only ask whether one came.
        follows.map(|f| (What::Tracker, named(f.redirect).or_else(|| Instead::usual(url, kind).filter(|_| kind == "image"))))
    }

    /// Whether this is a page that nobody goes to on purpose from there: an advertiser or a betting site.
    pub fn leads_astray(&self, url: &Url, from: &Url) -> bool {
        if !apart(url, from) {
            return false;
        }
        let listed = Request::new(url.as_str(), from.as_str(), "document").is_ok_and(|r| self.leads.check_network_request(&r).matched);
        listed || is_betting(url) || self.blocks(url.as_str(), from.as_str(), "subdocument")
    }

    /// What the lists' rules for this very site do inside its pages, as calls of `act`. The film sites have a script of their own.
    pub fn page_rules(&self, page: &Url, ads: bool, trackers: bool) -> String {
        if page.host_str().is_none_or(is_film_site) {
            return String::new();
        }
        let of = |engine: &Engine| engine.url_cosmetic_resources(page.as_str()).injected_script;
        let (ads, follow) = (if ads { of(&self.loads) } else { String::new() }, if trackers { of(&self.trackers) } else { String::new() });
        [ads, follow].iter().filter(|s| !s.is_empty()).map(|s| format!("(() => {{\n{s}}})();\n")).collect()
    }

    pub fn hiding(&self, page: &str) -> Hiding {
        let found = self.loads.url_cosmetic_resources(page);
        Hiding { css: hide(found.hide_selectors), more: !found.generichide, except: found.exceptions, steps: in_order(found.procedural_actions) }
    }

    /// Rules for names that this page really uses. There are far too many for a page to get them all.
    pub fn hiding_for(&self, hiding: &Hiding, classes: &[String], ids: &[String]) -> String {
        if hiding.more { hide_names(self.loads.hidden_class_id_selectors(classes, ids, &hiding.except)) } else { String::new() }
    }
}

/// Always the same order, so that a page looks the same each time.
fn in_order(steps: HashSet<String>) -> Vec<String> {
    let mut steps: Vec<String> = steps.into_iter().collect();
    steps.sort_unstable();
    steps
}

/// One rule for each, since a browser drops a whole rule when it does not know a part of it.
fn hide(selectors: impl IntoIterator<Item = String>) -> String {
    selectors.into_iter().filter(|s| !s.contains(['{', '}'])).map(|s| format!("{s}{{display:none!important}}")).collect()
}

/// Names that nearly nobody but a page on the lookout for blockers gives to anything.
const BAIT: [&str; 14] = [".adsbox", ".pub_300x250", ".pub_300x250m", ".pub_728x90", ".text-ad", ".textAd", ".text_ad", ".text_ads", ".text-ads", ".text-ad-links", ".ad-text", ".adSense", ".adBlock", ".ad-placement"];

/// The same for names that a page uses anywhere. Pages put something with such a name where nobody sees it, and look whether it goes away. That stays.
fn hide_names(selectors: impl IntoIterator<Item = String>) -> String {
    let plain = |s: &str| s.starts_with(['.', '#']) && s[1..].chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
    hide(selectors.into_iter().filter(|s| !BAIT.contains(&s.as_str())).map(|s| if plain(&s) { s + r#":not([style*="left:-"],[style*="left: -"],[style*="top:-"],[style*="top: -"],[style*="height:1px"],[style*="height: 1px"])"# } else { s }))
}

fn ready(mut engine: Engine) -> Engine {
    engine.use_resources(resources());
    engine
}

/// Leaves out what Dust has nothing for.
fn is_useful(line: &str) -> bool {
    !line.is_empty() && !line.starts_with(['!', '[']) && ![":matches-media(", ":matches-prop(", ":-abp-properties(", ":others(", ":watch-attr("].iter().any(|word| line.contains(word))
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

/// Pages that only stand between a link and where it leads. The place is written in their own address, so nothing is guessed.
const BETWEEN: [(&str, &str, &str); 14] = [
    ("google.", "/url", "q url"), ("facebook.com", "/l.php", "u"), ("instagram.com", "/", "u"), ("youtube.com", "/redirect", "q"), ("steamcommunity.com", "/linkfilter", "u url"), ("vk.com", "/away.php", "to"),
    ("t.umblr.com", "/redirect", "z"), ("tumblr.com", "/redirect", "z"), ("linkedin.com", "/redir/redirect", "url"), ("disq.us", "/url", "url"), ("slack-redir.net", "/link", "url"), ("reddit.com", "/", "url"),
    ("duckduckgo.com", "/l/", "uddg"), ("bing.com", "/alink/link", "url"),
];

/// Where a page between two others leads, if this is one.
pub fn beyond(url: &Url) -> Option<Url> {
    let host = url.host_str()?;
    let (_, _, names) = BETWEEN.iter().find(|(site, path, _)| {
        let named = match *site {
            "google." => host.strip_prefix("www.").unwrap_or(host).starts_with("google."),
            // Only their hosts for links that lead away.
            "instagram.com" => host == "l.instagram.com",
            "reddit.com" => host == "out.reddit.com",
            site => host == site || host.strip_suffix(site).is_some_and(|rest| rest.ends_with('.')),
        };
        named && (*path == "/" || url.path().trim_end_matches('/') == path.trim_end_matches('/'))
    }).copied().or((cfg!(debug_assertions) && host == "between.test").then_some(("", "", "to")))?;
    let to = names.split(' ').find_map(|name| url.query_pairs().find(|(n, _)| n == name)).and_then(|(_, to)| Url::parse(&to).ok())?;
    (matches!(to.scheme(), "http" | "https") && apart(&to, url)).then_some(to)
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
    fn trackers_are_told_apart_and_can_be_let_through() {
        let s = Shield::build_with(&["||ads.example^\n@@||good.example^".into()], &["||follow.example^\n||good.example^".into()], "");
        for s in [&s, &Shield::from_bytes(&s.to_bytes()).unwrap()] {
            let stops = |host: &str, on| s.stops(&format!("https://{host}/a.js"), "https://news.example/", "script", true, if on { Tracking::Balanced } else { Tracking::Off }).map(|(what, _)| what);
            assert_eq!([stops("ads.example", false), stops("follow.example", true), stops("follow.example", false), stops("good.example", true)], [Some(What::Ad), Some(What::Tracker), None, None]);
            // Whoever looks whether an advertisement arrives gets something, and what only follows people is refused.
            assert_eq!(s.stops("https://ads.example/a.js", "https://news.example/", "script", true, Tracking::Balanced).unwrap().1.unwrap().kind, "application/javascript");
            assert_eq!(s.stops("https://follow.example/a.js", "https://news.example/", "script", true, Tracking::Balanced).unwrap().1, None);
        }
    }

    #[test]
    fn every_level_against_trackers_holds_back_more_than_the_one_before() {
        let s = Shield::build_with(&["||ads.example^".into()], &["||follow.example^\n||needed.example^\n@@||needed.example^$domain=news.example".into()], "");
        let held = |level, ads| ["https://follow.example/a.js", "https://follow.example/own.js", "https://needed.example/a.js", "https://ads.example/a.js", "https://plain.example/a.js"].iter().enumerate()
            .map(|(i, url)| s.stops(url, if i == 1 { "https://follow.example/" } else { "https://news.example/" }, "script", ads, level).is_some()).collect::<Vec<_>>();
        assert_eq!(held(Tracking::Off, true), [false, false, false, true, false]);
        assert_eq!(held(Tracking::Basic, true), [true, false, false, true, false]);
        assert_eq!(held(Tracking::Balanced, true), [true, true, false, true, false]);
        assert_eq!(held(Tracking::Strict, true), [true, true, true, true, false]);
        assert_eq!(held(Tracking::Balanced, false), [true, true, false, false, false], "without the ad blocker");
    }

    #[test]
    fn own_rules_say_yes_and_no() {
        let own = Own::read("! mine\n||mine.example^\n@@||ads.example/fine^\nnews.example##.box\nnews.example#@#.banner\nnews.example##+js(x)\n");
        let says = |url| own.says(url, "https://news.example/", "script");
        assert_eq!([says("https://mine.example/a.js"), says("https://ads.example/fine/"), says("https://other.example/")], [Some(false), Some(true), None]);
        assert_eq!((own.good, own.bad.as_slice()), (4, &[6][..]));
        let (mine, lists) = (own.hiding("https://news.example/"), shield());
        assert!(mine.css.contains(".box"));
        let names = lists.hiding_for(&lists.hiding("https://news.example/"), &["banner".into()], &[]);
        assert_eq!((names.contains(".banner"), mine.spare(names).contains(".banner")), (true, false));
    }

    #[test]
    fn rules_for_one_site_call_only_what_dust_knows() {
        let s = Shield::build(&["news.example,films.*##+js(set, ads.on, false)\nnews.example##+js(nostif, \"adblock\", 500)\nnews.example##+js(trusted-anything, x)\nfilms.*#@#+js(set, ads.on, false)\nwww.youtube.com##+js(set, a, 1)\n||ima.example^$script,redirect=google-ima.js\n||probe.example^$redirect-rule=noopjs".into()], "");
        for s in [&s, &Shield::from_bytes(&s.to_bytes()).unwrap()] {
            let rules = |page: &str| s.page_rules(&url(page), true, true);
            let news = rules("https://www.news.example/a");
            assert!(news.contains(r#"dust_set("ads.on", "false")"#) && news.contains("dust_nostif(") && !news.contains("trusted"), "{news}");
            assert_eq!([rules("https://films.example/"), rules("https://other.example/"), rules("https://www.youtube.com/")], ["", "", ""]);
            let got = |url: &str| s.stops(url, "https://news.example/", "script", true, Tracking::Balanced).map(|(_, instead)| String::from_utf8(instead.unwrap().bytes).unwrap());
            assert!(got("https://ima.example/sdk.js").unwrap().contains("AdsLoader"));
            // Only says what to give if another rule stops it.
            assert_eq!(got("https://probe.example/a.js"), None);
        }
    }

    #[test]
    fn a_rule_that_empties_a_value_arrives_whole() {
        let s = Shield::build(&["news.example##+js(trusted-replace-argument, Element.prototype.setAttribute, 1, , condition, '/error-report|&&window,|void 0\\]/')".into()], "");
        let rules = s.page_rules(&Url::parse("https://news.example/").unwrap(), true, false);
        assert!(rules.contains(r#""Element.prototype.setAttribute", "1", "", "condition", "/error-report|&&window,|void 0\\]/""#), "{rules}");
    }

    #[test]
    fn a_file_that_only_leaves_a_mark_runs_but_an_advertiser_never_does() {
        let s = Shield::build(&["/ads.js\n/google-adsense.js\n||ads.example^\n||pics.example^".into()], "");
        let stops = |url: &str, kind: &str| s.stops(url, "https://news.example/", kind, true, Tracking::Off);
        assert!(stops("https://news.example/js/ads.js?v=2", "script").is_none());
        assert!(stops("https://cdn.example.org/google-adsense.js", "script").is_none());
        assert!(stops("https://ads.example/ads.js", "script").is_some(), "another site's");
        let size = |url: &str| { let b = stops(url, "image").unwrap().1.unwrap().bytes; (b[6], b[8]) };
        assert_eq!([size("https://pics.example/logo.png?x=1"), size("https://pics.example/pixel.gif"), size("https://pics.example/count")], [(16, 16), (1, 1), (1, 1)]);
        assert!(Instead::usual("https://ads.example/adsbygoogle.js", "script").unwrap().filled("xmlhttprequest").bytes.len() > 50_000);
    }

    #[test]
    fn longer_rules_reach_the_page_they_are_for() {
        let s = Shield::build(&["news.example##.box:has-text(/adblock/i):upward(2)\nnews.example##body:style(overflow: auto !important)\nnews.example##.wall:remove()\n##.any:has-text(x)\nnews.example##.y:others()".into()], "");
        for s in [&s, &Shield::from_bytes(&s.to_bytes()).unwrap()] {
            let steps = s.hiding("https://news.example/a").steps;
            assert_eq!(steps.len(), 3, "{steps:?}");
            assert!(steps.iter().any(|s| s.contains(r#"{"type":"has-text","arg":"/adblock/i"},{"type":"upward","arg":"2"}"#)), "{steps:?}");
            assert!(steps.iter().any(|s| s.contains(r#""action":{"type":"remove"}"#)), "{steps:?}");
            assert!(s.hiding("https://other.example/").steps.is_empty());
        }
        assert_eq!(Own::read("news.example##.box:has-text(buy)").hiding("https://news.example/").steps.len(), 1);
    }

    #[test]
    fn something_put_out_of_sight_to_find_blockers_stays() {
        let css = hide_names([".adsbox".into(), ".banner".into(), "#top > .ad".into()]);
        assert!(!css.contains(".adsbox") && css.contains(".banner:not(") && css.contains("#top > .ad{"), "{css}");
    }

    #[test]
    fn a_page_between_two_others_is_known_by_its_address() {
        let to = |u: &str| beyond(&url(u)).map(|u| u.to_string());
        assert_eq!(to("https://www.google.com/url?sa=t&q=https%3A%2F%2Fa.example%2Fb%3Fc%3D1").as_deref(), Some("https://a.example/b?c=1"));
        assert_eq!(to("https://l.facebook.com/l.php?u=https%3A%2F%2Fa.example%2F&h=x").as_deref(), Some("https://a.example/"));
        for other in ["https://www.google.com/search?q=https://a.example/", "https://google.evil.example/x?q=https://a.example/", "https://www.google.com/url?q=javascript:alert(1)", "https://www.facebook.com/l.php?u=https://www.facebook.com/a", "https://www.instagram.com/?u=https://a.example/", "https://a.example/url?q=https://b.example/"] {
            assert_eq!(to(other), None, "{other}");
        }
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
