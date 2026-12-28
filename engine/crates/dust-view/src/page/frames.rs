//! Pages inside of pages: `<iframe>`.
//!
//! Each of them is a whole [`Page`], with a machine of its own for its scripts. It shares nothing
//! with the page around it: what the two tell each other goes back and forth as text, in
//! [`Letter`]s. The outermost page is the only one that the view knows; it hands on what was
//! loaded, where the mouse is, and whatever else is meant for one of the others.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use dust_css::Color;
use dust_html::NodeId;
use dust_js::{NativeFn, Value};
use dust_layout::Rect;
use dust_net::{Keep, Request, Response, Url, is_attachment, is_same_site, may_load};
use dust_render::{Frame as Picture, Overlay};

use super::fields::{Action, Visit};
use super::natives::{NOTHING, node_or, number, text, texts, truth};
use super::script::{Ask, Mouse, Surroundings, page};
use super::{Page, Stale, Wanted};

/// How many pages there may be inside of one, altogether and one in the other.
const MAX_PAGES: usize = 200;
const MAX_DEPTH: usize = 8;
const MAX_LETTERS: usize = 10_000;
/// So long a page in a page is not shown while its styles are missing.
const PATIENCE: Duration = Duration::from_secs(1);

pub(super) fn new_id() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// What a page may do. All of it, unless a `sandbox` says otherwise.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Limits {
    pub scripts: bool,
    /// It is what it is, and not a stranger to everyone.
    pub origin: bool,
    pub forms: bool,
    pub popups: bool,
    pub dialogs: bool,
    /// It may put another page in the place of the outermost one: if that is of the same site, or
    /// after a click.
    pub top: bool,
    pub top_by_hand: bool,
    pub downloads: bool,
}

const FREE: Limits = Limits { scripts: true, origin: true, forms: true, popups: true, dialogs: true, top: true, top_by_hand: true, downloads: true };

impl Limits {
    fn read(sandbox: Option<&str>, around: Limits) -> Self {
        let Some(text) = sandbox else { return around };
        let text = text.to_ascii_lowercase();
        let has = |name: &str| text.split_ascii_whitespace().any(|t| t.strip_prefix("allow-") == Some(name));
        Limits {
            scripts: around.scripts && has("scripts"),
            origin: around.origin && has("same-origin"),
            forms: around.forms && has("forms"),
            popups: around.popups && has("popups"),
            dialogs: around.dialogs && has("modals"),
            top: around.top && has("top-navigation"),
            top_by_hand: around.top_by_hand && (has("top-navigation") || has("top-navigation-by-user-activation")),
            downloads: around.downloads && has("downloads"),
        }
    }
}

/// What a page inside another knows of those around it.
#[derive(Clone)]
pub(super) struct Kin {
    /// The number of its window, which stays the same when another page comes into it.
    window: u64,
    /// The pages around it, the nearest first: their windows, origins and addresses.
    above: Vec<(u64, String, Url)>,
    pub limits: Limits,
    name: String,
    /// All pages inside of the outermost one hold on to this.
    crowd: Rc<()>,
}

/// Something that a script tells another window.
#[derive(Clone, Debug)]
pub(super) struct Letter {
    from: u64,
    to: u64,
    /// Whose script it was.
    origin: String,
    /// Only a page of this origin may read it.
    only: Option<String>,
    /// The way it goes, if it is not meant for the window as a whole.
    port: Option<String>,
    text: String,
}

#[derive(Clone)]
struct Place {
    url: Url,
    state: Option<Rc<str>>,
    /// The number of the page; places on one page need no loading.
    page: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum How {
    New,
    Replace,
    At(usize),
}

struct Asked {
    number: u64,
    how: How,
    url: Url,
    from: Url,
}

/// What an `<iframe>` was made from: its `src`, and its `srcdoc` or what a script has written.
type Mark = (Option<String>, Option<String>);

pub(super) struct Frame {
    window: u64,
    mark: Option<Mark>,
    written: Option<String>,
    page: Option<Box<Page>>,
    asked: Option<Asked>,
    /// Parts of the page that are on their way.
    missing: usize,
    /// All of it is there, and scripts were told.
    told: bool,
    since: Instant,
    places: Vec<Place>,
    at: usize,
}

impl Frame {
    pub(super) fn new() -> Self {
        Self { window: new_id(), mark: None, written: None, page: None, asked: None, missing: 0, told: false, since: Instant::now(), places: Vec::new(), at: 0 }
    }
}

/// How a page is to be drawn, besides what is on it.
#[derive(Clone, Copy, Default)]
pub struct Look {
    /// The keyboard is on this page, and the text cursor is not in the dark part of its blinking.
    pub active: bool,
    pub lit: bool,
    pub bars: bool,
    /// The scroll bar that is being moved: the page, the element, and whether it is upright.
    pub grabbed: Option<(u64, Option<NodeId>, bool)>,
}

/// Whether a server does not want this to be seen inside of these pages.
fn is_refused(response: &Response, around: &[Url]) -> bool {
    if !matches!(response.url.scheme.as_str(), "http" | "https") {
        return false;
    }
    let all = |name: &'static str| response.headers.iter().filter(move |(n, _)| n == name).flat_map(|(_, v)| v.split(','));
    let mut ruled = false;
    for policy in all("content-security-policy") {
        for rule in policy.split(';') {
            let mut words = rule.split_ascii_whitespace();
            if !words.next().is_some_and(|w| w.eq_ignore_ascii_case("frame-ancestors")) {
                continue;
            }
            ruled = true;
            let sources: Vec<String> = words.map(str::to_ascii_lowercase).collect();
            if !around.iter().all(|page| sources.iter().any(|s| fits(s, page, &response.url))) {
                return true;
            }
        }
    }
    // The newer rule takes the place of the older one.
    !ruled && all("x-frame-options").any(|value| match value.trim().to_ascii_lowercase().as_str() {
        "deny" => true,
        "sameorigin" => around.iter().any(|page| page.origin() != response.url.origin()),
        _ => false,
    })
}

/// Whether a page is one that `frame-ancestors` means, such as `https://*.example.com`.
fn fits(source: &str, page: &Url, own: &Url) -> bool {
    if source.starts_with('\'') {
        return source == "'self'" && page.origin() == own.origin();
    }
    let web = matches!(page.scheme.as_str(), "http" | "https");
    if source == "*" {
        return web;
    }
    let safer = |scheme: &str| page.scheme == scheme || scheme == "http" && page.scheme == "https";
    if let Some(scheme) = source.strip_suffix(':') {
        return safer(scheme);
    }
    let (scheme, rest) = source.split_once("://").map_or((None, source), |(s, r)| (Some(s), r));
    let place = rest.split('/').next().unwrap_or("");
    let (host, port) = match place.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (place, None),
    };
    let host_fits = match host.strip_prefix("*.") {
        Some(ending) => page.host.strip_suffix(ending).is_some_and(|start| start.ends_with('.')),
        None => host == page.host,
    };
    let port_fits = match port {
        Some("*") => true,
        Some(port) => port.parse() == Ok(page.port_or_usual()),
        None => page.port.is_none(),
    };
    safer(scheme.unwrap_or(&own.scheme)) && host_fits && port_fits && web
}

