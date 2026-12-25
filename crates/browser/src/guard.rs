//! Stands between a page and what it loads, opens and leads to. Also hears what Dust's own small script inside pages has to say.

use crate::{engine::text, events::*};
use browser_core::{Url, shield::{self, Press, Shield, Verdict, same_page}};
use serde::Deserialize;
use serde_json::json;
use std::{cell::RefCell, collections::{HashMap, HashSet}, sync::Arc, time::{Duration, Instant}};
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
    tabs: HashMap<TabId, Watched>,
}

thread_local! {
    static GUARD: RefCell<Guard> = RefCell::default();
}

fn name(url: &Url) -> Option<&str> {
    url.host_str().map(|h| h.strip_prefix("www.").unwrap_or(h))
}

impl Guard {
    fn works_on(&self, page: &Url) -> bool {
        self.on && name(page).is_some_and(|n| !self.free.contains(n))
    }
}

pub fn set(on: bool, free: impl IntoIterator<Item = String>) {
    GUARD.with_borrow_mut(|g| (g.on, g.free) = (on, free.into_iter().collect()));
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
    GUARD.with_borrow(|g| g.works_on(page))
}

pub fn arrived(tab: TabId, page: &str) {
    GUARD.with_borrow_mut(|g| {
        let w = g.tabs.entry(tab).or_default();
        w.moving = false;
        // An empty page is only the start of a window that is still on its way.
        if !page.is_empty() && !page.starts_with("about:") {
            (w.born, w.asked) = (None, None);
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
        if verdict != Verdict::Open {
            g.tabs.entry(tab).or_default().stopped += 1;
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
        }
        verdict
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
            if on {
                let _ = core.AddWebResourceRequestedFilter(w!("*"), kind);
            }
        }
    }
}

pub fn stops(tab: TabId, core: &ICoreWebView2, url: &str, kind: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> bool {
    let Some((_, word)) = KINDS.iter().find(|(k, _)| *k == kind) else { return false };
    GUARD.with_borrow_mut(|g| {
        let Some(shield) = g.shield.clone().filter(|_| g.on) else { return false };
        // The page itself, not a part of it. Whether it may open was decided when the visit started.
        if kind == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && g.tabs.get(&tab).is_none_or(|w| w.moving) {
            return false;
        }
        let page = text(|v| unsafe { core.Source(v) });
        if !shield.blocks(url, &page, word) || !Url::parse(&page).is_ok_and(|p| g.works_on(&p)) {
            return false;
        }
        g.tabs.entry(tab).or_default().stopped += 1;
        true
    })
}

/// What the script inside a page says. It lives apart from the page's own scripts, which can neither see nor use it.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum Heard {
    Hello { page: String },
    Names { page: String, classes: Vec<String>, ids: Vec<String> },
    Press { link: Option<String>, on: String },
    Login { site: String, user: String, secret: String },
    Calm,
    Field { site: String, x: f64, y: f64, w: f64, h: f64 },
    Into,
    Left,
}

const WORLD: &str = "Dust";

fn call(core: &ICoreWebView2, method: windows::core::PCWSTR, with: serde_json::Value) -> Result<()> {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.CallDevToolsProtocolMethod(method, &HSTRING::from(with.to_string()), &done) }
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
    }
    call(core, w!("Page.enable"), json!({}))?;
    call(core, w!("Page.addScriptToEvaluateOnNewDocument"), json!({ "source": include_str!("../ui/page.js"), "worldName": WORLD }))
}

/// Gives the script of the page that is showing now a way to speak. The engine could do this for every page by itself,
/// but only in a state that sites notice, and then they ask whether a robot is there.
pub fn give_voice(core: &ICoreWebView2) -> Result<()> {
    call(core, w!("Runtime.removeBinding"), json!({ "name": "dustTell" }))?;
    call(core, w!("Runtime.addBinding"), json!({ "name": "dustTell", "executionContextName": WORLD }))
}

fn hear(core: &ICoreWebView2, tab: TabId, context: i64, heard: Heard) -> Result<()> {
    let shield_for = |page: &str| GUARD.with_borrow(|g| g.shield.clone().filter(|_| Url::parse(page).is_ok_and(|p| g.works_on(&p))));
    match heard {
        Heard::Hello { page } => if let Some(shield) = shield_for(&page) {
            let hiding = shield.hiding(&page);
            return answer(core, context, "dustHide", &[&hiding.css, if hiding.more { "more" } else { "" }]);
        },
        Heard::Names { page, classes, ids } => if let Some(shield) = shield_for(&page) {
            let css = shield.hiding_for(&shield.hiding(&page), &classes, &ids);
            if !css.is_empty() {
                return answer(core, context, "dustHide", &[&css, ""]);
            }
        },
        Heard::Press { link, on } => {
            let press = match (link.and_then(|l| Url::parse(&l).ok()), on.as_str()) {
                (Some(link), "link") => Press::Link(link),
                (_, "button") => Press::Button,
                _ => Press::Elsewhere,
            };
            GUARD.with_borrow_mut(|g| g.tabs.entry(tab).or_default().press = Some((Instant::now(), press)));
        }
        Heard::Login { site, user, secret } => post(Event::Login { tab, site, user, secret }),
        Heard::Calm => post(Event::Calm(tab)),
        Heard::Field { site, x, y, w, h } => post(Event::Field { tab, context, site, place: [x, y, w, h].map(|v| v.clamp(-1e5, 1e5) as i32) }),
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
