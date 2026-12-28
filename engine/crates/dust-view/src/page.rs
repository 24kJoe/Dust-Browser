//! One page: its document, what it needs, how it looks, and where it is scrolled to.
//! Nothing here loads or draws; see `view` and `snapshot` for that.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use dust_css::{BackgroundImage, Cascade, ComputedStyle, Container, ContainerType, Environment, Memory, Motion, Overflow, Sorted, Styles, Stylesheet, Token, parse_stylesheet, tokenize};
use dust_html::{Document, FormFile, NodeData, NodeId};
use dust_layout::{BoxId, ImageState, Input, LayoutTree, Rect, TextMeasure, layout};
use dust_js::Vm;
use dust_net::{Request, Response, Url, decode_text, may_load};
use dust_render::{DisplayList, Graphic, Image, ImageSize, PaintInput, Selection, TextPosition, decode_image, unpack_font};
use dust_svg::{Reader, Scene, is_svg, style_text};

use crate::escape;

mod canvas;
mod computed;
mod fields;
mod files;
mod frames;
mod media;
mod motion;
mod natives;
mod script;

pub use fields::{Action, Move, Visit};
pub use files::Wish;
pub use frames::Look;
pub(crate) use frames::referrer;
pub use script::{Ask, Dialog, Key, Mouse, Store, Surroundings};

/// Something the page needs that has to be loaded.
#[derive(Clone, Debug)]
pub enum Wanted {
    Sheet(usize, Url),
    Image(Url),
    /// One that scripts may look at, if the other site agrees.
    OpenImage(Url),
    /// A part of a film.
    Media(Box<media::Part>),
    Font(Url),
    /// With the number that the script waits under.
    Script(usize, Url),
    /// With the name that the module is known by.
    Module(String, Url),
    /// What a script asks for, with its number.
    Answer(u64, Box<Request>),
    /// The page for a window inside of this one, by the numbers of the window and the request.
    Document(u64, u64, Box<Request>),
    /// What a page inside needs: its number, who asks, and the page around all.
    Inner(u64, Url, Option<Url>, Box<Wanted>),
}

/// It, loaded, or not if that went wrong.
pub enum Loaded {
    Sheet(usize, Option<(Url, String, Stylesheet)>),
    Image(String, Option<Image>),
    Drawing(String, Scene),
    Media(media::PartLoaded),
    /// An image that another site has sent than the one that was asked.
    Strayed(Box<Loaded>),
    /// By its address, unpacked.
    Font(String, Option<Vec<u8>>),
    Script(usize, Option<(Url, String)>),
    Module(String, Result<String, String>),
    Answer(u64, Result<Response, String>),
    Document(u64, u64, Result<Response, String>),
    Inner(u64, Box<Loaded>),
}

impl Wanted {
    pub fn url(&self) -> &Url {
        match self {
            Wanted::Sheet(_, url) | Wanted::Image(url) | Wanted::OpenImage(url) | Wanted::Font(url) | Wanted::Script(_, url) | Wanted::Module(_, url) => url,
            Wanted::Answer(_, request) | Wanted::Document(_, _, request) => &request.url,
            Wanted::Inner(.., wanted) => wanted.url(),
            Wanted::Media(part) => &part.request.url,
        }
    }

    /// Whether the page is not complete without it.
    pub fn holds_up(&self) -> bool {
        match self {
            Wanted::Inner(.., wanted) => wanted.holds_up(),
            _ => !matches!(self, Wanted::Answer(..) | Wanted::Media(_)),
        }
    }

    pub fn request(&self, from: &Url) -> Request {
        match self {
            Wanted::Answer(_, request) | Wanted::Document(_, _, request) => (**request).clone(),
            Wanted::Inner(_, site, within, wanted) => {
                let request = wanted.request(site);
                let from = if matches!(**wanted, Wanted::Document(..)) { request.from } else { Some(site.clone()) };
                Request { from, within: within.clone(), ..request }
            }
            Wanted::Media(part) => part.request.clone(),
            // Modules and fonts of others need their consent, as if a script had asked for them.
            other => Request { from: Some(from.clone()), script: matches!(other, Wanted::Module(..) | Wanted::Font(_) | Wanted::OpenImage(_)), can_wait: matches!(other, Wanted::Image(_) | Wanted::OpenImage(_)), ..Request::new(other.url().clone()) },
        }
    }

    /// The slow part of taking it in, which can be done on any thread.
    pub fn finish(self, response: Result<Response, String>) -> Loaded {
        if let Wanted::Answer(number, _) = self {
            return Loaded::Answer(number, response);
        }
        let this = match self {
            Wanted::Document(window, number, _) => return Loaded::Document(window, number, response),
            Wanted::Inner(page, _, _, wanted) => return Loaded::Inner(page, Box::new(wanted.finish(response))),
            Wanted::Media(part) => return Loaded::Media(part.finish(response)),
            this => this,
        };
        this.finish_file(response)
    }

    fn finish_file(self, response: Result<Response, String>) -> Loaded {
        let response = response.and_then(|r| if (200..300).contains(&r.status) { Ok(r) } else { Err(format!("the server answered with {}", r.status)) });
        let read = |r: &Response| decode_text(&r.body, &r.content_type);
        let response = match self {
            Wanted::Module(name, _) => return Loaded::Module(name, response.map(|r| read(&r))),
            _ => response.ok(),
        };
        match self {
            Wanted::Script(number, _) => Loaded::Script(number, response.map(|r| (r.url.clone(), read(&r)))),
            Wanted::Module(..) | Wanted::Answer(..) | Wanted::Media(_) | Wanted::Document(..) | Wanted::Inner(..) => unreachable!(),
            Wanted::Sheet(index, _) => Loaded::sheet(index, response.map(|r| (r.url.clone(), read(&r)))),
            Wanted::Font(url) => Loaded::Font(url.to_string(), response.and_then(|r| unpack_font(&r.body))),
            Wanted::Image(ref url) | Wanted::OpenImage(ref url) => {
                let open = matches!(self, Wanted::OpenImage(_));
                let key = if open { format!("{OPEN}{url}") } else { url.to_string() };
                let strayed = !open && response.as_ref().is_some_and(|r| r.url.origin() != url.origin());
                let loaded = match response {
                    Some(r) if is_svg(&r.body) => match Scene::parse(&decode_text(&r.body, "")) {
                        Some(scene) => Loaded::Drawing(key, scene),
                        None => Loaded::Image(key, None),
                    },
                    r => Loaded::Image(key, r.and_then(|r| decode_image(&r.body).ok())),
                };
                if strayed { Loaded::Strayed(Box::new(loaded)) } else { loaded }
            }
        }
    }
}

struct Sheet {
    media: Vec<Token>,
    css: Option<Stylesheet>,
    imports: Vec<usize>,
    depth: usize,
    text: Rc<str>,
    /// It is from the same site, so that scripts may read it.
    own: bool,
}

enum Picture {
    Loading,
    Failed,
    Ready(Rc<Image>),
    Drawing(Rc<Scene>),
}

