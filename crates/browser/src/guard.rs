//! Stands between a page and what it loads, opens and leads to. Also hears what Dust's own small script inside pages has to say.

use crate::{engine::text, events::*};
use browser_core::{Url, film::Film, mended::{Broken, Ease}, stores::Tracking, stand::{ACT, Instead, STEPS, VEIL, WALL, WALL_INSIDE}, trick, shield::{self, Own, Press, Shield, Totals, Verdict, What, same_page}};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::json;
use std::{cell::RefCell, collections::{BTreeMap, HashMap, HashSet}, sync::Arc, time::{Duration, Instant}};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{HSTRING, Interface, Result, w};

/// Pages may open windows for as long as this after a click.
const RECENT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Watched {
    /// An address that the person or Dust asked for.
    asked: Option<Url>,
    /// The number of the visit that leads there, with all its redirects.
    trusted: Option<u64>,
    /// Between leaving one page and the start of the next.
    moving: bool,
    press: Option<(Instant, Press)>,
    /// The page that opened this tab, while the tab is still empty.
    born: Option<Born>,
    stopped: usize,
    /// How many of those were advertisements.
    ads: usize,
    /// The page asks people to open the Run box of Windows.
    lures: bool,
    /// A command that the page wanted in the clipboard.
    trap: Option<String>,
    /// The number that the engine gave to the script for films, and how often it was changed.
    film: (Option<String>, u32),
    /// The script for players, with the rules for the sites that are part of this page.
    dress: Added,
    /// The page that these are for, and the rules of each site in it.
    dressed: Option<Url>,
    sites: BTreeMap<String, String>,
}

/// A script that pages of a tab get from the start.
#[derive(Default)]
struct Added {
    text: String,
    number: Option<String>,
    turn: u32,
    /// Whether the engine has ever had one of this tab. The first one comes too late for a visit that has begun already.
    known: bool,
    /// Where the tab goes as soon as it has.
    next: Option<Url>,
}

pub struct Born {
    pub page: Url,
    pub frame: Option<Url>,
    pub press: Option<Press>,
}

#[derive(Default)]
struct Guard {
    on: bool,
    /// Sites on which everything may load.
    free: HashSet<String>,
    shield: Option<Arc<Shield>>,
    own: Option<Own>,
    level: u32,
    tracking: Tracking,
    skips: bool,
    /// Sites that did not work in the usual way.
    eased: HashMap<String, Ease>,
    /// Formats that YouTube does not hear of.
    unheard: Vec<String>,
    totals: Totals,
    tabs: HashMap<TabId, Watched>,
}

thread_local! {
    static GUARD: RefCell<Guard> = RefCell::default();
}

pub fn name(url: &Url) -> Option<&str> {
    url.host_str().map(|h| h.strip_prefix("www.").unwrap_or(h))
}

impl Guard {
    /// On the highest level nobody is asked about a window that was not pressed for.
    fn strict(&self, verdict: Verdict, press: Option<&Press>, url: &Url) -> Verdict {
        let pressed = matches!(press, Some(Press::Link(link)) if same_page(link, url));
        if self.level > 1 && verdict == Verdict::Ask && !pressed { Verdict::Drop } else { verdict }
    }

    fn works_on(&self, page: &Url) -> bool {
        self.on && self.keeps_from(page)
    }

    fn ease(&self, page: &Url) -> Ease {
        name(page).and_then(|n| self.eased.get(n)).copied().filter(|e| *e != Ease::Hopeless).unwrap_or_default()
    }

    fn keeps_from(&self, page: &Url) -> bool {
        name(page).is_some_and(|n| !self.free.contains(n))
    }

    fn holds_trackers(&self, page: &Url) -> bool {
        self.tracking != Tracking::Off && self.keeps_from(page)
    }
}

pub fn set(on: bool, level: u32, tracking: Tracking, skips: bool, free: impl IntoIterator<Item = String>) {
    GUARD.with_borrow_mut(|g| (g.on, g.level, g.tracking, g.skips, g.free) = (on, level, tracking, skips, free.into_iter().collect()));
}

pub fn set_eased(sites: HashMap<String, Ease>) {
    GUARD.with_borrow_mut(|g| g.eased = sites);
}

/// Keeps formats from YouTube that the graphics card would leave to the processor.
pub fn set_unheard(films: Vec<String>) {
    GUARD.with_borrow_mut(|g| g.unheard = films);
}