/// What the next page learns of the one that led to it: as much as the server was told.
pub(crate) fn referrer(from: &Url, to: &Url) -> String {
    if !matches!(from.scheme.as_str(), "http" | "https") {
        String::new()
    } else if from.origin() == to.origin() {
        Url { fragment: None, ..from.clone() }.to_string()
    } else if from.scheme == "http" || to.scheme == "https" {
        format!("{}/", from.origin())
    } else {
        String::new()
    }
}

impl Page {
    // Who a page is

    pub fn id(&self) -> u64 {
        self.id
    }

    fn window_id(&self) -> u64 {
        self.kin.as_ref().map_or(self.id, |k| k.window)
    }

    pub(super) fn limits(&self) -> Limits {
        self.kin.as_ref().map_or(FREE, |k| k.limits)
    }

    /// The page in the window, for one inside of it.
    pub(super) fn outermost(&self) -> Option<&Url> {
        self.kin.as_ref().and_then(|k| k.above.last()).map(|a| &a.2)
    }

    /// The address that others are told when this page wants something from them.
    pub(super) fn site(&self) -> Url {
        if self.limits().origin { self.url.clone() } else { Url::parse("about:blank").unwrap() }
    }

    /// Pages with the same may look into each other's things.
    pub(super) fn origin(&self) -> String {
        if !self.limits().origin {
            format!("null {}", self.id)
        } else if self.url.host.is_empty() && self.url.scheme != "file" {
            format!("null {}", self.url.scheme)
        } else {
            self.url.origin()
        }
    }

    pub(super) fn is_own(&self, url: &Url) -> bool {
        self.limits().origin && self.url.origin() == url.origin()
    }

    /// Under which name the page keeps things. Sites inside of others don't meet the same visitor
    /// everywhere.
    pub(super) fn storage_name(&self) -> String {
        if !self.limits().origin {
            return self.origin();
        }
        let own = if self.url.host.is_empty() { self.url.to_string() } else { self.url.origin() };
        match self.outermost().filter(|o| !is_same_site(o, &self.url)) {
            Some(outer) => format!("{own} in {}", outer.origin()),
            None => own,
        }
    }

    // Finding pages

    fn pages(&self) -> impl Iterator<Item = (NodeId, &Page)> {
        self.frames.iter().filter_map(|(&n, f)| Some((n, f.page.as_deref()?)))
    }

    fn pages_mut(&mut self) -> impl Iterator<Item = (NodeId, &mut Page)> {
        self.frames.iter_mut().filter_map(|(&n, f)| Some((n, f.page.as_deref_mut()?)))
    }

    fn page_in(&self, node: NodeId) -> Option<&Page> {
        self.frames.get(&node)?.page.as_deref()
    }

    /// This page or one inside of it, by its number.
    pub fn find(&self, id: u64) -> Option<&Page> {
        if self.id == id { Some(self) } else { self.pages().find_map(|(_, p)| p.find(id)) }
    }

    pub fn find_mut(&mut self, id: u64) -> Option<&mut Page> {
        if self.id == id { Some(self) } else { self.pages_mut().find_map(|(_, p)| p.find_mut(id)) }
    }

    /// The page with the element that has a window in it.
    fn owner_of(&mut self, window: u64) -> Option<(&mut Page, NodeId)> {
        if let Some(node) = self.frames.iter().find(|(_, f)| f.window == window).map(|(&n, _)| n) {
            return Some((self, node));
        }
        self.pages_mut().find_map(|(_, p)| p.owner_of(window))
    }

    /// The window that goes by a name.
    fn named(&self, name: &str) -> Option<u64> {
        let own = self.frames.iter().find(|(n, _)| self.doc.attr(**n, "name") == Some(name)).map(|(_, f)| f.window);
        own.or_else(|| self.pages().find_map(|(_, p)| p.named(name)))
    }

    /// The page that the keyboard is on.
    pub fn active(&self) -> u64 {
        self.doc.focus().and_then(|n| self.page_in(n)).map_or(self.id, Page::active)
    }

