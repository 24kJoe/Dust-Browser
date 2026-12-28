//! The scripts of a page: when they run, what may hold them up, and how the rest of the page
//! talks with them. `dom.js` has what they can use, and `natives.rs` what that stands on.
//!
//! While scripts run, the page itself is inside of the machine that runs them, so that the
//! functions written in Rust can change it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use dust_css::Selector;
use dust_html::{Document, NodeId, parse_fragment};
use dust_js::{Env, Obj, Value, Vm, methods};
use dust_net::{Response, Url, may_load};

use super::canvas::CANVAS;
use super::fields::{Action, Visit};
use super::files::FILES;
use super::frames::FRAMES;
use super::media::MEDIA;
use super::natives::NATIVES;
use super::{Page, Wanted};

/// How much a site may keep, in bytes.
pub(super) const MAX_STORE: usize = 5 << 20;
/// How long what a script keeps with a place in the history may be, in bytes.
pub(super) const MAX_STATE: usize = 256 << 10;
/// So many times scripts may run out of time or memory before the page has to do without them.
const MAX_STOPS: u32 = 3;
const MAX_LOG: usize = 1000;
const MAX_DIALOGS: u32 = 10;
const MAX_SCRIPTS: usize = 2000;

/// Something that only the view can do.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// The second says whether it should happen in a view of its own.
    Act(Action, bool),
    Go { url: Url, replace: bool },
    Open(Url),
    Reload,
    Travel(i32),
    /// The page has another address from now on, without being another page.
    Push { url: Url, state: Rc<str>, replace: bool },
    Copy(String),
    /// Another window should go somewhere.
    Steer { window: u64, url: Url, replace: bool },
    /// The options of a `<select>` on a page should be offered.
    Menu(u64, NodeId),
    /// The same for the files of a field.
    Files(u64, NodeId),
    /// Like `Act`, but not always from the page in the window.
    Away { visit: Visit, from: Url, elsewhere: bool },
}

/// Shows a message, or asks a question if the first argument says so.
pub type Dialog = Rc<dyn Fn(bool, &str) -> bool>;

/// The mouse, as events tell about it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Mouse {
    pub at: (f32, f32),
    pub button: u8,
    pub buttons: u8,
    /// How many times it was clicked in a row.
    pub count: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// A key as events tell about it.