/// Uses the person's own rules. Gives back how many there are, and the lines that say nothing Dust knows.
pub fn set_own(rules: &str) -> (usize, Vec<usize>) {
    let own = Own::read(rules);
    let found = (own.good, own.bad.clone());
    GUARD.with_borrow_mut(|g| g.own = (own.good > 0).then_some(own));
    found
}

pub fn totals() -> Totals {
    GUARD.with_borrow(|g| g.totals)
}

pub fn count_from(totals: Totals) {
    GUARD.with_borrow_mut(|g| g.totals = totals);
}

/// The place that a page between two others leads to, if Dust should go there at once.
pub fn past(url: &Url, page: Option<&Url>) -> Option<Url> {
    GUARD.with_borrow_mut(|g| {
        if !g.skips || !g.works_on(page.unwrap_or(url)) {
            return None;
        }
        let to = shield::beyond(url)?;
        g.totals.between += 1;
        Some(to)
    })
}

pub fn arm(shield: Arc<Shield>) {
    GUARD.with_borrow_mut(|g| g.shield = Some(shield));
}

/// The person wants this page, so it opens whatever the lists say.
pub fn asked(tab: TabId, url: &Url) {
    GUARD.with_borrow_mut(|g| g.tabs.entry(tab).or_default().asked = Some(url.clone()));
}

/// Whether exactly this was asked for by the person. Some addresses open for nobody else.
pub fn was_asked(tab: TabId, url: &Url) -> bool {
    GUARD.with_borrow(|g| g.tabs.get(&tab).is_some_and(|w| w.asked.as_ref() == Some(url)))
}

pub fn born(tab: TabId, from: Born) {
    GUARD.with_borrow_mut(|g| g.tabs.entry(tab).or_default().born = Some(from));
}

pub fn forget(tab: TabId) {
    GUARD.with_borrow_mut(|g| g.tabs.remove(&tab));
}

/// How much was stopped on the page that is showing.
pub fn stopped(tab: TabId) -> usize {
    GUARD.with_borrow(|g| g.tabs.get(&tab).map_or(0, |w| w.stopped))
}

pub fn works_on(page: &Url) -> bool {
    GUARD.with_borrow(|g| g.works_on(page) || g.holds_trackers(page))
}

pub fn arrived(tab: TabId, page: &str) {
    GUARD.with_borrow_mut(|g| {
        let w = g.tabs.entry(tab).or_default();
        (w.moving, w.stopped, w.ads) = (false, 0, 0);
        // An empty page is only the start of a window that is still on its way.
        if !page.is_empty() && !page.starts_with("about:") {
            (w.born, w.asked, w.trap, w.lures) = (None, None, None, false);
        }
    });
}

pub fn press(tab: TabId) -> Option<Press> {
    GUARD.with_borrow(|g| g.tabs.get(&tab)?.press.as_ref().filter(|(at, _)| at.elapsed() < RECENT).map(|(_, p)| p.clone()))
}

/// What becomes of a window that a page asks for.
pub fn window(tab: TabId, target: &Url, page: &Url, frame: Option<&Url>) -> Verdict {
    let press = press(tab);
    GUARD.with_borrow_mut(|g| {
        if !g.works_on(page) || !matches!(target.scheme(), "http" | "https") {
            return Verdict::Open;
        }
        let verdict = shield::judge(g.shield.as_deref(), target, page, frame, press.as_ref());
        let verdict = g.strict(verdict, press.as_ref(), target);
        if verdict != Verdict::Open {
            g.tabs.entry(tab).or_default().stopped += 1;
            g.totals.windows += 1;
        }
        verdict
    })
}

/// What becomes of a visit that is just starting in this tab.
pub fn visit(tab: TabId, id: u64, url: &Url, page: Option<&Url>, again: bool, redirected: bool) -> Verdict {
    let press = press(tab);
    GUARD.with_borrow_mut(|g| {
        let on = |page: &Url| g.works_on(page);
        let working = g.tabs.get(&tab).and_then(|w| w.born.as_ref()).map(|b| &b.page).or(page).is_some_and(on);
        let w = g.tabs.entry(tab).or_default();
        w.moving = true;
        if !redirected {
            w.trusted = (again || w.asked.as_ref().is_some_and(|a| same_page(a, url))).then_some(id);
        }
        if !working || w.trusted == Some(id) || !matches!(url.scheme(), "http" | "https") {
            return Verdict::Open;
        }
        let verdict = match (&w.born, page) {
            (Some(b), _) => shield::judge(g.shield.as_deref(), url, &b.page, b.frame.as_ref(), b.press.as_ref()),
            (None, Some(page)) if g.shield.as_ref().map_or_else(|| shield::is_betting(url) && shield::apart(url, page), |s| s.leads_astray(url, page)) => {
                if matches!(&press, Some(Press::Link(link)) if same_page(link, url)) { Verdict::Ask } else { Verdict::Drop }
            }
            _ => Verdict::Open,
        };
        if verdict != Verdict::Open {
            (w.moving, w.stopped) = (false, w.stopped + 1);
            g.totals.windows += 1;
        }
        g.strict(verdict, press.as_ref(), url)
    })
}