impl Loaded {
    /// Whether the page was not complete without it.
    fn held_up(&self) -> bool {
        match self {
            Loaded::Inner(_, loaded) => loaded.held_up(),
            _ => !matches!(self, Loaded::Answer(..) | Loaded::Media(_)),
        }
    }

    fn sheet(index: usize, content: Option<(Url, String)>) -> Self {
        Self::Sheet(index, content.map(|(url, css)| {
            let sheet = parse_stylesheet(&css, &|text| Page::address(&url, text));
            (url, css, sheet)
        }))
    }
}

/// What has to be worked out again. Each includes the ones before it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stale {
    Nothing,
    Drawing,
    Layout,
}

/// What the keys of the pictures of canvases begin with.
const CANVAS: &str = "canvas:";
const VIDEO: &str = "video:";
/// What the keys of images begin with that the other site has opened for scripts.
const OPEN: &str = "open:";
const MAX_FONTS: usize = 200;
/// How wide scroll bars are.
pub const BAR: f32 = 14.0;
const MAX_SHEETS: usize = 1000;
const MAX_IMPORTS: usize = 6;
const MAX_IMAGES: usize = 20_000;
/// How much of a document is shown: its letters, and `NODE_SIZE` for each node. Laying it out
/// takes some 70 bytes for each, so that this is about two gigabytes. Tests do with less.
const MAX_DOCUMENT: usize = if cfg!(test) { 1 << 20 } else { 30 << 20 };
const NODE_SIZE: usize = 30;
/// All images of a page together, in bytes of pixels.
const MAX_IMAGE_MEMORY: usize = 1 << 30;

/// A scroll bar, in window coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    /// The element it scrolls; the page itself has none.
    pub node: Option<NodeId>,
    pub vertical: bool,
    pub track: Rect,
    pub thumb: Rect,
    /// How far it can be scrolled.
    pub range: f32,
}

/// What the drawing of an `<svg>` is known by; no address looks like this.
fn drawing_key(node: NodeId) -> String {
    format!("#svg-{}", node.0)
}

pub struct Page {
    /// No other page has the same.
    id: u64,
    pub url: Url,
    /// What scripts are told instead, for pages that have no address of their own.
    alias: Option<&'static str>,
    base: Url,
    /// Set if this page is inside of another.
    kin: Option<Rc<frames::Kin>>,
    crowd: Rc<()>,
    frames: frames::Frames,
    /// Something in them may have to be loaded.
    frames_due: bool,
    /// Those that are not in the document any more, and have yet to be told.
    frames_gone: Vec<Box<Page>>,
    letters: Vec<frames::Letter>,
    around: Option<Surroundings>,
    asks: Vec<Ask>,
    /// The files that someone has chosen, by their numbers.
    disk: HashMap<u64, FormFile>,
    /// Scripts may run, though perhaps there are none.
    scripting: bool,
    /// The machine that runs them, away while it does so.
    vm: Option<Box<Vm>>,
    live: Option<Box<script::Live>>,
    doc: Document,
    /// The version of the document that the sheets and images below are from.
    seen: Option<u64>,
    /// For each `<style>` and `<link>` what it was made from, and its sheet.
    known_sheets: HashMap<NodeId, (u64, Option<usize>)>,
    /// Where nodes come in the document.
    order: Vec<usize>,
    sheets: Vec<Sheet>,
    /// The sheets of the document itself, in its order.
    top_sheets: Vec<usize>,
    /// Places in `sheets` that can be used again.
    free_sheets: Vec<usize>,
    pending_sheets: usize,
    sources: HashMap<NodeId, String>,
    /// Images that came from another site than the one that was asked, by their keys.
    strayed: HashSet<String>,
    canvases: HashMap<NodeId, canvas::Drawn>,
    canvas_clock: u64,
    media: HashMap<NodeId, media::Media>,
    /// Those that were found in the document, and that scripts have yet to hear of.
    media_found: Vec<NodeId>,
    media_seen: HashSet<NodeId>,
    media_muted: HashSet<NodeId>,
    media_serial: u64,
    controls: RefCell<HashMap<String, Rc<Scene>>>,
    canvas_fonts: HashMap<String, Rc<(dust_layout::Font, String)>>,
    /// Drawings as pixels, for being drawn on a canvas once more.
    raster: Vec<(String, (u32, u32), Rc<Image>)>,
    /// Only pictures are not what they were; everything is where it was.
    new_pictures: bool,
    images: HashMap<String, Picture>,
    /// The `<svg>` elements of the page itself, by [`drawing_key`].
    drawings: HashMap<String, Rc<Scene>>,
    image_memory: usize,
    wanted: Vec<Wanted>,
    text: Rc<dyn TextMeasure>,
    window: (f32, f32),
    scale: f32,
    /// Whether room is kept for a scroll bar.
    bar: bool,
    no_bars: bool,
    /// The same, of [`Document::content`].
    seen_content: Option<u64>,
    stale: Stale,
    restyle: bool,
    styles: Option<Styles>,
    memory: Memory,
    sorted: Sorted,
    motion: Motion,
    born: std::time::Instant,
    /// On the clock that began then: the time that things are shown at.
    moved_at: f64,
    /// Style sheets were missing when styles were last worked out.
    unsettled: bool,
    in_sight: bool,
    /// How many fonts were asked for.
    fonts: usize,
    /// The sheets of each shadow tree, by its root.
    shadow_sheets: Vec<(NodeId, Vec<usize>)>,
    /// Those that scripts made, by their numbers, and which of them each tree uses.
    made_sheets: HashMap<u32, usize>,
    adopted: HashMap<NodeId, Vec<u32>>,
    uses_hover: bool,
    /// Whether styles depend on how large the boxes around are, and how large they were.
    uses_containers: bool,
    containers: HashMap<NodeId, Container>,
    hovered: Vec<NodeId>,
    tree: Option<LayoutTree>,
    places: HashMap<NodeId, (Rect, Option<BoxId>)>,
    list: DisplayList,
    scroll: (f32, f32),
    scrolled: HashMap<NodeId, (f32, f32)>,
    /// Where selecting began, and where it is now.
    selection: Option<(TextPosition, TextPosition)>,
    /// The text field with the focus.
    edit: Option<fields::Edit>,
}

impl Page {
    /// A page without scripts.
    pub fn new(html: &str, url: Url, text: Rc<dyn TextMeasure>, window: (f32, f32), scale: f32) -> Self {
        Self::make(dust_html::parse(html), url.clone(), &url, text, window, scale)
    }

    /// A page whose scripts will run once [`Page::start_scripts`] is called.
    pub fn with_scripts(html: &str, url: Url, text: Rc<dyn TextMeasure>, window: (f32, f32), scale: f32) -> Self {
        Self::with_base(html, url.clone(), &url, text, window, scale)
    }

    /// The same, where links in it are relative to another address.
    fn with_base(html: &str, url: Url, base: &Url, text: Rc<dyn TextMeasure>, window: (f32, f32), scale: f32) -> Self {
        Self { scripting: true, ..Self::make(dust_html::parse_with(html, true), url, base, text, window, scale) }
    }