#[derive(Clone, Default, Debug)]
pub struct Key {
    pub name: String,
    pub code: String,
    pub number: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub repeat: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Phase {
    /// The scripts that hold up the page.
    Loading,
    /// Those that wait for all of it.
    Deferred,
    /// Only images and the like are missing.
    Content,
    Complete,
}

enum Source {
    Inline(String),
    /// The number under which its text will arrive.
    Url(usize, Url),
}

struct Job {
    node: NodeId,
    module: bool,
    source: Source,
}

pub(super) struct Live {
    pub(super) started: HashSet<NodeId>,
    /// The scripts that were in the page from the start.
    pub(super) parsed: HashSet<NodeId>,
    /// Those that a script added and that are to run in their order.
    pub(super) ordered_nodes: HashSet<NodeId>,
    blocking: VecDeque<Job>,
    deferred: VecDeque<Job>,
    ordered: VecDeque<Job>,
    free: Vec<Job>,
    texts: HashMap<usize, Option<(Url, String)>>,
    last_text: usize,
    /// The promise of the deferred module that others wait for.
    module: Option<usize>,
    missing_modules: usize,
    phase: Phase,
    pub(super) current: Option<NodeId>,
    /// What `document.write` was given, and after which node it belongs.
    written: String,
    write_after: Option<NodeId>,
    imports: HashMap<String, String>,
    pub(super) foreign: HashSet<NodeId>,
    pub(super) documents: HashSet<NodeId>,
    log: Vec<(String, String)>,
    wake: Option<Instant>,
    /// Goes up whenever something is elsewhere on the screen than before.
    pub(super) looks: u64,
    pub(super) started_at: Instant,
    pub(super) origin: f64,
    pub(super) requests: HashMap<u64, Arc<AtomicBool>>,
    pub(super) refused: Vec<(u64, String)>,
    /// Elements that something was loaded for, or could not be.
    loads: Vec<(NodeId, bool)>,
    pub(super) moved: Vec<NodeId>,
    pub(super) selectors: HashMap<String, Option<Rc<Vec<Selector>>>>,
    pub(super) ids: HashMap<String, (Option<NodeId>, u64)>,
    stops: u32,
    dialogs: u32,
    pub dialog: Option<Dialog>,
    pub(super) screen: Option<(f32, f32)>,
    pub(super) history: usize,
    pub(super) referrer: String,
    session: Store,
    slice: Option<Duration>,
    /// More scripts could run at once, but something else has its turn.
    paused: bool,
}

impl Drop for Live {
    fn drop(&mut self) {
        // Nobody waits for the answers any more.
        self.requests.values().for_each(|c| c.store(true, Ordering::Relaxed));
    }
}

/// What the sites keep, by their origins.
pub type Store = Rc<std::cell::RefCell<HashMap<String, Vec<(String, String)>>>>;

/// What the page needs to know from the view for its scripts.
#[derive(Clone, Default)]
pub struct Surroundings {
    pub dialog: Option<Dialog>,
    pub session: Store,
    pub referrer: String,
    pub history: usize,
    pub screen: Option<(f32, f32)>,
    /// How long scripts may run one after the other, before [`Page::wake_at`] is to be asked.
    pub slice: Option<Duration>,
}

pub(super) struct Host {
    page: Option<Page>,
}

/// The page that a script belongs to.
pub(super) fn page(vm: &mut Vm) -> &mut Page {
    vm.host.downcast_mut::<Host>().and_then(|h| h.page.as_mut()).expect("a page is there while its scripts run")
}

/// Calls something of `dom.js`. The first thing that is held is what it gave back.
fn hook(vm: &mut Vm, name: &str, args: &[Value]) -> Value {
    let hooks = vm.held(0);
    let key = vm.key(name);
    match vm.call_method(&hooks, key, args) {
        Ok(v) => v,
        Err(e) => {
            if vm.stopped.is_none() && name != "report" {
                hook(vm, "report", &[e]);
            }
            Value::Undefined
        }
    }
}

/// Does what was put off, and tells about what went wrong.
fn settle(vm: &mut Vm) {
    for _ in 0..100 {
        vm.run_jobs();
        let failed = vm.take_uncaught();
        if vm.stopped.is_some() || failed.is_empty() {
            break;
        }
        for (error, promise) in failed {
            match promise {
                Some(promise) => hook(vm, "rejected", &[error, promise.into()]),
                None => hook(vm, "report", &[error]),
            };
        }
    }
}

fn num(n: NodeId) -> Value {
    Value::Num(n.0 as f64)
}

/// Runs a classic script. If nothing else is running, what it has put off comes right after it,
/// while it is still the current one.
fn run(vm: &mut Vm, node: NodeId, text: &str, url: &str, alone: bool) {
    let live = page(vm).live.as_mut().unwrap();
    let before = (live.current.replace(node), live.write_after.replace(node), std::mem::take(&mut live.written));
    let result = vm.run_script(text, url, 1);
    if let Err(e) = result
        && vm.stopped.is_none()
    {
        hook(vm, "report", &[e]);
    }
    if alone {
        settle(vm);
    }
    flush_written(vm);
    let live = page(vm).live.as_mut().unwrap();
    (live.current, live.write_after, live.written) = before;
}

/// Something with scripts in it was put into the page.
pub(super) fn added(vm: &mut Vm, root: NodeId) {
    let p = page(vm);
    let found: Vec<NodeId> = p.doc.everything(root).filter(|&n| p.doc.name(n) == "script").collect();
    for node in found {
        let Some(job) = page(vm).script_job(node) else { continue };
        let live = page(vm).live.as_mut().unwrap();
        match job.source {
            Source::Inline(text) if !job.module => {
                let url = page(vm).url.to_string();
                run(vm, node, &text, &url, false);
            }
            Source::Url(..) if live.ordered_nodes.contains(&node) => live.ordered.push_back(job),
            _ => {
                live.free.push(job);
                page(vm).wake(Duration::ZERO);
            }
        }
    }
}

pub(super) fn write(vm: &mut Vm, html: &str) {
    let live = page(vm).live.as_mut().unwrap();
    if live.write_after.is_none() {
        // Real browsers would begin a new page here; nobody wants that any more.
        return page(vm).log("warning", "document.write after the page was loaded does nothing".into());
    }
    live.written.push_str(html);
    let lower = live.written.to_ascii_lowercase();
    let count = |s: &str| lower.matches(s).count();
    if lower.trim_end().ends_with('>') && count("<script") == count("</script") {
        flush_written(vm);
    }
}

fn flush_written(vm: &mut Vm) {
    let p = page(vm);
    let live = p.live.as_mut().unwrap();
    let html = std::mem::take(&mut live.written);
    let Some(mut after) = live.write_after.filter(|_| !html.is_empty()) else { return };
    if p.doc.parent(after).is_some_and(|parent| p.doc.name(parent) == "head") && !html.trim_start().starts_with("<script") && !html.trim_start().starts_with("<link") && !html.trim_start().starts_with("<style") && !html.trim_start().starts_with("<meta") {
        // What can't be in the head begins the body.
        if let Some(body) = p.doc.body() {
            let nodes = parse_fragment(&mut p.doc, &html, "body");
            let first = p.doc.children(body).first().copied();
            for &n in &nodes {
                match first {
                    Some(first) => p.doc.insert_before(body, n, first),
                    None => p.doc.append(body, n),
                }
            }
            return p.written_scripts(&nodes);
        }
    }
    let Some(parent) = p.doc.parent(after) else { return };
    let context = p.doc.name(parent).to_string();
    let nodes = parse_fragment(&mut p.doc, &html, &context);
    for &n in &nodes {
        let at = p.doc.children(parent).iter().position(|&c| c == after).map_or(0, |i| i + 1);
        match p.doc.children(parent).get(at).copied() {
            Some(next) => p.doc.insert_before(parent, n, next),
            None => p.doc.append(parent, n),
        }
        after = n;
    }
    p.live.as_mut().unwrap().write_after = Some(after);
    p.written_scripts(&nodes);
}

/// The arguments for `answered`, without the number.
pub(super) fn answer_values(vm: &mut Vm, answer: &Result<Response, String>) -> Vec<Value> {
    match answer {
        Ok(r) => {
            let headers = r.headers.iter().filter(|(k, _)| !matches!(k.as_str(), "set-cookie" | "set-cookie2")).flat_map(|(k, v)| [k.as_str().into(), v.as_str().into()]).collect();
            let headers = vm.array(headers);
            let body = vm.bytes_array(r.body.clone());
            vec![Value::Num(r.status as f64), "".into(), r.url.to_string().into(), headers.into(), body.into()]
        }
        Err(why) => {
            let headers = vm.array(Vec::new());
            vec![Value::Num(0.0), why.as_str().into(), "".into(), headers.into(), Value::Null]
        }
    }
}

/// The address that a name in an `import` means.
fn resolve_module(vm: &mut Vm, name: &str, from: &str) -> Option<String> {
    let p = page(vm);
    let live = p.live.as_ref()?;
    if let Some(url) = live.imports.get(name) {
        return Some(url.clone());
    }
    let path = ["/", "./", "../"].iter().any(|s| name.starts_with(s));
    let url = if path { Url::parse(from)?.join(name) } else { Url::parse(name) };
    if let Some(url) = url {
        let url = url.to_string();
        return Some(live.imports.get(&url).cloned().unwrap_or(url));
    }
    // The longest beginning that the page has an address for.
    let start = live.imports.keys().filter(|k| k.ends_with('/') && name.starts_with(k.as_str())).max_by_key(|k| k.len())?;
    Some(format!("{}{}", live.imports[start], &name[start.len()..]))
}

fn describe_module(vm: &mut Vm, meta: Obj, url: &str) {
    vm.put_named(meta, "url", url);
}

impl Page {
    fn live(&mut self) -> Option<&mut Live> {
        self.live.as_deref_mut()
    }