/// The word that filter lists have for each kind of request. Styles and fonts are hardly ever advertisements, so they never wait for an answer.
const KINDS: [(COREWEBVIEW2_WEB_RESOURCE_CONTEXT, &str); 8] = [
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, "subdocument"),
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT, "script"),
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE, "image"),
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, "media"),
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST, "xmlhttprequest"),
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, "xmlhttprequest"),
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET, "websocket"),
    (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, "ping"),
];

/// Asks the engine to tell about requests, or not to: every one of them costs a moment.
pub fn watch_requests(core: &ICoreWebView2, on: bool) {
    for (kind, _) in KINDS {
        unsafe {
            let _ = core.RemoveWebResourceRequestedFilter(w!("*"), kind);
            if on || kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && asks_privacy() {
                let _ = core.AddWebResourceRequestedFilter(w!("*"), kind);
            }
        }
    }
    let _ = watch_frames(core, "");
}

/// Frames of other sites run by themselves, and the engine says nothing about what they load. So each gets a line of its own.
/// Workers too: the engine holds them as well, whether they are asked for or not, and only who has their line can let them go.
fn watch_frames(core: &ICoreWebView2, line: &str) -> Result<()> {
    call_on(core, line, w!("Target.setAutoAttach"), json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true, "filter": [{ "type": "iframe" }, { "type": "worker" }] }))
}

/// The same words as in `KINDS`, by the names that such a line has for them. It does not know web sockets.
const FRAME_KINDS: [(&str, &str); 6] = [("Script", "script"), ("Image", "image"), ("Media", "media"), ("XHR", "xmlhttprequest"), ("Fetch", "xmlhttprequest"), ("Ping", "ping")];

/// A frame of another site, or a worker, has begun. It waits until its requests are watched.
fn frame_began(core: &ICoreWebView2, tab: TabId, about: &serde_json::Value) -> Result<()> {
    let Some(line) = about["sessionId"].as_str() else { return Ok(()) };
    let _ = introduce(core, line);
    if about["targetInfo"]["type"] == "iframe" && GUARD.with_borrow(|g| g.tabs.get(&tab).and_then(|w| w.dressed.as_ref()).is_none_or(|page| g.works_on(page) || g.holds_trackers(page))) {
        let patterns: Vec<_> = FRAME_KINDS.iter().map(|(kind, _)| json!({ "urlPattern": "*", "resourceType": kind })).collect();
        let _ = call_on(core, line, w!("Fetch.enable"), json!({ "patterns": patterns }));
    }
    let _ = watch_frames(core, line);
    call_on(core, line, w!("Runtime.runIfWaitingForDebugger"), json!({}))
}

pub fn origin(page: &str) -> Option<String> {
    Url::parse(page).ok().map(|u| u.origin()).filter(|o| o.is_tuple()).map(|o| o.ascii_serialization())
}

/// What comes with something that stands in for what was stopped. Any page may read it, as there is nothing in it.
pub fn answer_headers(instead: &Instead, origin: Option<&str>) -> Vec<(&'static str, String)> {
    let mut all = vec![("Content-Type", instead.kind.clone()), ("Cache-Control", "no-store".into()), ("Cross-Origin-Resource-Policy", "cross-origin".into()), ("Access-Control-Allow-Origin", origin.unwrap_or("*").to_owned())];
    if origin.is_some() {
        all.push(("Access-Control-Allow-Credentials", "true".into()));
    }
    all
}