    /// The page in an element at a place in the window, and the place in that page.
    fn inner_at(&self, at: (f32, f32)) -> Option<(NodeId, (f32, f32))> {
        let node = self.list.hit(at.0, at.1, self.scroll)?.node?;
        let opening = self.list.openings.iter().rev().find(|o| o.node == node && o.contains(at, self.scroll))?;
        self.page_in(node)?;
        let (x, y) = opening.inside(at, self.scroll)?;
        Some((node, (x - opening.rect.x, y - opening.rect.y)))
    }

    /// The innermost page at a place in the window, and the place in that page.
    pub fn under(&self, at: (f32, f32)) -> (u64, (f32, f32)) {
        // The scroll bars around it lie over it.
        if self.bars().iter().any(|b| b.track.contains(at.0, at.1)) {
            return (self.id, at);
        }
        match self.inner_at(at) {
            Some((node, inner)) => self.page_in(node).map_or((self.id, at), |p| p.under(inner)),
            None => (self.id, at),
        }
    }

    /// A place in the window as a page inside sees it, even if that is not there.
    pub fn place_in(&self, id: u64, at: (f32, f32)) -> Option<(f32, f32)> {
        if self.id == id {
            return Some(at);
        }
        self.pages().find_map(|(node, page)| {
            page.find(id)?;
            let opening = self.list.openings.iter().find(|o| o.node == node)?;
            let (x, y) = opening.inside(at, self.scroll)?;
            page.place_in(id, (x - opening.rect.x, y - opening.rect.y))
        })
    }

    /// Where something in a page inside is, in the window.
    pub fn place_out(&self, id: u64, rect: Rect) -> Option<Rect> {
        if self.id == id {
            return Some(rect);
        }
        self.pages().find_map(|(node, page)| {
            let inner = page.place_out(id, rect)?;
            let place = self.list.openings.iter().find(|o| o.node == node)?.place(self.scroll);
            Some(inner.moved(place.x, place.y))
        })
    }

    // Loading

    /// Notes which elements have pages in them. What becomes of that comes later, when no script
    /// is running.
    pub(super) fn sync_frames(&mut self, found: &[NodeId]) {
        for &node in found {
            if !self.frames.contains_key(&node) {
                self.frames.insert(node, Frame::new());
                self.frames_due = true;
            }
            let frame = &self.frames[&node];
            let mark = |name: &str| self.doc.attr(node, name).map(str::to_string);
            if frame.mark.as_ref().is_none_or(|m| *m != (mark("src"), frame.written.clone().or_else(|| mark("srcdoc")))) {
                self.frames_due = true;
            }
        }
        if self.frames.len() > found.len() {
            let gone: Vec<NodeId> = self.frames.keys().copied().filter(|n| !found.contains(n)).collect();
            for node in gone {
                self.frames_gone.extend(self.frames.remove(&node).and_then(|f| f.page));
            }
            self.frames_due = true;
        }
        if self.frames_due {
            self.wake(Duration::ZERO);
        }
    }

    /// Whether an element is so close to what is seen that its page is worth loading.
    fn is_near(&self, node: NodeId) -> bool {
        if self.no_bars || self.doc.attr(node, "loading").is_none_or(|l| !l.eq_ignore_ascii_case("lazy")) {
            return true;
        }
        self.places.get(&node).is_some_and(|(r, _)| r.y < self.scroll.1 + 2.5 * self.window.1 && r.bottom() > self.scroll.1 - 1.5 * self.window.1)
    }

    /// Begins to load pages, takes on what they need, and notices when they are complete.
    pub(super) fn look_after_frames(&mut self) {
        if self.frames.is_empty() && self.frames_gone.is_empty() || self.around.is_none() {
            return;
        }
        for mut page in std::mem::take(&mut self.frames_gone) {
            page.leave();
        }
        if std::mem::take(&mut self.frames_due) {
            let mut nodes: Vec<NodeId> = self.frames.keys().copied().collect();
            nodes.sort_by_key(|&n| self.order_of(n));
            for node in nodes {
                self.fill_frame(node);
            }
        }
        let mut loaded = Vec::new();
        let around = self.tree.is_some();
        for (&node, frame) in &mut self.frames {
            let Some(page) = &mut frame.page else { continue };
            let mut take = |page: &mut Page, missing: &mut usize| {
                for wanted in page.take_wanted() {
                    *missing += wanted.holds_up() as usize;
                    self.wanted.push(match wanted {
                        Wanted::Inner(..) => wanted,
                        own => Wanted::Inner(page.id, page.site(), page.outermost().cloned(), Box::new(own)),
                    });
                }
            };
            take(page, &mut frame.missing);
            if frame.told || frame.missing > 0 || frame.asked.is_some() || !around {
                continue;
            }
            // Laying it out can bring up more to load.
            page.update();
            take(page, &mut frame.missing);
            if frame.missing > 0 {
                continue;
            }
            page.finish_loading();
            take(page, &mut frame.missing);
            if frame.missing > 0 || page.is_paused() {
                continue;
            }
            if let Some(y) = page.url.anchor().and_then(|name| page.anchor(&name)) {
                page.scroll_to((0.0, y));
            }
            frame.told = true;
            loaded.push(node);
        }
        for node in loaded {
            self.loaded_for(node, true);
        }
    }

    /// Whether all pages inside are complete, and nothing has to be asked for.
    pub fn is_whole(&self) -> bool {
        self.wanted.is_empty() && self.frames.values().all(|f| f.told || f.page.is_none() && f.asked.is_none())
    }