    /// What is in the place of a page while its scripts run.
    fn empty(text: Rc<dyn TextMeasure>) -> Self {
        let url = Url { scheme: "about".into(), host: String::new(), port: None, path: "blank".into(), query: None, fragment: None };
        Self::bare(Document::new(), url.clone(), url, text, (1.0, 1.0), 1.0)
    }

    fn make(mut doc: Document, url: Url, around: &Url, text: Rc<dyn TextMeasure>, window: (f32, f32), scale: f32) -> Self {
        doc.attach_declared(Document::ROOT);
        let base = doc.find("base").and_then(|n| doc.attr(n, "href"));
        let base = base.and_then(|href| around.join(href)).filter(|b| may_load(&url, b)).unwrap_or_else(|| around.clone());
        let mut page = Self::bare(doc, url, base, text, window, scale);
        page.sync();
        page.autofocus();
        page
    }

    fn bare(doc: Document, url: Url, base: Url, text: Rc<dyn TextMeasure>, window: (f32, f32), scale: f32) -> Self {
        Page {
            id: frames::new_id(),
            url,
            alias: None,
            base,
            kin: None,
            crowd: Rc::default(),
            frames: HashMap::new(),
            frames_due: false,
            frames_gone: Vec::new(),
            letters: Vec::new(),
            around: None,
            asks: Vec::new(),
            disk: HashMap::new(),
            scripting: false,
            vm: None,
            live: None,
            doc,
            seen: None,
            known_sheets: HashMap::new(),
            order: Vec::new(),
            sheets: Vec::new(),
            top_sheets: Vec::new(),
            free_sheets: Vec::new(),
            pending_sheets: 0,
            sources: HashMap::new(),
            strayed: HashSet::new(),
            canvases: HashMap::new(),
            canvas_clock: 0,
            media: HashMap::new(),
            media_found: Vec::new(),
            media_seen: HashSet::new(),
            media_muted: HashSet::new(),
            media_serial: 0,
            controls: RefCell::default(),
            canvas_fonts: HashMap::new(),
            raster: Vec::new(),
            new_pictures: false,
            images: HashMap::new(),
            drawings: HashMap::new(),
            image_memory: 0,
            wanted: Vec::new(),
            text,
            window,
            scale,
            bar: false,
            no_bars: false,
            seen_content: None,
            stale: Stale::Layout,
            restyle: true,
            styles: None,
            memory: Memory::default(),
            sorted: Sorted::default(),
            motion: Motion::default(),
            born: std::time::Instant::now(),
            moved_at: 0.0,
            unsettled: true,
            in_sight: true,
            fonts: 0,
            shadow_sheets: Vec::new(),
            made_sheets: HashMap::new(),
            adopted: HashMap::new(),
            uses_hover: false,
            uses_containers: false,
            containers: HashMap::new(),
            hovered: Vec::new(),
            tree: None,
            places: HashMap::new(),
            list: DisplayList::default(),
            scroll: (0.0, 0.0),
            scrolled: HashMap::new(),
            selection: None,
            edit: None,
        }
    }

    /// Makes a page of whatever a server sent.
    pub fn from_response(response: &Response, url: Url, text: Rc<dyn TextMeasure>, window: (f32, f32), scale: f32) -> Self {
        let kind = response.content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        let name = escape(&url.to_string());
        let looks_like_html = || response.body.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<');
        match kind.as_str() {
            "text/html" | "application/xhtml+xml" => {}
            "" if looks_like_html() => {}
            _ if kind.starts_with("image/") => {
                let html = format!("<title>{name}</title><body style='margin:0;background:#222'><img src=\"{name}\" style='display:block;margin:auto;max-width:100%'>");
                let mut page = Self::new(&html, url.clone(), text, window, scale);
                page.wanted.clear();
                page.receive(Wanted::Image(url).finish(Ok(response.clone())));
                return page;
            }
            _ if kind.starts_with("video/") || kind.starts_with("audio/") => {
                let html = format!("<title>{name}</title><body style='margin:0;background:#000'><video controls autoplay src=\"{name}\" style='display:block;margin:auto;max-width:100%;max-height:100vh'></video>");
                return Self::with_scripts(&html, url, text, window, scale);
            }
            _ if kind.starts_with("text/") || kind.ends_with("json") || kind.ends_with("xml") || kind.ends_with("javascript") => {
                let body = escape(&decode_text(&response.body, &response.content_type));
                let html = format!("<title>{name}</title><pre style='white-space:pre-wrap;overflow-wrap:anywhere'>\n{body}</pre>");
                return Self::new(&html, url, text, window, scale);
            }
            _ => {
                let kind = if kind.is_empty() { "unknown" } else { &kind };
                return Self::message("This can't be shown", &format!("Dust View has no way to show this kind of file ({kind})."), url, text, window, scale);
            }
        }
        Self::with_scripts(&decode_text(&response.body, &response.content_type), url, text, window, scale)
    }