    pub fn is_live(&self) -> bool {
        self.vm.is_some()
    }

    pub(super) fn ask(&mut self, ask: Ask) {
        if !matches!(ask, Ask::Act(Action::Nothing, _)) && self.asks.len() < 100 {
            self.asks.push(ask);
        }
    }

    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    pub(super) fn log(&mut self, level: &str, mut text: String) {
        if let Some(live) = self.live()
            && live.log.len() < MAX_LOG
        {
            if text.len() > 10_000 {
                text.truncate(text.floor_char_boundary(10_000));
            }
            live.log.push((level.into(), text));
        }
    }

    /// What scripts said, with how serious it is.
    pub fn take_log(&mut self) -> Vec<(String, String)> {
        let mut log = self.live().map(|l| std::mem::take(&mut l.log)).unwrap_or_default();
        log.extend(self.frame_logs());
        log
    }

    /// Scripts want to go on after some time.
    pub(super) fn wake(&mut self, after: Duration) {
        if let Some(live) = self.live() {
            let at = Instant::now() + after;
            live.wake = Some(live.wake.map_or(at, |w| w.min(at)));
        }
    }

    /// When [`Page::run_timers`] is to be called.
    pub fn wake_at(&self) -> Option<Instant> {
        let scripts = self.vm.as_ref().and(self.live.as_ref()).and_then(|l| l.wake);
        scripts.into_iter().chain(self.motion_wake()).chain(self.media_wake()).chain(self.frames_wake()).min()
    }