    /// Loads what an element says it shows, if that is not what it did.
    fn fill_frame(&mut self, node: NodeId) {
        if !self.is_near(node) {
            return;
        }
        let attr = |name: &str| self.doc.attr(node, name).map(str::to_string);
        let (src, srcdoc) = (attr("src"), attr("srcdoc"));
        let Some(frame) = self.frames.get_mut(&node) else { return };
        // A script wrote into it; that lasts until it is sent elsewhere.
        if frame.mark.as_ref().is_some_and(|m| m.0 != src) {
            frame.written = None;
        }
        let html = frame.written.clone().or(srcdoc);
        let mark = (src.clone(), html.clone());
        if frame.mark.as_ref() == Some(&mark) {
            return;
        }
        let how = if frame.mark.is_none() || frame.places.is_empty() || html.is_some() { How::Replace } else { How::New };
        frame.mark = Some(mark);
        if let Some(html) = html {
            frame.asked = None;
            let alias = if frame.written.is_some() { "about:blank" } else { "about:srcdoc" };
            return self.write_frame(node, &html, alias);
        }
        let url = src.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).and_then(|s| self.base.join(&s));
        match url {
            Some(url) => self.send_frame(node, Visit::to(url), how, None),
            None => self.write_frame(node, "", "about:blank"),
        }
    }

    /// Puts a page of this HTML into an element. It belongs to the page around it.
    fn write_frame(&mut self, node: NodeId, html: &str, alias: &'static str) {
        let url = Url { fragment: None, ..self.url.clone() };
        let (text, size) = (self.text.another().unwrap_or_else(|| self.text.clone()), self.size_in(node));
        let mut page = Page::with_base(html, url, &self.base, text, size, self.scale);
        page.alias = Some(alias);
        let from = self.url.clone();
        self.put_page(node, page, How::Replace, from);
    }

    fn size_in(&self, node: NodeId) -> (f32, f32) {
        self.list.openings.iter().find(|o| o.node == node).map_or((300.0, 150.0), |o| (o.rect.width, o.rect.height))
    }

    /// Sends the page in an element elsewhere. `from` is who wants that, if not this page.
    fn send_frame(&mut self, node: NodeId, visit: Visit, how: How, from: Option<Url>) {
        let from = from.unwrap_or_else(|| self.site());
        let Visit { url, post, .. } = visit;
        if !matches!(url.scheme.as_str(), "http" | "https" | "file" | "data" | "about") || !may_load(&from, &url) {
            if self.page_in(node).is_none() {
                self.write_frame(node, "", "about:blank");
            }
            return;
        }
        let bare = |u: &Url| Url { fragment: None, ..u.clone() };
        // One that has itself inside would never end.
        let above = self.kin.iter().flat_map(|k| &k.above).map(|a| &a.2);
        let endless = url.scheme != "about" && above.chain([&self.url]).any(|u| bare(u) == bare(&url));
        let crowd = self.kin.as_ref().map_or(&self.crowd, |k| &k.crowd);
        if endless || Rc::strong_count(crowd) > MAX_PAGES || self.kin.as_ref().map_or(0, |k| k.above.len()) + 1 >= MAX_DEPTH {
            return;
        }
        if url.scheme == "about" {
            return self.write_frame(node, "", "about:blank");
        }
        let number = new_id();
        let downloads = Limits::read(self.doc.attr(node, "sandbox"), self.limits()).downloads;
        let Some(frame) = self.frames.get_mut(&node) else { return };
        // To another place on the same page.
        if let Some(page) = frame.page.as_deref_mut().filter(|p| how == How::New && post.is_none() && p.alias.is_none() && p.url.same_page(&url) && url.anchor().is_some()) {
            frame.places.truncate(frame.at + 1);
            frame.places.push(Place { url: url.clone(), state: None, page: page.id });
            frame.at = frame.places.len() - 1;
            page.moved_to(url, None, true);
            return page.to_anchor();
        }
        frame.asked = Some(Asked { number, how, url: url.clone(), from: from.clone() });
        let mut request = Request { from: Some(from), keep: if downloads { Keep::Files } else { Keep::Never }, ..Request::new(url) };
        if let Some((content, body)) = post {
            request.method = "POST".into();
            request.headers.push(("Content-Type".into(), content));
            request.body = Some(body);
        }
        let window = frame.window;
        self.wanted.push(Wanted::Document(window, number, Box::new(request)));
    }

    fn to_anchor(&mut self) {
        self.update();
        if let Some(y) = self.url.anchor().and_then(|name| self.anchor(&name)) {
            self.scroll_to((0.0, y));
        }
    }

    /// The page for an element has arrived, or can't be had.
    pub(super) fn document_arrived(&mut self, window: u64, number: u64, answer: Result<Response, String>) {
        let Some((&node, frame)) = self.frames.iter_mut().find(|(_, f)| f.window == window) else { return };
        let Some(asked) = frame.asked.take_if(|a| a.number == number) else { return };
        // Some answers say that everything should stay as it is; and this is no place for a file
        // that could not be saved.
        let attached = |r: &Response| r.headers.iter().any(|(n, v)| n == "content-disposition" && is_attachment(v));
        if answer.as_ref().is_ok_and(|r| matches!(r.status, 204 | 205) || attached(r)) {
            return;
        }
        let (text, size, scale) = (self.text.another().unwrap_or_else(|| self.text.clone()), self.size_in(node), self.scale);
        let around: Vec<Url> = [self.url.clone()].into_iter().chain(self.kin.iter().flat_map(|k| k.above.iter().map(|a| a.2.clone()))).collect();
        let page = match answer {
            Ok(response) if is_refused(&response, &around) => {
                self.log("error", format!("{} does not want to be shown inside of another page.", response.url));
                Page::message("This page does not want to be here", "The site does not let others show this page inside of theirs.", response.url, text, size, scale)
            }
            Ok(response) => {
                let mut url = response.url.clone();
                url.fragment = url.fragment.or(asked.url.fragment.clone());
                Page::from_response(&response, url, text, size, scale)
            }
            Err(why) => Page::message("This page could not be loaded", &why, asked.url.clone(), text, size, scale),
        };
        self.put_page(node, page, asked.how, asked.from);
    }

    fn put_page(&mut self, node: NodeId, mut page: Page, how: How, from: Url) {
        let mut limits = Limits::read(self.doc.attr(node, "sandbox"), self.limits());
        // Nobody can say whose these are.
        limits.origin &= page.url.scheme != "data";
        let name = self.doc.attr(node, "name").unwrap_or("").to_string();
        let above = [(self.window_id(), self.origin(), self.url.clone())].into_iter().chain(self.kin.iter().flat_map(|k| k.above.clone())).collect();
        let crowd = self.kin.as_ref().map_or(&self.crowd, |k| &k.crowd).clone();
        let still = self.doc.attr(node, "scrolling").is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "no" | "off"));
        let (own, seen) = (self.origin(), self.in_sight);
        let Some(around) = self.around.clone() else { return };
        let Some(frame) = self.frames.get_mut(&node) else { return };
        page.kin = Some(Rc::new(Kin { window: frame.window, above, limits, name, crowd }));
        page.scripting &= limits.scripts;
        page.in_sight = seen;
        if still {
            page.hide_bars();
        }
        if let Some(mut old) = frame.page.take() {
            old.leave();
        }
        let place = Place { url: page.url.clone(), state: None, page: page.id };
        match how {
            How::New => {
                frame.places.truncate(frame.at + 1);
                frame.places.push(place);
                frame.at = frame.places.len() - 1;
            }
            How::Replace if frame.places.is_empty() => frame.places.push(place),
            How::Replace => frame.places[frame.at] = place,
            How::At(at) if at < frame.places.len() => {
                frame.places[at] = place;
                frame.at = at;
            }
            How::At(_) => {}
        }
        // A strange page can't pretend that a question comes from the page around it.
        let dialog = around.dialog.clone().filter(|_| limits.dialogs && page.origin() == own);
        let referrer = referrer(&from, &page.url);
        page.start_scripts(Surroundings { dialog, referrer, history: frame.places.len(), ..around });
        (frame.page, frame.missing, frame.told, frame.since) = (Some(Box::new(page)), 0, false, Instant::now());
        self.stale = self.stale.max(Stale::Drawing);
    }

    /// Something that a page inside has asked for.
    pub(super) fn inner_arrived(&mut self, id: u64, loaded: super::Loaded) {
        for frame in self.frames.values_mut() {
            let Some(page) = frame.page.as_deref_mut().filter(|p| p.find(id).is_some()) else { continue };
            if loaded.held_up() {
                frame.missing = frame.missing.saturating_sub(1);
            }
            if page.id == id { page.receive(loaded) } else { page.inner_arrived(id, loaded) }
            return;
        }
    }

    // Time

    pub(super) fn frames_wake(&self) -> Option<Instant> {
        let now = (!self.letters.is_empty() || self.frames_due && self.around.is_some()).then(Instant::now);
        self.pages().filter_map(|(_, p)| p.wake_at()).chain(now).min()
    }

    pub(super) fn run_frames(&mut self) {
        for (_, page) in self.pages_mut() {
            if page.wake_at().is_some_and(|at| at <= Instant::now()) {
                page.run_timers();
            }
        }
        self.look_after_frames();
        if self.kin.is_none() {
            self.hand_out_letters();
        }
    }

    pub(super) fn update_frames(&mut self) {
        for opening in &self.list.openings {
            let Some(page) = self.frames.get_mut(&opening.node).and_then(|f| f.page.as_deref_mut()) else { continue };
            page.resize((opening.rect.width, opening.rect.height), self.scale);
            if page.is_stale() {
                page.update();
            }
        }
        // Those that wait until someone comes near.
        if self.frames.values().any(|f| f.mark.is_none()) {
            self.frames_due = true;
        }
    }

    /// Whether a page that is seen inside looks different now.
    pub(super) fn has_stale_frames(&self) -> bool {
        !self.frames.is_empty() && self.list.openings.iter().any(|o| self.page_in(o.node).is_some_and(Page::is_stale))
    }

    pub(super) fn leave_frames(&mut self) {
        self.pages_mut().for_each(|(_, p)| p.leave());
    }

    pub(super) fn show_frames(&mut self, yes: bool) {
        self.pages_mut().for_each(|(_, p)| p.set_in_sight(yes));
    }

    pub(super) fn frame_logs(&mut self) -> Vec<(String, String)> {
        self.pages_mut().flat_map(|(_, p)| p.take_log()).collect()
    }

    // Letters

    fn take_letters(&mut self) -> Vec<Letter> {
        let mut all = std::mem::take(&mut self.letters);
        all.extend(self.pages_mut().flat_map(|(_, p)| p.take_letters()));
        all
    }

    fn hand_out_letters(&mut self) {
        // What is written in answer goes out the next time.
        for letter in self.take_letters() {
            if letter.to == self.window_id() {
                self.read_letter(&letter);
            } else if let Some((page, node)) = self.owner_of(letter.to)
                && let Some(page) = page.frames.get_mut(&node).and_then(|f| f.page.as_deref_mut())
            {
                page.read_letter(&letter);
            }
        }
    }

    fn read_letter(&mut self, letter: &Letter) {
        if letter.only.as_ref().is_some_and(|o| *o != self.origin()) {
            return self.log("warning", format!("A message for {} was not delivered to {}.", letter.only.as_deref().unwrap_or(""), self.url.origin()));
        }
        let origin = if letter.origin.starts_with("null") { "null" } else { letter.origin.as_str() };
        let port = letter.port.as_deref().map_or(Value::Null, Value::from);
        self.hook("letter", &[Value::Num(letter.from as f64), letter.text.as_str().into(), origin.into(), port]);
    }

    // What pages ask for

    /// Takes a wish of this page or one inside, on behalf of whom does not run scripts.
    pub fn ask_in(&mut self, id: u64, ask: Ask) {
        if let Some(page) = self.find_mut(id) {
            page.ask(ask);
        }
    }

    fn all_asks(&mut self, out: &mut Vec<(u64, u64, Ask)>) {
        let (window, id) = (self.window_id(), self.id);
        out.extend(self.take_asks().into_iter().map(|a| (window, id, a)));
        self.pages_mut().for_each(|(_, p)| p.all_asks(out));
    }

    /// Does what scripts have asked for, as far as it is about pages inside of this one, which
    /// is the outermost. The rest is for the view. `by_hand` if someone has just done something.
    pub fn follow(&mut self, by_hand: bool) -> Vec<Ask> {
        let (mut all, mut left) = (Vec::new(), Vec::new());
        self.all_asks(&mut all);
        let own = self.window_id();
        for (window, id, ask) in all {
            // It can be gone by now, through something that was asked before.
            let Some(page) = self.find(id) else { continue };
            let (limits, site, url) = (page.limits(), page.site(), page.url.clone());
            let inner = window != own;
            let friend = page.origin() == self.origin();
            let to_top = !inner || friend && limits.top || limits.top_by_hand && by_hand;
            match ask {
                Ask::Act(Action::Menu(node), _) => left.push(Ask::Menu(id, node)),
                // Only someone who has just done something should see a window open.
                Ask::Act(Action::Files(node), _) => left.extend(by_hand.then_some(Ask::Files(id, node))),
                Ask::Act(Action::Go(visit), _) if visit.save.is_some() => {
                    left.extend(limits.downloads.then_some(Ask::Away { visit, from: site, elsewhere: false }));
                }
                Ask::Act(Action::Go(visit), elsewhere) => {
                    let to = match visit.to.to_ascii_lowercase().as_str() {
                        _ if visit.own || elsewhere => None,
                        "" | "_self" => Some(window),
                        "_top" => Some(own),
                        "_parent" => Some(page.kin.as_ref().map_or(own, |k| k.above[0].0)),
                        _ => self.named(&visit.to),
                    };
                    let web = matches!(visit.url.scheme.as_str(), "http" | "https" | "file" | "about");
                    match to {
                        // Other programs are for the view to call.
                        _ if !web => left.push(Ask::Away { visit, from: site, elsewhere }),
                        None if !limits.popups => {}
                        None => left.push(Ask::Away { visit: Visit { own: true, ..visit }, from: site, elsewhere }),
                        Some(to) if to == own && to_top => left.push(Ask::Away { visit, from: site, elsewhere }),
                        Some(to) if to == own => {}
                        Some(to) => self.send_window(to, visit, How::New, site),
                    }
                }
                Ask::Go { url, replace } if inner => self.send_window(window, Visit::to(url), if replace { How::Replace } else { How::New }, site),
                Ask::Steer { window: to, url, replace } if to == own => {
                    if to_top && may_load(&site, &url) {
                        left.push(if inner { Ask::Away { visit: Visit::to(url), from: site, elsewhere: false } } else { Ask::Go { url, replace } });
                    }
                }
                Ask::Steer { window: to, url, replace } => {
                    // Whoever has a page inside may send it elsewhere; others may not.
                    if self.owner_of(to).is_some_and(|(p, _)| p.id == id) {
                        self.send_window(to, Visit::to(url), if replace { How::Replace } else { How::New }, site);
                    }
                }
                Ask::Open(_) if !limits.popups => {}
                Ask::Reload if inner => {
                    if let Some((page, node)) = self.owner_of(window)
                        && let Some(frame) = page.frames.get_mut(&node)
                    {
                        match (&frame.mark, &frame.page) {
                            (Some((_, None)), Some(now)) if now.alias.is_none() => {
                                let url = now.url.clone();
                                page.send_frame(node, Visit::to(url), How::Replace, Some(site));
                            }
                            _ => {
                                frame.mark = None;
                                page.frames_due = true;
                            }
                        }
                    }
                }
                Ask::Travel(by) if inner => self.travel_in(window, by, url),
                Ask::Push { url, state, replace } if inner => {
                    if let Some((page, node)) = self.owner_of(window)
                        && let Some(frame) = page.frames.get_mut(&node)
                        && !frame.places.is_empty()
                    {
                        let place = Place { url, state: Some(state), page: id };
                        if replace {
                            frame.places[frame.at] = place;
                        } else {
                            frame.places.truncate(frame.at + 1);
                            frame.places.push(place);
                            frame.at += 1;
                        }
                        let length = frame.places.len();
                        if let Some(inside) = &mut frame.page {
                            inside.set_history(length);
                        }
                    }
                }
                other => left.push(other),
            }
        }
        left
    }

    fn send_window(&mut self, window: u64, visit: Visit, how: How, from: Url) {
        if let Some((page, node)) = self.owner_of(window) {
            if let Some(frame) = page.frames.get_mut(&node) {
                frame.written = None;
                // What the element says was done, and is not to be done again.
                frame.mark = Some((page.doc.attr(node, "src").map(str::to_string), page.doc.attr(node, "srcdoc").map(str::to_string)));
            }
            page.send_frame(node, visit, how, Some(from));
        }
    }

    /// Back or forward, among the pages that were in one window.
    fn travel_in(&mut self, window: u64, by: i32, from: Url) {
        let Some((page, node)) = self.owner_of(window) else { return };
        let Some(frame) = page.frames.get_mut(&node) else { return };
        let Some(at) = frame.at.checked_add_signed(by as isize).filter(|&at| at < frame.places.len()) else { return };
        let place = frame.places[at].clone();
        match frame.page.as_deref_mut().filter(|p| p.id == place.page) {
            Some(inside) => {
                frame.at = at;
                inside.moved_to(place.url, place.state.as_deref(), true);
            }
            None => page.send_frame(node, Visit::to(place.url), How::At(at), Some(from)),
        }
    }

    // What people do

    /// The keyboard goes to a page inside.
    pub fn focus_in(&mut self, id: u64) {
        let Some(node) = self.pages().find(|(_, p)| p.find(id).is_some()).map(|(n, _)| n) else { return };
        if self.doc.focus() != Some(node) {
            self.focus(Some(node), false);
            self.tell_focus();
        }
        if let Some(page) = self.frames.get_mut(&node).and_then(|f| f.page.as_deref_mut()) {
            page.focus_in(id);
        }
    }

    /// Goes to the next thing that the keyboard can go to, or the one before. A page inside of
    /// another does not begin again after its last one, but says that there is no more.
    pub fn tab(&mut self, back: bool) -> bool {
        if let Some(page) = self.doc.focus().and_then(|n| self.frames.get_mut(&n)?.page.as_deref_mut()) {
            if page.tab(back) {
                return true;
            }
            page.focus(None, false);
            page.tell_focus();
        }
        if !self.step_focus(back) {
            return false;
        }
        self.tell_focus();
        if let Some(page) = self.doc.focus().and_then(|n| self.frames.get_mut(&n)?.page.as_deref_mut()) {
            page.focus(None, false);
            page.tab(back);
        }
        true
    }

    /// The mouse went from one page to another. Those that it left, and those around the one
    /// where it is now, hear of it once.
    pub fn tell_crossing(&mut self, old: u64, new: u64, m: &Mouse) {
        let around = |page: &Page, id: u64| {
            let mut all = vec![page.id];
            let mut at = page;
            while at.id != id {
                let Some((_, next)) = at.pages().find(|(_, p)| p.find(id).is_some()) else { break };
                all.push(next.id);
                at = next;
            }
            all
        };
        let (was, is) = (around(self, old), around(self, new));
        for id in was.iter().filter(|id| !is.contains(id)) {
            if let Some(page) = self.find_mut(*id) {
                page.tell_leave();
            }
        }
        for id in is.iter().filter(|&&id| id != new) {
            if let Some(at) = self.place_in(*id, m.at)
                && let Some(page) = self.find_mut(*id)
            {
                page.tell_mouse("move", &Mouse { at, ..*m });
            }
        }
    }

    pub(super) fn hover_frames(&mut self, at: Option<(f32, f32)>) -> bool {
        if self.frames.is_empty() {
            return false;
        }
        let inner = at.and_then(|at| self.inner_at(at));
        let mut changed = false;
        for (node, page) in self.pages_mut() {
            changed |= page.hover(inner.filter(|i| i.0 == node).map(|i| i.1));
        }
        changed
    }

    /// The page in an element at a place, for what is looked up there.
    pub(super) fn page_at(&self, at: (f32, f32)) -> Option<(&Page, (f32, f32))> {
        if self.frames.is_empty() {
            return None;
        }
        let (node, at) = self.inner_at(at)?;
        Some((self.page_in(node)?, at))
    }

    pub(super) fn scroll_inside(&mut self, at: (f32, f32), by: (f32, f32)) -> bool {
        if self.frames.is_empty() {
            return false;
        }
        let Some((node, at)) = self.inner_at(at) else { return false };
        self.frames.get_mut(&node).and_then(|f| f.page.as_deref_mut()).is_some_and(|p| p.scroll_at(at, by))
    }

    /// Scrolls the page with the keyboard, or if it can't go on, the one around it.
    pub fn scroll_active(&mut self, by: (f32, f32)) -> bool {
        let inside = self.doc.focus().and_then(|n| self.frames.get_mut(&n)?.page.as_deref_mut()).is_some_and(|p| p.scroll_active(by));
        inside || self.scroll_to((self.scroll.0 + by.0, self.scroll.1 + by.1))
    }

    // Drawing

    /// Gives the picture of this page to `draw`, with all pages inside.
    pub fn show(&self, look: &Look, draw: &mut dyn FnMut(&Picture)) {
        let overlays = self.overlays(look);
        let inside = |node: NodeId, draw: &mut dyn FnMut(&Picture)| {
            let Some(frame) = self.frames.get(&node) else { return };
            let Some(page) = frame.page.as_deref() else { return };
            if page.is_waiting_for_styles() && frame.since.elapsed() < PATIENCE {
                return;
            }
            page.show(&Look { active: look.active && self.doc.focus() == Some(node), bars: true, ..*look }, draw);
        };
        draw(&Picture {
            id: if self.kin.is_some() { self.id } else { 0 },
            text: self.text.as_any().and_then(|t| t.downcast_ref()),
            inside: &inside,
            list: self.list(),
            scroll: self.scroll(),
            selection: self.selection(),
            image: &|key| self.image(key),
            overlays: &overlays,
        });
    }

    fn overlays(&self, look: &Look) -> Vec<Overlay> {
        let mut out = Vec::new();
        for bar in self.bars().into_iter().filter(|_| look.bars) {
            if bar.node.is_none() {
                out.push(Overlay { rect: bar.track, radius: 0.0, color: Color::rgba(245, 245, 245, 255) });
            }
            let t = bar.thumb;
            let thumb = Rect::new(t.x + 3.0, t.y + 3.0, t.width - 6.0, t.height - 6.0);
            let shade = if look.grabbed == Some((self.id, bar.node, bar.vertical)) { 90 } else { 160 };
            out.push(Overlay { rect: thumb, radius: thumb.width.min(thumb.height) / 2.0, color: Color::rgba(shade, shade, shade, 255) });
        }
        // The keyboard can be on a page inside of this one.
        let active = look.active && self.active() == self.id;
        if let Some(r) = self.focus_ring().filter(|_| active) {
            let blue = Color::rgba(0, 103, 192, 255);
            let (x, y, w, h) = (r.x - 2.0, r.y - 2.0, r.width + 4.0, r.height + 4.0);
            for rect in [Rect::new(x, y, w, 2.0), Rect::new(x, y + h - 2.0, w, 2.0), Rect::new(x, y, 2.0, h), Rect::new(x + w - 2.0, y, 2.0, h)] {
                out.push(Overlay { rect, radius: 0.0, color: blue });
            }
        }
        if let Some((rect, color)) = self.caret().filter(|_| active && look.lit) {
            out.push(Overlay { rect, radius: 0.0, color });
        }
        out
    }
}