fn frame_asks(core: &ICoreWebView2, tab: TabId, line: &str, about: &serde_json::Value) -> Result<()> {
    let (Some(id), Some(url)) = (about["requestId"].as_str(), about["request"]["url"].as_str()) else { return Ok(()) };
    let word = FRAME_KINDS.iter().find(|(kind, _)| about["resourceType"] == *kind).map(|(_, word)| *word);
    let page = text(|v| unsafe { core.Source(v) });
    // Whose request it is decides whether something is foreign: a player may load its own parts.
    let from = about["request"]["headers"]["Referer"].as_str().unwrap_or(&page);
    if let Some(instead) = word.and_then(|word| stops_part(tab, url, from, &page, word)) {
        if let Some(instead) = instead {
            let origin = about["request"]["headers"]["Origin"].as_str().map(str::to_owned).or_else(|| origin(from));
            let headers: Vec<_> = answer_headers(&instead, origin.as_deref()).into_iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
            return call_on(core, line, w!("Fetch.fulfillRequest"), json!({ "requestId": id, "responseCode": 200, "responseHeaders": headers, "body": STANDARD.encode(&instead.bytes) }));
        }
        return call_on(core, line, w!("Fetch.failRequest"), json!({ "requestId": id, "errorReason": "BlockedByClient" }));
    }
    call_on(core, line, w!("Fetch.continueRequest"), json!({ "requestId": id }))
}

/// Gives a tab the scripts that stay from page to page: the wish for privacy, and what keeps advertisements out of YouTube. It counts from the next page on.
pub fn watch_films(core: &ICoreWebView2, tab: TabId) {
    let (script, old, turn) = GUARD.with_borrow_mut(|g| {
        let on = Url::parse("https://www.youtube.com/").is_ok_and(|u| g.works_on(&u));
        let film = g.shield.as_ref().map_or_else(Film::default, |s| s.film().clone());
        let w = g.tabs.entry(tab).or_default();
        w.film.1 += 1;
        let mut hosts = vec!["youtube.com", "youtube-nocookie.com", "youtubekids.com"];
        if crate::window::in_background() {
            hosts.push("localhost");
        }
        let rules = json!({ "hosts": hosts, "cut": film.cut, "own": film.own }).to_string();
        // It stands with those that stay from page to page. One that is made anew for a visit can come too late for it.
        let mut script = if asks_privacy() { PRIVACY.to_owned() } else { String::new() };
        if !g.unheard.is_empty() {
            script += &include_str!("../ui/light.js").replace("/*HOSTS*/", &json!(hosts).to_string()).replace("/*UNHEARD*/", &json!(g.unheard).to_string());
        }
        if on {
            script += &include_str!("../ui/film.js").replace("/*RULES*/", &rules);
        }
        ((!script.is_empty()).then_some(script), w.film.0.take(), w.film.1)
    });
    unsafe {
        if let Some(old) = old {
            let _ = core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
        }
        let Some(script) = script else { return };
        let own = core.clone();
        let _ = core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, number| {
            // Changed again before the engine answered.
            let late = GUARD.with_borrow_mut(|g| match g.tabs.get_mut(&tab) {
                Some(w) if w.film.1 == turn => { w.film.0 = Some(number.clone()); false }
                _ => true,
            });
            if late {
                let _ = own.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(number));
            }
            Ok(())
        })));
    }
}

/// More sites than this in one page get no rules of their own.
const MOST_SITES: usize = 60;

/// A visit begins, in the tab itself or in a part of its page. The scripts for that site must be there before it is.
pub fn dress(core: &ICoreWebView2, tab: TabId, url: &Url, part: bool) {
    if !matches!(url.scheme(), "http" | "https") {
        return;
    }
    let text = GUARD.with_borrow_mut(|g| {
        let page = if part { g.tabs.get(&tab).and_then(|w| w.dressed.clone()) } else { Some(url.clone()) };
        let on = page.as_ref().is_some_and(|p| g.works_on(p));
        let follow = page.as_ref().is_some_and(|p| g.holds_trackers(p));
        let own = g.shield.as_ref().filter(|_| page.as_ref().is_some_and(|p| g.ease(p) == Ease::Usual)).map(|s| s.page_rules(url, on, follow)).unwrap_or_default();
        let w = g.tabs.entry(tab).or_default();
        if !part {
            w.sites.clear();
            w.dressed = page;
        }
        if let Some(host) = url.host_str().filter(|_| !own.is_empty() && w.sites.len() < MOST_SITES) {
            w.sites.insert(host.to_owned(), own);
        }
        let each: String = w.sites.iter().map(|(host, own)| format!("{}: () => {{\n{own}}},\n", json!(host))).collect();
        let veil = if on { [VEIL, WALL, WALL_INSIDE].concat() } else { String::new() };
        match (on, each.is_empty()) {
            (false, true) => String::new(),
            (true, true) => everywhere(),
            (_, false) => format!("(() => {{\n{veil}const go = {{\n{each}}}[location.hostname];\nif (!go) return;\n{ACT}\ngo();\n}})();"),
        }
    });
    add(core, tab, text);
}