    pub(super) fn may_ask(&mut self) -> Option<Dialog> {
        let live = self.live()?;
        live.dialogs += 1;
        live.dialog.clone().filter(|_| live.dialogs <= MAX_DIALOGS)
    }

    /// To be called when that was changed.
    pub(super) fn stored(&self, kind: &str) {
        if kind != "session" {
            crate::profile::changed(&self.storage_name());
        }
    }

    /// Does something with what the site keeps.
    pub(super) fn store<T>(&self, kind: &str, f: impl FnOnce(&mut Vec<(String, String)>) -> T) -> T {
        let origin = self.storage_name();
        match self.live.as_ref().filter(|_| kind == "session" || !self.limits().origin) {
            Some(live) => f(live.session.borrow_mut().entry(origin).or_default()),
            None => crate::profile::local(&origin, f),
        }
    }

    pub(super) fn move_url(&mut self, url: Url) {
        if self.base == self.url {
            self.base = url.clone();
        }
        self.url = url;
    }

    /// Scripts in here have been in the page before, and do not run (again).
    pub(super) fn mark_scripts(&mut self, root: NodeId) {
        let all: Vec<NodeId> = self.doc.everything(root).filter(|&n| self.doc.name(n) == "script").collect();
        if let Some(live) = self.live() {
            live.started.extend(all);
        }
    }

    /// Those that `document.write` added hold up the page like all others.
    fn written_scripts(&mut self, nodes: &[NodeId]) {
        let mut jobs = Vec::new();
        for &root in nodes {
            let found: Vec<NodeId> = self.doc.everything(root).filter(|&n| self.doc.name(n) == "script").collect();
            jobs.extend(found.into_iter().filter_map(|n| self.script_job(n)));
        }
        if let Some(live) = self.live() {
            jobs.into_iter().rev().for_each(|j| live.blocking.push_front(j));
        }
    }

    // Beginning

    /// Whether anything on the page would run.
    fn has_scripts(&self) -> bool {
        self.doc.everything(Document::ROOT).filter_map(|n| self.doc.element(n)).any(|e| {
            matches!(e.name.as_str(), "script" | "video" | "audio") || e.attrs.iter().any(|(k, v)| k.starts_with("on") || k == "href" && v.trim_start().get(..11).is_some_and(|s| s.eq_ignore_ascii_case("javascript:")))
        })
    }

    /// Begins to run the scripts of the page. To be called once.
    pub fn start_scripts(&mut self, around: Surroundings) {
        self.around = Some(around.clone());
        self.start(around);
        self.look_after_frames();
    }

    fn start(&mut self, around: Surroundings) {
        if !self.scripting || self.vm.is_some() || !self.has_scripts() {
            return;
        }
        let env = Env { offset: crate::system::offset, time_zone: crate::system::time_zone(), ..Env::default() };
        let origin = (env.now)();
        self.live = Some(Box::new(Live {
            started: HashSet::new(),
            parsed: HashSet::new(),
            ordered_nodes: HashSet::new(),
            blocking: VecDeque::new(),
            deferred: VecDeque::new(),
            ordered: VecDeque::new(),
            free: Vec::new(),
            texts: HashMap::new(),
            last_text: 0,
            module: None,
            missing_modules: 0,
            phase: Phase::Loading,
            current: None,
            written: String::new(),
            write_after: None,
            imports: HashMap::new(),
            foreign: HashSet::new(),
            documents: HashSet::new(),
            log: Vec::new(),
            wake: None,
            looks: 0,
            started_at: Instant::now(),
            origin,
            requests: HashMap::new(),
            refused: Vec::new(),
            loads: Vec::new(),
            moved: Vec::new(),
            selectors: HashMap::new(),
            ids: HashMap::new(),
            stops: 0,
            dialogs: 0,
            dialog: around.dialog,
            screen: around.screen,
            history: around.history,
            referrer: around.referrer,
            session: around.session,
            slice: around.slice,
            paused: false,
        }));
        let mut vm = Vm::new(env, Box::new(Host { page: None }));
        vm.set_module_loader(resolve_module, describe_module);
        self.vm = Some(Box::new(vm));
        self.work(|vm| {
            let natives = vm.object();
            let at = vm.hold(natives.into());
            methods(vm, natives, NATIVES);
            methods(vm, natives, CANVAS);
            methods(vm, natives, MEDIA);
            methods(vm, natives, FRAMES);
            methods(vm, natives, FILES);
            let hooks = vm.run_script(include_str!("dom.js"), "native", 1).and_then(|f| vm.call(&f, &Value::Undefined, &[natives.into()]));
            vm.release(at);
            match hooks {
                Ok(hooks) => assert_eq!(vm.hold(hooks), 0),
                Err(e) => panic!("dom.js: {}", vm.error_text(&e)),
            }
        });
        let scripts: Vec<NodeId> = self.doc.everything(Document::ROOT).filter(|&n| self.doc.name(n) == "script").collect();
        self.live().unwrap().parsed.extend(&scripts);
        for node in scripts {
            let waits = |p: &Page, name: &str| p.doc.attr(node, name).is_some();
            let (is_async, defer) = (waits(self, "async"), waits(self, "defer"));
            let Some(job) = self.script_job(node) else { continue };
            let live = self.live().unwrap();
            let from_far = matches!(job.source, Source::Url(..));
            if is_async && (from_far || job.module) {
                live.free.push(job);
            } else if job.module || defer && from_far {
                live.deferred.push_back(job);
            } else {
                live.blocking.push_back(job);
            }
        }
        self.advance();
    }