pub(super) const FRAMES: &[(&str, usize, NativeFn)] = &[
    // The number of the window, its name, the address it is said to have, and for each page
    // around it the number of the window, the origin, and whether that is the same as here.
    ("kin", 0, |vm, _| {
        let p = page(vm);
        let own = p.origin();
        let mut all = vec![p.window_id().to_string(), p.kin.as_ref().map_or(String::new(), |k| k.name.clone()), if p.limits().origin && !own.starts_with("null") { own.clone() } else { "null".into() }];
        for (window, origin, _) in p.kin.iter().flat_map(|k| &k.above) {
            all.extend([window.to_string(), if origin.starts_with("null") { "null".into() } else { origin.clone() }, if *origin == own { "1".into() } else { String::new() }]);
        }
        texts(vm, all)
    }),
    ("frameCount", 0, |vm, _| {
        let p = page(vm);
        p.sync();
        Ok(Value::Num(p.frames.len() as f64))
    }),
    // By its name, or how many come before it.
    ("frameNamed", 1, |vm, a| {
        if page(vm).frames.is_empty() {
            return Ok(Value::Num(-1.0));
        }
        let name = text(vm, a, 0)?;
        let p = page(vm);
        let mut nodes: Vec<NodeId> = p.frames.keys().copied().collect();
        nodes.sort_by_key(|&n| p.order_of(n));
        let found = match name.parse::<usize>() {
            Ok(at) => nodes.get(at).copied(),
            Err(_) => nodes.into_iter().find(|&n| p.doc.attr(n, "name") == Some(&name)),
        };
        Ok(Value::Num(found.map_or(-1.0, |n| n.0 as f64)))
    }),
    // The number of the window in an element, whether the page there is one of the same origin,
    // and whether it is empty.
    ("frameWindow", 1, |vm, a| {
        let n = node_or!(vm, a, 0, Value::Null);
        let p = page(vm);
        p.sync();
        let Some(frame) = p.frames.get(&n) else { return Ok(Value::Null) };
        let blank = |src: Option<&str>| src.is_none_or(|s| { let s = s.trim().to_ascii_lowercase(); s.is_empty() || s.starts_with("about:") || s.starts_with("javascript:") });
        let limits = Limits::read(p.doc.attr(n, "sandbox"), p.limits());
        let (window, own, empty) = match &frame.page {
            Some(inside) => (frame.window, inside.origin() == p.origin(), inside.alias == Some("about:blank") && frame.asked.is_none()),
            None => (frame.window, limits.origin, blank(p.doc.attr(n, "src")) && p.doc.attr(n, "srcdoc").is_none()),
        };
        Ok(vm.array(vec![Value::Num(window as f64), own.into(), empty.into()]).into())
    }),
    ("letter", 4, |vm, a| {
        let (to, words) = (number(vm, a, 0)? as u64, text(vm, a, 1)?);
        vm.use_up(words.len())?;
        let maybe = |i: usize| match a.get(vm, i) {
            Value::Str(s) => Some(s.to_string()),
            _ => None,
        };
        let (only, port) = (maybe(2), maybe(3));
        let p = page(vm);
        if p.letters.len() < MAX_LETTERS {
            let only = only.map(|o| if o == "/" { p.origin() } else { o });
            p.letters.push(Letter { from: p.window_id(), to, origin: p.origin(), only, port, text: words });
        }
        Ok(NOTHING)
    }),
    ("steer", 3, |vm, a| {
        let (window, url, replace) = (number(vm, a, 0)? as u64, text(vm, a, 1)?, truth(vm, a, 2));
        let p = page(vm);
        if let Some(url) = Url::parse(&url).filter(|u| may_load(&p.url, u)) {
            p.ask(Ask::Steer { window, url, replace });
        }
        Ok(NOTHING)
    }),
    // Puts HTML into an empty one.
    ("fillFrame", 2, |vm, a| {
        let (n, html) = (node_or!(vm, a, 0, NOTHING), text(vm, a, 1)?);
        let p = page(vm);
        if let Some(frame) = p.frames.get_mut(&n) {
            frame.written = Some(html);
            p.frames_due = true;
            p.wake(Duration::ZERO);
        }
        Ok(NOTHING)
    }),
];

/// All windows by the elements they are in.
pub(super) type Frames = HashMap<NodeId, Frame>;

#[cfg(test)]
#[path = "frames_tests.rs"]
mod tests;