/// How Dust names itself to websites, once that is known, or else the visits that wait for it.
enum Name {
    Asked(Vec<(ICoreWebView2, TabId, Url)>),
    /// Nothing, if the engine did not say.
    Known(Option<String>),
}

thread_local! {
    static NAME: RefCell<Name> = const { RefCell::new(Name::Asked(Vec::new())) };
}

/// The engine calls itself a part inside another program, and some sites refuse those. Dust is a whole browser,
/// so that word is left out, and all the rest stays as the engine has it.
const ASK_NAME: &str = r#"navigator.userAgentData.getHighEntropyValues(["architecture","bitness","formFactors","fullVersionList","model","platformVersion","uaFullVersion","wow64"]).then(h => {
    const own = list => list.filter(b => !/webview/i.test(b.brand));
    const { uaFullVersion, ...rest } = h;
    return JSON.stringify({ userAgent: navigator.userAgent, userAgentMetadata: { ...rest, fullVersion: uaFullVersion, brands: own(h.brands), fullVersionList: own(h.fullVersionList) } });
})"#;

/// Asks one of Dust's own pages for the name, the first time that there is one.
pub fn learn_name(own_page: &ICoreWebView2) {
    if NAME.with_borrow(|n| matches!(n, Name::Known(_))) {
        return;
    }
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, answer| {
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap_or_default();
        named(answer["result"]["value"].as_str().map(str::to_owned));
        Ok(())
    }));
    let with = json!({ "expression": ASK_NAME, "awaitPromise": true, "returnByValue": true }).to_string();
    if unsafe { own_page.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &HSTRING::from(with), &done) }.is_err() {
        named(None);
    }
}

fn named(name: Option<String>) {
    let Name::Asked(waiting) = NAME.replace(Name::Known(name)) else { return };
    for (core, tab, url) in waiting {
        let _ = introduce(&core, "");
        // Only the newest address of a tab that is still there.
        if GUARD.with_borrow(|g| g.tabs.get(&tab).is_some_and(|w| w.asked.as_ref() == Some(&url))) {
            open(&core, tab, &url);
        }
    }
}

/// Gives a tab, or a frame with a line of its own, the name that it has for websites.
pub fn introduce(core: &ICoreWebView2, line: &str) -> Result<()> {
    let Some(name) = NAME.with_borrow(|n| if let Name::Known(name) = n { name.clone() } else { None }) else { return Ok(()) };
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.cast::<ICoreWebView2_11>()?.CallDevToolsProtocolMethodForSession(&HSTRING::from(line), w!("Emulation.setUserAgentOverride"), &HSTRING::from(name), &done) }
}

/// Opens a page. The first one of a tab waits until its scripts are there, and the first of all until Dust knows its name.
pub fn open(core: &ICoreWebView2, tab: TabId, url: &Url) {
    let early = NAME.with_borrow_mut(|n| match n {
        Name::Asked(waiting) => { waiting.push((core.clone(), tab, url.clone())); true }
        Name::Known(_) => false,
    });
    if early {
        return;
    }
    dress(core, tab, url, false);
    let waits = GUARD.with_borrow_mut(|g| {
        let a = &mut g.tabs.entry(tab).or_default().dress;
        let waits = !a.known && !a.text.is_empty() && matches!(url.scheme(), "http" | "https");
        a.next = waits.then(|| url.clone());
        waits
    });
    if !waits {
        let _ = unsafe { core.Navigate(&HSTRING::from(url.as_str())) };
    }
}

/// What every site gets, for a window that a page opens: nobody knows yet where it goes, and then it is too late.
pub fn dress_early(core: &ICoreWebView2, tab: TabId) {
    if GUARD.with_borrow(|g| g.on) {
        add(core, tab, everywhere());
    }
}

fn everywhere() -> String {
    format!("(() => {{\n{VEIL}{WALL}{WALL_INSIDE}}})();")
}