    /// What there is to run for a `<script>`, and only once.
    fn script_job(&mut self, node: NodeId) -> Option<Job> {
        let element = self.doc.element(node)?;
        let live = self.live.as_mut()?;
        if live.started.contains(&node) || live.started.len() > MAX_SCRIPTS {
            return None;
        }
        let kind = element.attr("type").or(element.attr("language").filter(|l| !l.is_empty())).unwrap_or("").trim().to_ascii_lowercase();
        let source = element.attr("src").map(str::to_string);
        let text = self.doc.text_content(node);
        if source.is_none() && text.trim().is_empty() {
            return None;
        }
        live.started.insert(node);
        let module = kind == "module";
        if kind == "importmap" {
            self.read_imports(&text);
            return None;
        }
        let script = kind.split(';').next().unwrap_or("").trim_end();
        let is_script = script.is_empty() || module || matches!(script, "text/javascript" | "application/javascript" | "application/x-javascript" | "text/ecmascript" | "application/ecmascript" | "text/jscript" | "text/x-javascript") || script.starts_with("javascript");
        if !is_script || !module && self.doc.attr(node, "nomodule").is_some() {
            return None;
        }
        let Some(source) = source else { return Some(Job { node, module, source: Source::Inline(text) }) };
        let url = Self::resolve(&self.base, &source).filter(|u| may_load(&self.url, u));
        let Some(url) = url else {
            self.loaded_for(node, false);
            return None;
        };
        let live = self.live.as_mut()?;
        live.last_text += 1;
        let number = live.last_text;
        if !module {
            self.wanted.push(Wanted::Script(number, url.clone()));
        }
        Some(Job { node, module, source: Source::Url(number, url) })
    }

    fn read_imports(&mut self, text: &str) {
        let base = self.base.clone();
        let mut found = Vec::new();
        self.peek(|vm| {
            let text = text.into();
            let Ok(map) = vm.parse_json(&text) else { return };
            let Some(map) = map.as_obj() else { return };
            let Ok(Value::Obj(imports)) = vm.get_named(map, "imports") else { return };
            for key in vm.listed_keys(imports).unwrap_or_default() {
                let name = vm.key_value(key);
                let (Ok(name), Ok(Value::Str(url))) = (vm.to_text(&name), vm.get_obj(imports, key)) else { continue };
                found.push((name, url.to_string()));
            }
        });
        for (name, url) in found {
            let Some(url) = base.join(&url) else { continue };
            let name = if name.starts_with(['/', '.']) { base.join(&name).map_or(name, |u| u.to_string()) } else { name };
            if let Some(live) = self.live() {
                live.imports.entry(name).or_insert(url.to_string());
            }
        }
    }

    // Running

    /// Without giving the page away. Only for what does not call scripts, and may be called
    /// while the machine is in use, when nothing happens.
    fn peek(&mut self, f: impl FnOnce(&mut Vm)) {
        if let Some(vm) = &mut self.vm {
            f(vm);
        }
    }