    /// A page that says why there is no other.
    pub fn message(title: &str, why: &str, url: Url, text: Rc<dyn TextMeasure>, window: (f32, f32), scale: f32) -> Self {
        let html = format!(
            "<title>{title}</title><style>body {{ font: 16px/1.5 system-ui; color: #333; max-width: 560px; margin: 15vh auto; padding: 0 24px }}
             h1 {{ font-size: 24px; font-weight: 600 }} .url {{ color: #777; overflow-wrap: anywhere }}</style>
             <h1>{title}</h1><p>{}</p><p class=url>{}</p>",
            escape(why),
            escape(&url.to_string())
        );
        Self::new(&html, url, text, window, scale)
    }

    /// The same for style sheets, where a place in the document itself stays as it is.
    fn address(base: &Url, text: &str) -> String {
        let text = text.trim();
        if text.starts_with('#') { text.to_string() } else { Self::resolve(base, text).map_or(String::new(), |u| u.to_string()) }
    }

    fn resolve(base: &Url, text: &str) -> Option<Url> {
        let text = text.trim();
        if text.is_empty() || text.starts_with('#') { None } else { base.join(text) }
    }

    /// Takes note of what changed in the document: other style sheets and images, another order.
    fn sync(&mut self) {
        self.doc.fill_slots();
        if self.seen.replace(self.doc.version()) == Some(self.doc.version()) {
            return;
        }
        let hash = |parts: &[Option<&str>]| {
            let mut hasher = DefaultHasher::new();
            parts.hash(&mut hasher);
            hasher.finish()
        };
        self.order.clear();
        self.order.resize(self.doc.len(), usize::MAX);
        let mut top = Vec::new();
        let mut shadows: HashMap<NodeId, Vec<usize>> = HashMap::new();
        let mut gone: HashSet<NodeId> = self.known_sheets.keys().copied().collect();
        let mut nodes: Vec<NodeId> = self.doc.everything(Document::ROOT).collect();
        let mut size = 0;
        let mut inner = Vec::new();
        let fits = nodes.iter().position(|&n| {
            size += NODE_SIZE + if let NodeData::Text(t) = &self.doc.node(n).data { t.len() } else { 0 };
            size > MAX_DOCUMENT
        });
        if let Some(fits) = fits {
            for n in nodes.split_off(fits).into_iter().rev() {
                self.doc.detach(n);
            }
            self.doc.fill_slots();
            self.seen = Some(self.doc.version());
            self.log("error", "The page is too large. The rest of it is not shown.".into());
        }
        for (at, node) in nodes.into_iter().enumerate() {
            self.order[node.0] = at;
            let Some(element) = self.doc.element(node) else { continue };
            let mut found = None;
            match element.name.as_str() {
                "style" => {
                    gone.remove(&node);
                    let text = self.doc.text_content(node);
                    let mark = hash(&[element.attr("media"), Some(&text)]);
                    if self.known_sheets.get(&node).is_none_or(|k| k.0 != mark) {
                        let media = tokenize(element.attr("media").unwrap_or(""));
                        // One that only changed keeps its place.
                        let index = match self.known_sheets.get(&node).and_then(|k| k.1) {
                            Some(index) => {
                                (self.sheets[index].media, self.sheets[index].imports) = (media, Vec::new());
                                Some(index)
                            }
                            None => self.add_sheet(media, 0),
                        };
                        self.known_sheets.insert(node, (mark, index));
                        if let Some(index) = index {
                            let base = self.base.clone();
                            self.fill_sheet(index, &style_text(&text), &base);
                        }
                    }
                    found = self.known_sheets[&node].1;
                }
                "link" => {
                    let rel = element.attr("rel").unwrap_or("").to_ascii_lowercase();
                    let mut rel = rel.split_ascii_whitespace();
                    if !rel.clone().any(|r| r == "stylesheet") || rel.any(|r| r == "alternate") || element.attr("disabled").is_some() {
                        continue;
                    }
                    gone.remove(&node);
                    let mark = hash(&[element.attr("href"), Some("")]);
                    let media = tokenize(element.attr("media").unwrap_or(""));
                    if self.known_sheets.get(&node).is_none_or(|k| k.0 != mark) {
                        let url = element.attr("href").and_then(|href| Self::resolve(&self.base, href));
                        let index = url.and_then(|url| {
                            let index = self.add_sheet(media.clone(), 0)?;
                            self.want_sheet(index, url);
                            Some(index)
                        });
                        self.known_sheets.insert(node, (mark, index));
                    }
                    if let Some(index) = self.known_sheets[&node].1 {
                        self.sheets[index].media = media;
                        found = Some(index);
                    }
                }
                "img" => self.find_image(node),
                "iframe" => inner.push(node),
                "video" | "audio" => {
                    if element.name == "video" {
                        self.find_image(node);
                    }
                    if self.media_seen.insert(node) {
                        self.media_found.push(node);
                    }
                }
                "source" if self.media_seen.insert(node) => self.media_found.extend(self.doc.node(node).parent),
                _ => {}
            }
            if let Some(index) = found {
                match self.doc.root_of(node) {
                    Document::ROOT => top.push(index),
                    root => shadows.entry(root).or_default().push(index),
                }
            }
        }
        if self.doc.has_shadows() {
            // What is selected is in the order that it is seen in.
            let first = self.doc.len();
            self.order.iter_mut().filter(|o| **o != usize::MAX).for_each(|o| *o += first);
            for (at, node) in self.doc.shown_descendants(Document::ROOT).enumerate() {
                self.order[node.0] = at;
            }
        }
        for node in gone {
            // Comes back as it was if it is put back; what has gone for good takes little room.
            if self.doc.name(node) == "style"
                && let Some((_, Some(index))) = self.known_sheets.remove(&node)
            {
                self.sheets[index].css = None;
                self.sheets[index].text = "".into();
                self.free_sheets.push(index);
            }
        }
        for (&root, made) in &self.adopted {
            let list = if root == Document::ROOT { &mut top } else { shadows.entry(root).or_default() };
            list.extend(made.iter().filter_map(|m| self.made_sheets.get(m)));
        }
        self.sync_frames(&inner);
        self.top_sheets = top;
        self.shadow_sheets = shadows.into_iter().collect();
        self.shadow_sheets.sort_unstable();
        self.restyle = true;
        if self.seen_content.replace(self.doc.content()) != Some(self.doc.content()) {
            self.stale = Stale::Layout;
        }
        if self.doc.focus().is_some_and(|n| !self.doc.is_attached(n)) {
            self.focus(None, false);
        }
        self.check_edit();
    }

    /// Finds out what an `<img>` shows, and asks for it if that is new.
    fn find_image(&mut self, node: NodeId) {
        let Some(element) = self.doc.element(node) else { return };
        let first = |list: &str| list.split_ascii_whitespace().next().map(|s| s.trim_end_matches(',').to_string());
        let source = element.attr(if element.name == "video" { "poster" } else { "src" }).map(str::to_string).filter(|s| !s.trim().is_empty()).or_else(|| first(element.attr("srcset")?));
        let Some(url) = source.and_then(|s| Self::resolve(&self.base, &s)) else {
            self.sources.remove(&node);
            return;
        };
        let open = element.attr("crossorigin").is_some() && url.scheme != "data" && !self.is_own(&url);
        let key = if open { format!("{OPEN}{url}") } else { url.to_string() };
        if self.sources.get(&node) == Some(&key) {
            return;
        }
        self.sources.insert(node, key.clone());
        self.want_picture(url, open);
        match self.images.get(&key) {
            Some(Picture::Loading) | None => {}
            Some(Picture::Failed) => self.loaded_for(node, false),
            Some(_) => self.loaded_for(node, true),
        }
    }

    fn image_arrived(&mut self, key: &str, well: bool) {
        if self.live.is_some() {
            let nodes: Vec<NodeId> = self.sources.iter().filter(|(_, k)| *k == key).map(|(&n, _)| n).collect();
            nodes.into_iter().for_each(|n| self.loaded_for(n, well));
        }
    }

    fn order_of(&self, node: NodeId) -> usize {
        self.order.get(node.0).copied().unwrap_or(usize::MAX)
    }

    fn sheet_of(&self, node: NodeId) -> Option<usize> {
        self.known_sheets.get(&node)?.1
    }

    fn add_sheet(&mut self, media: Vec<Token>, depth: usize) -> Option<usize> {
        if let Some(index) = self.free_sheets.pop() {
            self.sheets[index] = Sheet { media, css: None, imports: Vec::new(), depth, text: "".into(), own: true };
            return Some(index);
        }
        if self.sheets.len() >= MAX_SHEETS || depth > MAX_IMPORTS {
            return None;
        }
        self.sheets.push(Sheet { media, css: None, imports: Vec::new(), depth, text: "".into(), own: true });
        Some(self.sheets.len() - 1)
    }

    fn want_sheet(&mut self, index: usize, url: Url) {
        if may_load(&self.url, &url) {
            self.pending_sheets += 1;
            self.wanted.push(Wanted::Sheet(index, url));
        }
    }

    fn want_image(&mut self, url: Url) {
        self.want_picture(url, false);
    }

    fn want_picture(&mut self, url: Url, open: bool) {
        let key = if open { format!("{OPEN}{url}") } else { url.to_string() };
        if self.images.contains_key(&key) {
            return;
        }
        if self.images.len() > MAX_IMAGES {
            self.images.insert(key, Picture::Failed);
            return;
        }
        let allowed = may_load(&self.url, &url);
        self.images.insert(key, if allowed { Picture::Loading } else { Picture::Failed });
        if allowed {
            self.wanted.push(if open { Wanted::OpenImage(url) } else { Wanted::Image(url) });
        }
    }

    fn fill_sheet(&mut self, index: usize, css: &str, base: &Url) {
        self.put_sheet(index, css, parse_stylesheet(css, &|text| Self::address(base, text)), base);
    }

    fn put_sheet(&mut self, index: usize, css: &str, sheet: Stylesheet, base: &Url) {
        // Only scripts ever want to see it again.
        if self.scripting {
            self.sheets[index].text = css.into();
        }
        self.sheets[index].own = self.is_own(base) || base == &self.base;
        let depth = self.sheets[index].depth + 1;
        for import in &sheet.imports {
            let Some(url) = Url::parse(&import.url) else { continue };
            if let Some(child) = self.add_sheet(import.media.clone(), depth) {
                self.sheets[index].imports.push(child);
                self.want_sheet(child, url);
            }
        }
        self.sheets[index].css = Some(sheet);
        self.restyle = true;
    }

    /// What has to be loaded and was not handed out before.
    pub fn take_wanted(&mut self) -> Vec<Wanted> {
        self.look_after_frames();
        std::mem::take(&mut self.wanted)
    }

    pub fn receive(&mut self, loaded: Loaded) {
        match loaded {
            Loaded::Sheet(index, content) => {
                self.pending_sheets = self.pending_sheets.saturating_sub(1);
                let node = self.known_sheets.iter().find(|(_, (_, i))| *i == Some(index)).map(|(&n, _)| n);
                if let Some(node) = node {
                    self.loaded_for(node, content.is_some());
                }
                if let Some((url, css, sheet)) = content {
                    self.put_sheet(index, &css, sheet, &url);
                }
                self.advance();
            }
            Loaded::Script(number, text) => self.script_arrived(number, text),
            Loaded::Module(name, text) => self.module_arrived(&name, text),
            Loaded::Answer(number, answer) => self.answer_arrived(number, answer),
            Loaded::Document(window, number, answer) => self.document_arrived(window, number, answer),
            Loaded::Inner(page, loaded) => self.inner_arrived(page, *loaded),
            Loaded::Image(key, image) => {
                let image = image.filter(|i| self.image_memory + i.pixels.len() <= MAX_IMAGE_MEMORY);
                self.image_memory += image.as_ref().map_or(0, |i| i.pixels.len());
                self.renew(&key);
                self.image_arrived(&key, image.is_some());
                self.images.insert(key, image.map_or(Picture::Failed, |i| Picture::Ready(Rc::new(i))));
                self.stale = self.stale.max(Stale::Layout);
            }
            Loaded::Media(part) => self.media_part(part),
            Loaded::Strayed(image) => {
                if let Loaded::Image(key, _) | Loaded::Drawing(key, _) = &*image {
                    self.strayed.insert(key.clone());
                }
                self.receive(*image);
            }
            Loaded::Font(url, data) => {
                self.text.add_file(&url, data.as_deref());
                self.stale = self.stale.max(Stale::Layout);
            }
            Loaded::Drawing(key, scene) => {
                self.want_inside(&scene);
                self.renew(&key);
                self.image_arrived(&key, true);
                self.images.insert(key, Picture::Drawing(Rc::new(scene)));
                self.stale = self.stale.max(Stale::Layout);
            }
        }
    }

    /// Asks for the images in a drawing.
    fn want_inside(&mut self, scene: &Scene) {
        scene.images.iter().filter_map(|url| Url::parse(url)).for_each(|url| self.want_image(url));
    }

    /// Drawings with this image in them are not what they were. They are drawn again only if
    /// they are not the same object any more.
    fn renew(&mut self, key: &str) {
        let inside = |scene: &Rc<Scene>| scene.images.iter().any(|i| i == key);
        let files = self.images.values_mut().filter_map(|p| if let Picture::Drawing(scene) = p { Some(scene) } else { None });
        for scene in files.chain(self.drawings.values_mut()).filter(|s| inside(s)) {
            *scene = Rc::new((**scene).clone());
        }
    }

    /// Whether style sheets are still missing, so that the page would look wrong.
    pub fn is_waiting_for_styles(&self) -> bool {
        self.pending_sheets > 0
    }

    pub fn image(&self, key: &str) -> Option<Graphic> {
        match self.images.get(key) {
            Some(Picture::Ready(image)) => Some(Graphic::Pixels(image.clone())),
            Some(Picture::Drawing(scene)) => Some(Graphic::Vector(scene.clone())),
            Some(Picture::Loading | Picture::Failed) => None,
            None if key.starts_with(VIDEO) => self.media.get(&NodeId(key[VIDEO.len()..].parse().ok()?))?.picture.clone().map(Graphic::Pixels),
            None if key.starts_with(media::CONTROLS) => {
                let mut known = self.controls.borrow_mut();
                if !known.contains_key(key) {
                    // The ones from before have another time on them.
                    known.clear();
                    known.insert(key.into(), Rc::new(media::draw_controls(key)?));
                }
                known.get(key).cloned().map(Graphic::Vector)
            }
            None if key.starts_with(CANVAS) => self.canvas_picture(NodeId(key[CANVAS.len()..].parse().ok()?)).map(Graphic::Pixels),
            None => self.drawings.get(key).cloned().map(Graphic::Vector).or_else(|| fields::mark(key)),
        }
    }

    fn image_size(&self, key: &str) -> Option<ImageSize> {
        Some(match self.image(key)? {
            Graphic::Pixels(image) => ImageSize::fixed(image.width as f32, image.height as f32),
            Graphic::Vector(scene) => ImageSize { width: scene.size.0, height: scene.size.1, fixed: scene.sized },
        })
    }

    pub fn resize(&mut self, window: (f32, f32), scale: f32) {
        if (window, scale) != (self.window, self.scale) {
            (self.window, self.scale) = (window, scale);
            self.stale = Stale::Layout;
            self.restyle = true;
        }
    }

    /// The size of what the page is seen in.
    pub fn window(&self) -> (f32, f32) {
        self.window
    }

    /// For pictures, which nobody scrolls.
    pub fn hide_bars(&mut self) {
        self.no_bars = true;
        self.stale = self.stale.max(Stale::Layout);
    }

    pub fn is_stale(&self) -> bool {
        self.is_own_stale() || self.has_stale_frames()
    }

    /// The same, but for the pages inside.
    fn is_own_stale(&self) -> bool {
        self.restyle || self.seen != Some(self.doc.version()) || self.stale != Stale::Nothing || self.new_pictures
    }

    /// Works out anew whatever changed, also in the pages inside.
    pub fn update(&mut self) {
        self.update_own();
        if !self.frames.is_empty() {
            self.update_frames();
        }
    }

    fn update_own(&mut self) {
        self.update_styles();
        if self.stale >= Stale::Layout {
            self.compute_layout();
            // Other sizes can mean other styles, and those other sizes. It ends, settled or not.
            for _ in 0..4 {
                if !self.sizes_matter() {
                    break;
                }
                self.compute_layout();
            }
            self.looks_different();
        }
        if self.stale >= Stale::Drawing {
            self.paint();
        }
        self.stale = Stale::Nothing;
        self.new_pictures = false;
    }

    fn environment(&self) -> Environment {
        Environment { width: self.window.0, height: self.window.1, scale: self.scale, dark: false, still: motion::still() }
    }

    /// Notes how large containers have become. Says whether anything looks different for it.
    fn sizes_matter(&mut self) -> bool {
        let Some(tree) = self.tree.as_ref().filter(|_| self.uses_containers) else { return false };
        let mut sizes = HashMap::new();
        tree.walk(&mut |b, _| {
            let Some(node) = b.node.filter(|_| b.style.container != ContainerType::Normal) else { return };
            let width = b.rect.width - b.border.left - b.border.right - b.padding.left - b.padding.right;
            let height = b.rect.height - b.border.top - b.border.bottom - b.padding.top - b.padding.bottom;
            let height = Some(height.max(0.0)).filter(|_| b.style.container == ContainerType::Size);
            sizes.entry(node).or_insert_with(|| Container { width: width.max(0.0), height, names: b.style.container_names.clone() });
        });
        if sizes == self.containers {
            return false;
        }
        self.containers = sizes;
        // This belongs to the same moment, so nothing goes there bit by bit.
        self.motion.begin(self.moved_at, true);
        self.compute_styles_now()
    }

    /// Says whether they are not what they were.
    fn compute_styles(&mut self) -> bool {
        self.begin_motion();
        self.compute_styles_now()
    }

    fn compute_styles_now(&mut self) -> bool {
        let env = self.environment();
        fn add<'a>(sheets: &'a [Sheet], index: usize, env: &Environment, out: &mut Vec<&'a Stylesheet>) {
            let sheet = &sheets[index];
            if env.matches(&sheet.media) {
                sheet.imports.iter().for_each(|&i| add(sheets, i, env, out));
                out.extend(&sheet.css);
            }
        }
        let mut active = Vec::new();
        self.top_sheets.iter().for_each(|&i| add(&self.sheets, i, &env, &mut active));
        let mut shadows = Vec::new();
        for (root, sheets) in &self.shadow_sheets {
            let mut active = Vec::new();
            sheets.iter().for_each(|&i| add(&self.sheets, i, &env, &mut active));
            shadows.push((*root, active));
        }
        let fonts: Vec<_> = active.iter().flat_map(|s| s.fonts(&env)).cloned().collect();
        let new_fonts = self.text.set_faces(&fonts);
        let resolve = |text: &str| Self::address(&self.base, text);
        let cascade = Cascade::again(&active, env, &mut self.sorted).with_shadows(&shadows, &mut self.sorted).with_addresses(&resolve).with_containers(&self.containers);
        self.uses_hover = cascade.uses_hover();
        self.uses_containers = cascade.uses_containers();
        let styles = cascade.compute_moving(&self.doc, &self.hovered, &mut self.memory, &mut self.motion, self.styles.as_ref());
        // Moving the mouse over things that look the same under it is no reason for more work.
        let changed = self.styles.as_ref() != Some(&styles);
        self.styles = Some(styles);
        changed || new_fonts
    }

    fn compute_layout(&mut self) {
        let Some(styles) = &self.styles else { return };
        let film = |node: NodeId| self.media.get(&node).and_then(|m| m.size);
        let images = |node: NodeId| match self.sources.get(&node).and_then(|key| self.images.get(key)) {
            _ if let Some((width, height)) = film(node) => ImageState::Ready(width, height),
            Some(Picture::Loading) => ImageState::Loading,
            Some(Picture::Ready(image)) => ImageState::Ready(image.width as f32, image.height as f32),
            Some(Picture::Drawing(scene)) if scene.sized || !scene.shaped => ImageState::Ready(scene.size.0, scene.size.1),
            Some(Picture::Drawing(scene)) => ImageState::Shape(scene.size.0, scene.size.1),
            Some(Picture::Failed) | None => ImageState::Failed,
        };
        let run = |bar: bool| {
            let viewport = ((self.window.0 - if bar { BAR } else { 0.0 }).max(1.0), self.window.1.max(1.0));
            layout(&Input { doc: &self.doc, styles, text: &*self.text, images: &images, viewport })
        };
        let hides = |node: Option<NodeId>| node.and_then(|n| styles.get(n)).is_some_and(|s| s.overflow_y == Overflow::Hidden);
        let too_tall = |tree: &LayoutTree| tree.height > self.window.1 + 0.5;
        let never = self.no_bars || hides(dust_layout::window_scroller(&self.doc, styles));
        let mut bar = self.bar && !never;
        let mut tree = run(bar);
        // Room for the bar can be what makes the page need one; then it stays.
        if bar != too_tall(&tree) && !never {
            let other = run(!bar);
            if bar && too_tall(&other) {
                // Keep what we have.
            } else {
                (bar, tree) = (!bar, other);
            }
        }
        // The drawings that are part of the page, now that their sizes are known.
        let mut places = Vec::new();
        tree.walk(&mut |b, _| {
            if let Some(node) = b.node.filter(|&n| self.doc.name(n) == "svg") {
                let across = b.border.left + b.border.right + b.padding.left + b.padding.right;
                let down = b.border.top + b.border.bottom + b.padding.top + b.padding.bottom;
                places.push((node, (b.rect.width - across, b.rect.height - down)));
            }
        });
        let mut drawings = HashMap::new();
        if !places.is_empty() {
            let resolve = |text: &str| Self::address(&self.base, text);
            let reader = Reader::new(&self.doc, styles, &resolve);
            for (node, size) in places.into_iter().filter(|(_, size)| size.0 > 0.0 && size.1 > 0.0) {
                let Some(scene) = reader.scene(node, Some(size)) else { continue };
                let key = drawing_key(node);
                // One that has not changed stays the same object, and is not drawn again.
                let known = self.drawings.get(&key).filter(|old| ***old == scene).cloned();
                drawings.insert(key, known.unwrap_or_else(|| Rc::new(scene)));
            }
        }
        let mut backgrounds = Vec::new();
        let mut note = |style: &Rc<ComputedStyle>| {
            backgrounds.extend(style.background_image.iter().chain(&style.mask_image).filter_map(|i| match i {
                BackgroundImage::Url(url) if !url.is_empty() && !url.starts_with('#') && !self.images.contains_key(url) => Url::parse(url),
                _ => None,
            }));
        };
        tree.walk(&mut |b, _| {
            note(&b.style);
            b.behind.iter().for_each(&mut note);
            b.lines.iter().flat_map(|l| &l.boxes).for_each(|i| note(&i.style));
        });
        backgrounds.extend(drawings.values().flat_map(|d| &d.images).filter(|url| !self.images.contains_key(*url)).filter_map(|url| Url::parse(url)));
        self.drawings = drawings;
        self.places = tree.places();
        self.bar = bar;
        self.tree = Some(tree);
        backgrounds.into_iter().for_each(|url| self.want_image(url));
        // Laying out showed which fonts are needed.
        let mut refused = false;
        for address in self.text.take_missing() {
            match Url::parse(&address).filter(|url| self.fonts < MAX_FONTS && may_load(&self.url, url)) {
                Some(url) => {
                    self.fonts += 1;
                    self.wanted.push(Wanted::Font(url));
                }
                None => {
                    self.text.add_file(&address, None);
                    refused = true;
                }
            }
        }
        if refused {
            self.compute_layout();
        }
    }

    fn paint(&mut self) {
        let Some(tree) = &self.tree else { return };
        (self.list.width, self.list.height) = (tree.width, tree.height);
        // It may have become shorter.
        self.scroll_to(self.scroll);
        let Some(tree) = &self.tree else { return };
        let (width, height) = self.view();
        self.list = DisplayList::new(
            tree,
            &PaintInput {
                frame_of: &|node| self.frames.contains_key(&node),
                over: &|node, size| self.controls_of(node, size),
                image_of: &|node| self.media.get(&node).filter(|m| m.picture.is_some()).map(|_| format!("{VIDEO}{}", node.0)).or_else(|| self.sources.get(&node).cloned()).or_else(|| self.canvases.contains_key(&node).then(|| format!("{CANVAS}{}", node.0))).or_else(|| Some(drawing_key(node)).filter(|key| self.drawings.contains_key(key))),
                image_size: &|key| self.image_size(key),
                scrolled: &|node| self.scrolled.get(&node).copied().unwrap_or_default(),
                view: Rect::new(self.scroll.0, self.scroll.1, width, height),
                mark_of: &|node| fields::mark_of(&self.doc, node),
                order_of: &|node| self.order_of(node),
            },
        );
        // What can't be scrolled as far any more is drawn once more, where it can be.
        let ranges: Vec<_> = self.list.scrollers.iter().map(|s| (s.node, range(s.content, (s.rect.width, s.rect.height)))).collect();
        let mut moved = false;
        for (node, (x, y)) in ranges {
            if let Some(at) = self.scrolled.get_mut(&node) {
                let to = (at.0.min(x), at.1.min(y));
                moved |= *at != to;
                *at = to;
            }
        }
        if moved {
            self.paint();
        }
    }

    pub fn list(&self) -> &DisplayList {
        &self.list
    }

    pub fn title(&self) -> String {
        self.doc.title().filter(|t| !t.is_empty()).unwrap_or_else(|| self.url.to_string())
    }

    /// How large the page is, at least as large as the window.
    pub fn size(&self) -> (f32, f32) {
        (self.list.width, self.list.height)
    }

    // Scrolling

    pub fn scroll(&self) -> (f32, f32) {
        self.scroll
    }

    /// The part of the window that shows the page.
    fn view(&self) -> (f32, f32) {
        (self.window.0 - if self.bar { BAR } else { 0.0 }, self.window.1)
    }

    /// Scrolls the page, as far as that goes. Says whether it moved.
    pub fn scroll_to(&mut self, to: (f32, f32)) -> bool {
        let (x, y) = range(self.size(), self.view());
        let to = (to.0.clamp(0.0, x), to.1.clamp(0.0, y));
        let moved = std::mem::replace(&mut self.scroll, to) != to;
        if moved {
            // The view only looks at the outermost page.
            if !self.list.stuck.is_empty() || self.kin.is_some() {
                self.stale = self.stale.max(Stale::Drawing);
            }
            self.looks_different();
        }
        moved
    }

    /// Scrolls what is at a place in the window: the innermost thing there that can still move.
    pub fn scroll_at(&mut self, (x, y): (f32, f32), (dx, dy): (f32, f32)) -> bool {
        if self.scroll_inside((x, y), (dx, dy)) {
            return true;
        }
        for i in (0..self.list.scrollers.len()).rev() {
            let s = &self.list.scrollers[i];
            let node = s.node;
            if s.contains((x, y), self.scroll) {
                let at = self.scrolled.get(&node).copied().unwrap_or_default();
                if self.scroll_element(node, (at.0 + dx, at.1 + dy)) {
                    return true;
                }
            }
        }
        self.scroll_to((self.scroll.0 + dx, self.scroll.1 + dy))
    }

    pub fn scroll_element(&mut self, node: NodeId, to: (f32, f32)) -> bool {
        let Some(s) = self.list.scrollers.iter().find(|s| s.node == node) else { return false };
        let (x, y) = range(s.content, (s.rect.width, s.rect.height));
        let to = (to.0.clamp(0.0, x), to.1.clamp(0.0, y));
        let moved = self.scrolled.insert(node, to).unwrap_or_default() != to;
        if moved {
            self.stale = self.stale.max(Stale::Drawing);
            if let Some(live) = self.live.as_mut().filter(|l| !l.moved.contains(&node)) {
                live.moved.push(node);
            }
            self.looks_different();
        }
        moved
    }

    /// Where a `#name` in an address leads.
    pub fn anchor(&self, name: &str) -> Option<f32> {
        if name.is_empty() || name.eq_ignore_ascii_case("top") && self.doc.by_id(name).is_none() {
            return Some(0.0);
        }
        let node = self.doc.by_id(name).or_else(|| {
            self.doc.descendants(Document::ROOT).find(|&n| self.doc.name(n) == "a" && self.doc.attr(n, "name") == Some(name))
        })?;
        // Something without a box of its own is where the next thing is.
        let tree = self.tree.as_ref()?;
        let next = self.doc.shown_descendants(Document::ROOT).skip_while(|&n| n != node).take(100).find_map(|n| tree.rect_of(n));
        next.or_else(|| self.doc.shown_ancestors(node).find_map(|n| tree.rect_of(n))).map(|r| r.y)
    }

    pub fn bars(&self) -> Vec<Bar> {
        let mut bars = Vec::new();
        let mut add = |node: Option<NodeId>, rect: Rect, content: (f32, f32), at: (f32, f32)| {
            let (x, y) = range(content, (rect.width, rect.height));
            let thickness = if node.is_none() { BAR } else { 10.0 };
            let thumb = |length: f32, content: f32, at: f32, range: f32| {
                let size = (length * length / content).max(28.0).min(length);
                (at / range * (length - size), size)
            };
            if y > 0.5 {
                // The bar of the page has room of its own beside it.
                let left = if node.is_none() { rect.right() } else { rect.right() - thickness };
                let track = Rect::new(left, rect.y, thickness, rect.height);
                let (offset, size) = thumb(rect.height, content.1, at.1, y);
                bars.push(Bar { node, vertical: true, track, thumb: Rect::new(left, rect.y + offset, thickness, size), range: y });
            }
            if x > 0.5 {
                let track = Rect::new(rect.x, rect.bottom() - thickness, rect.width, thickness);
                let (offset, size) = thumb(rect.width, content.0, at.0, x);
                bars.push(Bar { node, vertical: false, track, thumb: Rect::new(rect.x + offset, track.y, size, thickness), range: x });
            }
        };
        // Fields of one line are scrolled by moving the cursor.
        for s in self.list.scrollers.iter().filter(|s| self.doc.name(s.node) != "input") {
            let rect = s.place(self.scroll);
            add(Some(s.node), rect, s.content, self.scrolled.get(&s.node).copied().unwrap_or_default());
        }
        if !self.no_bars {
            let (width, height) = self.view();
            add(None, Rect::new(0.0, 0.0, width, height), self.size(), self.scroll);
        }
        bars
    }

    /// Moves a bar so that its thumb begins at a place along its track.
    pub fn drag_bar(&mut self, node: Option<NodeId>, vertical: bool, thumb: f32) -> bool {
        let Some(bar) = self.bars().into_iter().find(|b| b.node == node && b.vertical == vertical) else { return false };
        let (start, room) = if vertical { (bar.track.y, bar.track.height - bar.thumb.height) } else { (bar.track.x, bar.track.width - bar.thumb.width) };
        let to = if room > 0.0 { (thumb - start) / room * bar.range } else { 0.0 };
        let at = node.map_or(self.scroll, |n| self.scrolled.get(&n).copied().unwrap_or_default());
        let to = if vertical { (at.0, to) } else { (to, at.1) };
        match node {
            Some(node) => self.scroll_element(node, to),
            None => self.scroll_to(to),
        }
    }

    // The mouse

    /// The mouse is at a place in the window, or nowhere on it. Says whether that changes the
    /// look of the page.
    pub fn hover(&mut self, at: Option<(f32, f32)>) -> bool {
        let node = at.and_then(|(x, y)| self.list.hit(x, y, self.scroll)).and_then(|h| h.node);
        let hovered: Vec<NodeId> = node.into_iter().flat_map(|n| self.doc.shown_ancestors(n)).collect();
        let inside = self.hover_frames(at);
        if hovered == self.hovered {
            return inside;
        }
        // The controls of a video are only there while the mouse is.
        let films = self.hovered.iter().chain(&hovered).any(|n| self.media.contains_key(n));
        self.hovered = hovered;
        if films {
            self.stale = self.stale.max(Stale::Drawing);
        }
        if self.uses_hover {
            self.restyle = true;
        }
        self.uses_hover || films || inside
    }

    pub fn cursor(&self, (x, y): (f32, f32)) -> dust_css::Cursor {
        use dust_css::Cursor;
        if let Some((page, at)) = self.page_at((x, y)) {
            return page.cursor(at);
        }
        match self.list.hit(x, y, self.scroll) {
            Some(hit) if hit.cursor != Cursor::Auto => hit.cursor,
            Some(hit) if hit.text.is_some() => Cursor::Text,
            _ => Cursor::Default,
        }
    }

    /// The link at a place in the window, and whether it wants a view of its own.
    pub fn link_at(&self, (x, y): (f32, f32)) -> Option<(Url, bool)> {
        if let Some((page, at)) = self.page_at((x, y)) {
            return page.link_at(at);
        }
        let node = self.list.hit(x, y, self.scroll)?.node?;
        let link = self.doc.shown_ancestors(node).find(|&n| self.doc.name(n) == "a" && self.doc.attr(n, "href").is_some())?;
        let url = self.base.join(self.doc.attr(link, "href")?.trim())?;
        let own = self.doc.attr(link, "target").is_some_and(|t| t.eq_ignore_ascii_case("_blank"));
        Some((url, own))
    }

    // Selecting text

    /// The place in the text that is closest to a place in the window.
    fn position_at(&self, (x, y): (f32, f32)) -> Option<TextPosition> {
        let mut best: Option<((f32, f32), usize, f32)> = None;
        for (i, item) in self.list.texts.iter().enumerate().filter(|(_, t)| t.node.is_some() && !t.field) {
            let r = item.place(self.scroll);
            let away = |at: f32, from: f32, to: f32| (from - at).max(at - to).max(0.0);
            let distance = (away(y, r.y, r.bottom()), away(x, r.x, r.right()));
            if best.is_none_or(|(d, ..)| distance < d) {
                best = Some((distance, i, item.inside((x, y), self.scroll).map_or(0.0, |p| p.0 - item.rect.x)));
            }
        }
        let (_, index, x) = best?;
        let item = &self.list.texts[index];
        Some((item.node?, item.start + self.text.offset_at(&item.text, &item.font, x)))
    }

    pub fn start_selection(&mut self, at: (f32, f32)) {
        self.selection = self.position_at(at).map(|p| (p, p));
    }

    pub fn extend_selection(&mut self, to: (f32, f32)) {
        if let (Some(to), Some(selection)) = (self.position_at(to), &mut self.selection) {
            selection.1 = to;
        }
    }

    pub fn select_word(&mut self, at: (f32, f32)) {
        self.selection = None;
        if self.edit.is_some() && self.press(at, false) {
            return self.select_field_word();
        }
        let Some(index) = self.list.hit(at.0, at.1, self.scroll).and_then(|h| h.text) else { return };
        let item = &self.list.texts[index];
        let (Some(node), Some((_, offset))) = (item.node, self.position_at(at)) else { return };
        let offset = offset.saturating_sub(item.start).min(item.text.len());
        let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
        let (before, after) = item.text.split_at(offset);
        let start = offset - before.chars().rev().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
        let end = offset + after.chars().take_while(|&c| is_word(c)).map(char::len_utf8).sum::<usize>();
        self.selection = Some(((node, item.start + start), (node, item.start + end)));
    }

    pub fn select_all(&mut self) {
        if self.select_field() {
            return;
        }
        let places = self.list.texts.iter().filter(|t| !t.field).filter_map(|t| Some(((t.node?, t.start), (t.node?, t.start + t.text.len()))));
        let (starts, ends): (Vec<_>, Vec<_>) = places.unzip();
        let place = |p: &TextPosition| (self.order_of(p.0), p.1);
        self.selection = starts.into_iter().min_by_key(place).zip(ends.into_iter().max_by_key(place));
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub fn selection(&self) -> Option<Selection> {
        let Some((a, b)) = self.selection else { return self.field_selection() };
        let order = |p: TextPosition| (self.order_of(p.0), p.1);
        let (start, end) = if order(a) <= order(b) { (a, b) } else { (b, a) };
        (a != b).then(|| Selection { start, end, order: (order(start).0, order(end).0) })
    }

    pub fn selected_text(&self) -> String {
        match self.field_text().filter(|_| self.selection.is_none()) {
            Some(text) => text,
            None => self.selection().map_or(String::new(), |s| self.list.selected_text(&s)),
        }
    }
}

/// How far something can be scrolled in both directions.
fn range(content: (f32, f32), window: (f32, f32)) -> (f32, f32) {
    ((content.0 - window.0).max(0.0), (content.1 - window.1).max(0.0))
}

#[cfg(test)]
mod tests;