/// Gives a tab a script in place of the one that it had there.
fn add(core: &ICoreWebView2, tab: TabId, text: String) {
    let Some((old, turn)) = GUARD.with_borrow_mut(|g| {
        let a = &mut g.tabs.entry(tab).or_default().dress;
        (a.text != text).then(|| {
            a.text.clone_from(&text);
            a.turn += 1;
            (a.number.take(), a.turn)
        })
    }) else { return };
    unsafe {
        if let Some(old) = old {
            let _ = core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
        }
        if text.is_empty() {
            return;
        }
        let own = core.clone();
        let asked = core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(text), &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, number| {
            let (late, next) = GUARD.with_borrow_mut(|g| match g.tabs.get_mut(&tab).map(|w| &mut w.dress) {
                Some(a) if a.turn == turn => { a.number = Some(number.clone()); a.known = true; (false, a.next.take()) }
                _ => (true, None),
            });
            if late {
                let _ = own.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(number));
            }
            if let Some(next) = next {
                let _ = own.Navigate(&HSTRING::from(next.as_str()));
            }
            Ok(())
        })));
        if asked.is_err() && let Some(next) = GUARD.with_borrow_mut(|g| g.tabs.get_mut(&tab)?.dress.next.take()) {
            let _ = core.Navigate(&HSTRING::from(next.as_str()));
        }
    }
}

/// Something from a page was copied. Says whether it is a trap, and then keeps it for the question to the person.
pub fn copied(tab: TabId, page: &Url, text: &str) -> bool {
    GUARD.with_borrow_mut(|g| {
        let caught = g.works_on(page) && trick::is_trap(text, g.tabs.get(&tab).is_some_and(|w| w.lures));
        if caught {
            g.tabs.entry(tab).or_default().trap = Some(text.to_owned());
        }
        caught
    })
}

pub fn trap(tab: TabId) -> Option<String> {
    GUARD.with_borrow(|g| g.tabs.get(&tab)?.trap.clone())
}

pub fn forget_trap(tab: TabId) {
    GUARD.with_borrow_mut(|g| if let Some(w) = g.tabs.get_mut(&tab) { w.trap = None });
}

pub fn stops(tab: TabId, core: &ICoreWebView2, url: &str, kind: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> Option<Option<Instead>> {
    let (_, word) = KINDS.iter().find(|(k, _)| *k == kind)?;
    // The page itself, not a part of it. Whether it may open was decided when the visit started.
    if kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && GUARD.with_borrow(|g| g.tabs.get(&tab).is_none_or(|w| w.moving)) {
        return None;
    }
    let page = text(|v| unsafe { core.Source(v) });
    stops_part(tab, url, &page, &page, word)
}

/// Whether something that `from` wants to load is stopped on this page, and what it gets then. Without anything it is refused.
fn stops_part(tab: TabId, url: &str, from: &str, page: &str, word: &str) -> Option<Option<Instead>> {
    GUARD.with_borrow_mut(|g| {
        let page = Url::parse(page).ok()?;
        let (ads, ease) = (g.works_on(&page), g.ease(&page));
        if ease == Ease::Loose {
            return None;
        }
        if !ads && !g.holds_trackers(&page) {
            return None;
        }
        let what = match g.own.as_ref().and_then(|own| own.says(url, from, word)) {
            Some(true) => return None,
            Some(false) if ads => Some((What::Ad, Instead::usual(url, word))),
            _ => g.shield.as_ref().and_then(|s| s.stops(url, from, word, ads, g.tracking)),
        };
        let (what, instead) = what.filter(|(what, _)| ease == Ease::Usual || *what == What::Ad)?;
        match what {
            What::Ad => g.totals.ads += 1,
            What::Tracker => g.totals.trackers += 1,
        }
        let w = g.tabs.entry(tab).or_default();
        w.stopped += 1;
        w.ads += usize::from(what == What::Ad);
        Some(instead)
    })
}

/// What the script inside a page says. It lives apart from the page's own scripts, which can neither see nor use it.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum Heard {
    Hello { page: String },
    Names { page: String, classes: Vec<String>, ids: Vec<String> },
    Press { link: Option<String>, on: String, #[serde(default)] lures: bool },
    Login { site: String, user: String, secret: String },
    LoginName { site: String, user: String },
    /// Asks whether advertisements were stopped here.
    Hurt { page: String },
    Calm,
    Broken { page: String, why: Broken },
    Field { site: String, x: f64, y: f64, w: f64, h: f64, #[serde(default)] fresh: bool, #[serde(default)] key: String, #[serde(default)] query: String },
    FormField { site: String, key: String, query: String, x: f64, y: f64, w: f64, h: f64 },
    FormValues { site: String, fields: Vec<browser_core::form_fill::Value> },
    Into,
    Left,
}

const WORLD: &str = "Dust";

fn call(core: &ICoreWebView2, method: windows::core::PCWSTR, with: serde_json::Value) -> Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.CallDevToolsProtocolMethod(method, &HSTRING::from(with.to_string()), &done) }
}