    /// Hands the page to the machine, and lets it work.
    pub(super) fn work<T>(&mut self, f: impl FnOnce(&mut Vm) -> T) -> Option<T> {
        let mut vm = self.vm.take()?;
        let empty = Page::empty(self.text.clone());
        let own = std::mem::replace(self, empty);
        vm.host.downcast_mut::<Host>().unwrap().page = Some(own);
        vm.begin();
        let result = f(&mut vm);
        settle(&mut vm);
        let mut modules = Vec::new();
        for url in vm.wanted_modules() {
            let from = page(&mut vm).url.clone();
            match Url::parse(&url).filter(|u| may_load(&from, u)) {
                Some(address) => modules.push(Wanted::Module(url, address)),
                None => {
                    vm.module_loaded(&url, Err("the address is not allowed here"));
                    settle(&mut vm);
                }
            }
        }
        *self = vm.host.downcast_mut::<Host>().unwrap().page.take().unwrap();
        let live = self.live.as_mut().unwrap();
        live.missing_modules += modules.len();
        self.wanted.append(&mut modules);
        if let Some(why) = vm.stopped.take() {
            live.stops += 1;
            let gone = live.stops >= MAX_STOPS;
            self.log("error", if gone { format!("{why} The scripts of this page have been turned off.") } else { why });
            if gone {
                // Everything that waits for them must go on without.
                let live = self.live.as_mut().unwrap();
                live.wake = None;
                live.phase = Phase::Complete;
                (live.blocking, live.deferred, live.ordered, live.free) = Default::default();
                return Some(result);
            }
        }
        self.vm = Some(vm);
        Some(result)
    }

    /// Calls something of `dom.js`.
    pub(super) fn hook(&mut self, name: &str, args: &[Value]) -> Value {
        self.work(|vm| hook(vm, name, args)).unwrap_or(Value::Undefined)
    }

    fn hook_true(&mut self, name: &str, args: &[Value]) -> bool {
        matches!(self.hook(name, args), Value::Bool(true))
    }

    /// Runs the scripts whose turn it is.
    pub fn advance(&mut self) {
        enum Step {
            Run(fn(&mut Live) -> Job),
            Free(usize),
            Phase(Phase),
            Wait,
        }
        let (start, mut ran) = (Instant::now(), false);
        while self.vm.is_some() {
            self.sync();
            let live = self.live.as_mut().unwrap();
            live.paused = false;
            let late = ran && live.slice.is_some_and(|s| start.elapsed() >= s);
            let styled = self.pending_sheets == 0;
            let settled = self.live.as_ref().and_then(|l| l.module).map(|at| {
                let promise = self.vm.as_ref().unwrap().held(at).as_obj().unwrap();
                self.vm.as_ref().unwrap().outcome(promise).is_some()
            });
            let live = self.live.as_mut().unwrap();
            if settled == Some(true) || settled == Some(false) && live.missing_modules == 0 {
                // One that waits for something else at its top does not hold up the rest.
                let at = live.module.take().unwrap();
                self.vm.as_mut().unwrap().release(at);
            }
            let live = self.live.as_mut().unwrap();
            let ready = |texts: &HashMap<usize, Option<(Url, String)>>, j: &Job| match j.source {
                Source::Url(n, _) => j.module || texts.contains_key(&n),
                Source::Inline(_) => true,
            };
            let step = if let Some(i) = live.free.iter().position(|j| ready(&live.texts, j)) {
                Step::Free(i)
            } else if live.ordered.front().is_some_and(|j| ready(&live.texts, j)) {
                Step::Run(|l| l.ordered.pop_front().unwrap())
            } else if let Some(first) = live.blocking.front() {
                if styled && ready(&live.texts, first) { Step::Run(|l| l.blocking.pop_front().unwrap()) } else { Step::Wait }
            } else if live.phase == Phase::Loading {
                Step::Phase(Phase::Deferred)
            } else if live.module.is_some() {
                Step::Wait
            } else if let Some(first) = live.deferred.front() {
                if styled && ready(&live.texts, first) { Step::Run(|l| l.deferred.pop_front().unwrap()) } else { Step::Wait }
            } else if live.phase == Phase::Deferred {
                Step::Phase(Phase::Content)
            } else {
                Step::Wait
            };
            ran |= matches!(step, Step::Run(_) | Step::Free(_));
            match step {
                Step::Wait => break,
                Step::Run(_) | Step::Free(_) if late => {
                    live.paused = true;
                    self.wake(Duration::ZERO);
                    break;
                }
                Step::Run(next) => {
                    let job = next(live);
                    self.run_job(job);
                }
                Step::Free(i) => {
                    let job = live.free.remove(i);
                    self.run_job(job);
                }
                Step::Phase(phase) => {
                    live.phase = phase;
                    if phase == Phase::Deferred { self.hook("state", &["interactive".into()]) } else { self.hook("content", &[]) };
                }
            }
        }
    }

    fn run_job(&mut self, job: Job) {
        let here = self.url.to_string();
        let node = job.node;
        if job.module {
            let holds_up = self.live.as_ref().unwrap().phase < Phase::Content && self.doc.attr(node, "async").is_none() && self.live.as_ref().unwrap().parsed.contains(&node);
            let promise = self.work(|vm| {
                let promise = match &job.source {
                    Source::Inline(text) => vm.run_inline_module(&here, text, 1),
                    Source::Url(_, url) => vm.run_module(&url.to_string()),
                };
                vm.hold(promise.into())
            });
            let Some((at, vm)) = promise.zip(self.vm.as_mut()) else { return };
            if holds_up {
                self.live.as_mut().unwrap().module = Some(at);
            } else {
                vm.release(at);
            }
            if matches!(job.source, Source::Url(..)) {
                self.loaded_for(node, true);
            }
            return;
        }
        match job.source {
            Source::Inline(text) => drop(self.work(|vm| run(vm, node, &text, &here, true))),
            Source::Url(number, _) => {
                let text = self.live.as_mut().unwrap().texts.remove(&number).flatten();
                let there = text.is_some();
                if let Some((url, text)) = text {
                    self.work(|vm| run(vm, node, &text, &url.to_string(), true));
                }
                self.hook("loaded", &[num(node), there.into()]);
            }
        }
    }

    /// The text of a script arrived, or did not.
    pub(super) fn script_arrived(&mut self, number: usize, text: Option<(Url, String)>) {
        if let Some(live) = self.live() {
            live.texts.insert(number, text);
        }
        self.advance();
    }

    pub(super) fn module_arrived(&mut self, url: &str, text: Result<String, String>) {
        if let Some(live) = self.live() {
            live.missing_modules = live.missing_modules.saturating_sub(1);
        }
        self.work(|vm| vm.module_loaded(url, text.as_deref().map_err(|e| e.as_str())));
        self.advance();
    }

    pub(super) fn answer_arrived(&mut self, number: u64, answer: Result<Response, String>) {
        let known = self.live().is_some_and(|l| l.requests.remove(&number).is_some());
        if known {
            self.answer(number, answer);
        }
    }

    fn answer(&mut self, number: u64, answer: Result<Response, String>) {
        self.work(|vm| {
            let mut args = vec![Value::Num(number as f64)];
            args.extend(answer_values(vm, &answer));
            hook(vm, "answered", &args);
        });
    }

    /// An image, a script or a style sheet of an element is there, or can't be.
    pub(super) fn loaded_for(&mut self, node: NodeId, well: bool) {
        if let Some(live) = self.live() {
            live.loads.push((node, well));
            self.wake(Duration::ZERO);
        }
    }

    fn tell_loads(&mut self) {
        for (node, well) in self.live().map(|l| std::mem::take(&mut l.loads)).unwrap_or_default() {
            self.hook("loaded", &[num(node), well.into()]);
        }
    }

    /// Does what is due by now.
    pub fn run_timers(&mut self) {
        self.animate();
        self.look_after_media();
        self.run_frames();
        let Some(live) = self.live.as_mut().filter(|l| l.wake.is_some_and(|w| w <= Instant::now())) else { return };
        live.wake = None;
        for (number, why) in std::mem::take(&mut live.refused) {
            self.answer(number, Err(why));
        }
        self.tell_loads();
        self.hook("tick", &[]);
        while self.hook_true("next", &[]) {}
        self.advance();
    }

    /// Whether scripts that are there have yet to run.
    pub fn is_paused(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.paused)
    }

    /// Whether scripts that hold up the page may still change what is first seen of it.
    pub fn is_waiting_for_scripts(&self) -> bool {
        let head = self.live.as_ref().and_then(|l| l.blocking.front()).and_then(|j| self.doc.node(j.node).parent);
        head.is_some_and(|n| self.doc.name(n) == "head")
    }

    /// Everything that was asked for is there. Tells scripts so the first time.
    pub fn finish_loading(&mut self) {
        self.look_after_frames();
        if !self.is_whole() {
            return;
        }
        self.advance();
        if self.vm.is_none() || self.live.as_ref().is_none_or(|l| l.phase != Phase::Content) {
            return;
        }
        self.tell_loads();
        if let Some(live) = self.live() {
            live.phase = Phase::Complete;
            self.hook("state", &["complete".into()]);
        }
    }

    /// The page is about to go away.
    pub fn leave(&mut self) {
        self.leave_frames();
        self.hook("leave", &[]);
    }

    // What people do

    /// The focus may be elsewhere now.
    pub fn tell_focus(&mut self) {
        if self.vm.is_some() {
            self.hook("refocus", &[]);
        }
    }