/// The same for a part of the page that has a line of its own.
fn call_on(core: &ICoreWebView2, line: &str, method: windows::core::PCWSTR, with: serde_json::Value) -> Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.cast::<ICoreWebView2_11>()?.CallDevToolsProtocolMethodForSession(&HSTRING::from(line), method, &HSTRING::from(with.to_string()), &done) }
}

/// Lets one of the script's own functions run in the page it spoke from.
pub fn answer(core: &ICoreWebView2, context: i64, function: &str, with: &[&str]) -> Result<()> {
    let with: Vec<String> = with.iter().map(|w| json!(w).to_string()).collect();
    call(core, w!("Runtime.evaluate"), json!({ "expression": format!("{function}({})", with.join(",")), "contextId": context }))
}

pub fn listen(core: &ICoreWebView2, tab: TabId) -> Result<()> {
    unsafe {
        core.GetDevToolsProtocolEventReceiver(w!("Runtime.bindingCalled"))?.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |core, args| {
                let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
                let call: serde_json::Value = serde_json::from_str(&text(|v| args.ParameterObjectAsJson(v))).unwrap_or_default();
                let Some(context) = call["executionContextId"].as_i64().filter(|_| call["name"] == "dustTell") else { return Ok(()) };
                let Ok(heard) = serde_json::from_str(call["payload"].as_str().unwrap_or_default()) else { return Ok(()) };
                hear(&core, tab, context, heard)
            })),
            &mut 0,
        )?;
        core.GetDevToolsProtocolEventReceiver(w!("Target.attachedToTarget"))?.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |core, args| {
                let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
                frame_began(&core, tab, &serde_json::from_str(&text(|v| args.ParameterObjectAsJson(v))).unwrap_or_default())
            })),
            &mut 0,
        )?;
        core.GetDevToolsProtocolEventReceiver(w!("Fetch.requestPaused"))?.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |core, args| {
                let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
                let line = text(|v| args.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>().map_or(Ok(()), |a| a.SessionId(v)));
                frame_asks(&core, tab, &line, &serde_json::from_str(&text(|v| args.ParameterObjectAsJson(v))).unwrap_or_default())
            })),
            &mut 0,
        )?;
    }
    call(core, w!("Page.enable"), json!({}))?;
    let source = ["{\n", WALL, STEPS, include_str!("../ui/page.js"), "}"].concat();
    call(core, w!("Page.addScriptToEvaluateOnNewDocument"), json!({ "source": source, "worldName": WORLD }))
}

thread_local! {
    /// The font for all websites, if they don't keep their own.
    static FONT: RefCell<Option<String>> = const { RefCell::new(None) };
}