    /// The element at a place in the window.
    pub fn element_at(&self, at: (f32, f32)) -> Option<NodeId> {
        let node = self.list.hit(at.0, at.1, self.scroll).and_then(|h| h.node);
        node.and_then(|n| self.doc.shown_ancestors(n).find(|&n| self.doc.element(n).is_some())).or(self.doc.html())
    }

    fn mouse_value(&mut self, m: &Mouse) -> Value {
        let list = vec![
            Value::Num(m.at.0 as f64),
            Value::Num(m.at.1 as f64),
            Value::Num(m.button as f64),
            Value::Num(m.buttons as f64),
            Value::Num(m.count as f64),
            m.ctrl.into(),
            m.shift.into(),
            m.alt.into(),
        ];
        self.vm.as_mut().map_or(Value::Undefined, |vm| vm.array(list).into())
    }

    /// Tells scripts about the mouse: `move`, `down`, `up`, or the name of an event such as
    /// `dblclick`. Says whether they want nothing else to happen.
    pub fn tell_mouse(&mut self, what: &str, m: &Mouse) -> bool {
        if self.vm.is_none() {
            return false;
        }
        self.update();
        let node = self.element_at(m.at).map_or(Value::Num(-1.0), num);
        let mouse = self.mouse_value(m);
        match what {
            "move" | "down" | "up" => self.hook_true(what, &[node, mouse]),
            _ => self.hook_true("mouse", &[what.into(), node, mouse]),
        }
    }

    /// The mouse is not over the page any more.
    pub fn tell_leave(&mut self) {
        if self.vm.is_some() {
            let mouse = self.mouse_value(&Mouse::default());
            self.hook("move", &[Value::Num(-1.0), mouse]);
        }
    }

    /// A click, with all that comes of it.
    pub fn tell_click(&mut self, m: &Mouse, elsewhere: bool) {
        self.update();
        let node = self.element_at(m.at).map_or(Value::Num(-1.0), num);
        let mouse = self.mouse_value(m);
        self.hook("click", &[node, mouse, elsewhere.into()]);
    }

    pub fn tell_wheel(&mut self, m: &Mouse, by: (f32, f32)) -> bool {
        if self.vm.is_none() {
            return false;
        }
        let node = self.element_at(m.at).map_or(Value::Num(-1.0), num);
        let mouse = self.mouse_value(m);
        self.hook_true("wheel", &[node, mouse, Value::Num(by.0 as f64), Value::Num(by.1 as f64)])
    }

    /// `keydown`, `keypress` or `keyup`. Says whether scripts want nothing else to happen.
    pub fn tell_key(&mut self, what: &str, k: &Key) -> bool {
        self.vm.is_some()
            && self.hook_true("key", &[what.into(), k.name.as_str().into(), k.code.as_str().into(), Value::Num(k.number as f64), k.ctrl.into(), k.shift.into(), k.alt.into(), k.repeat.into()])
    }

    /// Changes the field with the focus, and tells scripts before and after.
    pub fn edit_with(&mut self, data: Option<&str>, kind: &str, change: impl FnOnce(&mut Page) -> bool) -> bool {
        let field = self.doc.focus().filter(|_| self.vm.is_some() && self.is_editing());
        let Some(field) = field else { return change(self) };
        let data = data.map_or(Value::Null, Value::from);
        let args = [num(field), data, kind.into()];
        if self.hook_true("typing", &args) || self.doc.focus() != Some(field) {
            return true;
        }
        let before = self.doc.value(field);
        let done = change(self);
        if self.doc.value(field) != before {
            self.hook("typed", &args);
        }
        done
    }

    /// Someone chose something in a menu or a group.
    pub(super) fn tell_choice(&mut self, node: NodeId) {
        let node = self.doc.ancestors(node).find(|&n| self.doc.name(n) == "select").unwrap_or(node);
        if self.vm.is_some() {
            self.hook("chosen", &[num(node)]);
        }
    }

    /// The page has another address, but is the same page.
    pub fn moved_to(&mut self, url: Url, state: Option<&str>, popped: bool) {
        let old = self.url.clone();
        self.move_url(url);
        if self.vm.is_none() {
            return;
        }
        if popped {
            self.hook("popped", &[state.unwrap_or("null").into()]);
        }
        if old.fragment != self.url.fragment {
            self.hook("hash", &[old.to_string().into()]);
        }
    }

    pub fn set_history(&mut self, length: usize) {
        if let Some(live) = self.live() {
            live.history = length;
        }
    }

    /// The page looks different or is scrolled elsewhere; some scripts want to know.
    pub(super) fn looks_different(&mut self) {
        if let Some(live) = &mut self.live {
            live.looks += 1;
        }
        self.wake(Duration::ZERO);
    }
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