thread_local! {
    static ASK_PRIVACY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether sites are told not to sell or share what they learn (Global Privacy Control).
pub fn asks_privacy() -> bool {
    ASK_PRIVACY.get()
}

pub fn ask_privacy(on: bool) {
    ASK_PRIVACY.set(on);
}

/// The same wish, for scripts that look for it.
const PRIVACY: &str = "try { Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, enumerable: true, configurable: true }); } catch {}\n";

pub fn set_font(font: Option<&str>) {
    FONT.set(font.map(str::to_owned));
}

/// Gives the script of the page that is showing now a way to speak. The engine could do this for every page by itself,
/// but only in a state that sites notice, and then they ask whether a robot is there.
pub fn give_voice(core: &ICoreWebView2) -> Result<()> {
    call(core, w!("Runtime.removeBinding"), json!({ "name": "dustTell" }))?;
    call(core, w!("Runtime.addBinding"), json!({ "name": "dustTell", "executionContextName": WORLD }))
}

/// Adds what the person's own rules hide, and takes away what they keep.
fn with_own(page: &str, css: String, more: impl Fn(&Own, &shield::Hiding) -> String) -> String {
    GUARD.with_borrow(|g| match &g.own {
        Some(own) => {
            let mine = own.hiding(page);
            mine.spare(css) + &more(own, &mine)
        }
        None => css,
    })
}

fn hear(core: &ICoreWebView2, tab: TabId, context: i64, heard: Heard) -> Result<()> {
    let shield_for = |page: &str| GUARD.with_borrow(|g| g.shield.clone().filter(|_| Url::parse(page).is_ok_and(|p| g.works_on(&p) && g.ease(&p) == Ease::Usual)));
    // The page still tells when it is broken, although nothing is hidden there.
    if let Heard::Hello { page } = &heard && GUARD.with_borrow(|g| Url::parse(page).is_ok_and(|p| g.works_on(&p) && g.ease(&p) != Ease::Usual)) {
        answer(core, context, "dustHide", &["", ""])?;
    }
    match heard {
        Heard::Hello { page } => {
            if let Some(font) = FONT.with_borrow(Clone::clone) {
                answer(core, context, "dustFont", &[&font])?;
            }
            if let Some(shield) = shield_for(&page) {
            let hiding = shield.hiding(&page);
            let css = with_own(&page, hiding.css.clone(), |_, mine| mine.css.clone());
            let mut steps = hiding.steps;
            GUARD.with_borrow(|g| if let Some(own) = &g.own { steps.extend(own.hiding(&page).steps) });
            if !steps.is_empty() {
                answer(core, context, "dustSteps", &[&json!(steps).to_string()])?;
            }
            return answer(core, context, "dustHide", &[&css, if hiding.more { "more" } else { "" }]);
            }
        }
        Heard::Names { page, classes, ids } => if let Some(shield) = shield_for(&page) {
            let css = with_own(&page, shield.hiding_for(&shield.hiding(&page), &classes, &ids), |own, mine| own.hiding_for(mine, &classes, &ids));
            if !css.is_empty() {
                return answer(core, context, "dustHide", &[&css, ""]);
            }
        },
        Heard::Press { link, on, lures } => {
            let press = match (link.and_then(|l| Url::parse(&l).ok()), on.as_str()) {
                (Some(link), "link") => Press::Link(link),
                (_, "button") => Press::Button,
                _ => Press::Elsewhere,
            };
            GUARD.with_borrow_mut(|g| {
                let w = g.tabs.entry(tab).or_default();
                (w.press, w.lures) = (Some((Instant::now(), press)), lures);
            });
        }
        Heard::Login { site, user, secret } => post(Event::Login { tab, site, user, secret }),
        Heard::LoginName {site,user} => post(Event::LoginName {tab,site,user}),
        Heard::FormValues {site,fields} => post(Event::FormValues {tab,site,fields}),
        Heard::FormField {site,key,query,x,y,w,h} => post(Event::FormField {tab,context,site,key,query,place:[x,y,w,h].map(|v| v.clamp(-1e5,1e5) as i32)}),
        Heard::Hurt { page } => if GUARD.with_borrow(|g| Url::parse(&page).is_ok_and(|p| g.works_on(&p)) && g.tabs.get(&tab).is_some_and(|w| w.ads > 0)) {
            return answer(core, context, "dustHurt", &[]);
        },
        Heard::Calm => post(Event::Calm(tab)),
        Heard::Broken { page, why } => post(Event::Broken { tab, page, why }),
        Heard::Field { site, x, y, w, h, fresh, key, query } => post(Event::Field { tab, context, site, fresh, key, query, place: [x, y, w, h].map(|v| v.clamp(-1e5, 1e5) as i32) }),
        Heard::Into => post(Event::FieldKeys),
        Heard::Left => post(Event::FieldLeft),
    }
    Ok(())
}

/// The part of a page that asks for a window.
pub fn asking_frame(args: &ICoreWebView2NewWindowRequestedEventArgs) -> Option<Url> {
    let args: ICoreWebView2NewWindowRequestedEventArgs3 = args.cast().ok()?;
    let frame = unsafe { args.OriginalSourceFrameInfo().ok()? };
    Url::parse(&text(|v| unsafe { frame.Source(v) })).ok()
}

/// Whether a visit goes back, forward or to the same page once more.
pub fn is_again(args: &ICoreWebView2NavigationStartingEventArgs) -> bool {
    let mut kind = COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT;
    let known = args.cast::<ICoreWebView2NavigationStartingEventArgs3>().is_ok_and(|a| unsafe { a.NavigationKind(&mut kind) }.is_ok());
    known && kind != COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT
}
