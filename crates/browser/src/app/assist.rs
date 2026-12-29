//! The assistant beside the page, and the list of what each tab takes of the computer.

use super::*;
use crate::{events::{AssistCommand, tell_from_afar}, seal, web::{Place, Web}};
use browser_core::{assistant::{self, End, Page, Reading, Turn, Who}, talks::{Line, Note, Talks}};
use serde_json::Value;
use std::sync::{Arc, LazyLock, atomic::{AtomicBool, Ordering}};

/// What was said in one window. It lives as long as the window. What is kept of it is in `Talks`.
#[derive(Default)]
pub(super) struct Talk {
    turns: Vec<Turn>,
    /// The answer that is coming: its number, how to stop it, and what came so far.
    coming: Option<Coming>,
    /// The page that went along with the last question.
    along: Option<Note>,
    /// Its number among those that are kept.
    kept: Option<u64>,
}

struct Coming {
    number: u64,
    stop: Arc<AtomicBool>,
    got: String,
    /// The one free question, without an account.
    trial: bool,
}

/// Whatever ends a conversation also ends the answer that is on its way.
impl Drop for Coming {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// How much of the processor each process had, to tell how busy it is.
#[derive(Default)]
pub(super) struct Busy {
    at: Option<Instant>,
    times: HashMap<u32, u64>,
}

/// Where a model on this computer answers.
const HERE: Place = Place { host: "127.0.0.1", port: 11434, secure: false };
const CLAUDE: Place = Place { host: "api.anthropic.com", port: 443, secure: true };
const VERSION: &str = "2026-10-21";

const TALKS: &str = "talks.dat";

fn address_of(site: assistant::Site) -> Option<Url> {
    Url::parse(&match window::test_setting("BROWSER_TEST_BESIDE") {
        Some(port) => format!("http://127.0.0.1:{port}/second?{site:?}"),
        None => site.address().to_owned(),
    }).ok()
}

/// The website of this Dust, which asks the free services.
static DUST: LazyLock<(String, u16, bool)> = LazyLock::new(|| {
    let site = Url::parse(crate::update::SITE).ok();
    let part = |f: fn(&Url) -> Option<String>| site.as_ref().and_then(f).unwrap_or_default();
    (part(|u| u.host_str().map(str::to_owned)), site.as_ref().and_then(Url::port_or_known_default).unwrap_or(443), site.as_ref().is_none_or(|u| u.scheme() == "https"))
});

/// The tests have an answerer of their own.
pub(super) fn place(who: Who) -> Place<'static> {
    match window::test_setting("BROWSER_TEST_ASSISTANT") {
        Some(port) => Place { host: "127.0.0.1", port: port as u16, secure: false },
        None => match who {
            Who::Dust => Place { host: &DUST.0, port: DUST.1, secure: DUST.2 },
            Who::Claude => CLAUDE,
            Who::Here => HERE,
        },
    }
}

/// Runs beside the program and tells every part of the answer as it comes.
fn answer(to: isize, window: WindowId, number: u64, who: Who, headers: &str, body: &str, stop: &AtomicBool) {
    let say = |part: String| tell_from_afar(to, Distant::Assist { window, number, part, end: None });
    let mut reading = Reading::new(who);
    let path = match who { Who::Dust => "/api/v1/ai/chat", Who::Claude => "/v1/messages", Who::Here => "/api/chat" };
    let end = match Web::new(180_000).and_then(|web| web.stream(&place(who), path, headers, body.as_bytes(), |bytes| {
        let words = reading.hear(bytes);
        if !words.is_empty() { say(words); }
        !stop.load(Ordering::Relaxed)
    })) {
        _ if stop.load(Ordering::Relaxed) => End::Stopped,
        Ok(200) => reading.end(),
        Ok(status) => End::of_status(status),
        Err(_) => End::Offline,
    };
    tell_from_afar(to, Distant::Assist { window, number, part: String::new(), end: Some(end) });
}

fn read_pdf(file: Vec<u8>, window: WindowId, number: u64, text: String, title: String, url: String, who: Who) {
    let to = dispatcher().0 as isize;
    crate::pdf::read(file, move |words| {
        let page = Page::new(&title, &url, &words, who).unwrap_or_else(|| Page::without_words(&title, &url, None, who));
        tell_from_afar(to, Distant::PdfRead { window, number, text, page });
    });
}

impl App {
    pub(super) fn assistant_state(&self) -> Value {
        let a = &self.assistant;
        json!({ "site": crate::update::SITE, "on": a.on(), "who": a.who(), "model": a.model(), "models": assistant::MODELS, "here": a.here(), "key": a.key().is_some(), "beside": a.site(), "claude_key": a.has_claude_key(), "trial": self.has_trial(), "skills": a.skills(), "keeps": a.keeps() })
    }

    pub(super) fn assist(&mut self, id: WindowId, command: AssistCommand) {
        let saved = match command {
            AssistCommand::On { on } => {
                let saved = self.assistant.set_on(on);
                // Off means off: its button, its panel and whatever is on its way go too.
                self.look.pin("assistant", on);
                let look = self.look.save(&self.data_dir);
                self.check(look);
                if !on {
                    self.forget_talks();
                    for w in self.windows.iter_mut().filter(|w| w.panel == Some(Panel::Assistant)) {
                        w.panel = None;
                    }
                }
                saved
            }
            AssistCommand::Who { who } => {
                // What was said to a model on this computer must not go to Claude with the next question.
                if who != self.assistant.who() {
                    self.forget_talks();
                }
                self.assistant.set_who(who)
            }
            AssistCommand::Site { site } => {
                if !self.assistant.on() {
                    self.assist(id, AssistCommand::On { on: true });
                }
                self.assistant.set_site(site)
            }
            AssistCommand::Beside { stay } => return self.show_beside(id, stay),
            AssistCommand::Model { model } => self.assistant.set_model(&model),
            AssistCommand::Here { model } => self.assistant.set_here(&model),
            AssistCommand::Key { key } if self.assistant.who() == Who::Dust => {
                use crate::events::AccountCommand::*;
                return self.account_command(id, if key.trim().is_empty() { Disconnect } else { Key { key } });
            }
            AssistCommand::Key { key } => {
                let key = key.trim();
                // It becomes part of a line of the request, so nothing in it may begin another one.
                if !key.is_empty() && (key.len() > 300 || !key.chars().all(|c| c.is_ascii_graphic())) {
                    return self.notice(id, "This doesn't look like a key.");
                }
                let sealed = if key.is_empty() { None } else { seal::seal(key) };
                if !key.is_empty() && sealed.is_none() {
                    return self.notice(id, "Windows couldn't seal the key, so it wasn't kept.");
                }
                self.assistant.set_key(sealed)
            }
            AssistCommand::Skill { old, name, text } => match self.assistant.put_skill(old.as_deref(), &assistant::Skill { name, text }) {
                Ok(true) => Ok(()),
                Ok(false) => return self.notice(id, "A skill needs a name of its own and a request."),
                Err(e) => Err(e),
            },
            AssistCommand::DropSkill { name } => self.assistant.drop_skill(&name),
            AssistCommand::Look => return self.look_for_models(id),
            AssistCommand::Ask { text, page } => return self.ask_assistant(id, &text, page),
            AssistCommand::Stop => {
                if let Some(coming) = self.talks.get(&id).and_then(|t| t.coming.as_ref()) {
                    coming.stop.store(true, Ordering::Relaxed);
                }
                return;
            }
            AssistCommand::Forget => { self.talks.remove(&id); return }
            AssistCommand::Talks => return self.send_talks(id),
            AssistCommand::OpenTalk { talk } => return self.open_talk(id, talk),
            AssistCommand::DropTalk { talk } => {
                self.kept_talks().remove(talk);
                self.save_talks();
                self.leave_talks(|kept| kept == talk);
                return self.send_talks(id);
            }
            AssistCommand::DropTalks => {
                let Some(hwnd) = self.window(id).map(|w| w.hwnd) else { return };
                if self.ask(hwnd, "Delete all conversations? This can't be undone.", "Delete all") {
                    self.clear_talks(0);
                    self.send_talks(id);
                }
                return;
            }
            AssistCommand::Keep { on } => self.assistant.set_keeps(on),
            AssistCommand::Panel { who } => {
                let beside = self.windows.iter().find(|w| w.id == id).and_then(|w| self.helper_tab(w));
                self.assist(id, AssistCommand::On { on: true });
                self.assist(id, AssistCommand::Who { who });
                if let Some(tab) = beside {
                    self.close_tab(tab);
                }
                return self.set_panel(id, Some(Panel::Assistant));
            }
        };
        self.check(saved);
    }

    /// The tab of the assistant that opened beside the page.
    /// It is known by its number, and after a restart by its address. Signing in may lead elsewhere for a while.
    pub(super) fn helper_tab(&self, w: &Window) -> Option<TabId> {
        let url = address_of(self.assistant.site().filter(|_| self.assistant.on())?)?;
        let is_it = |t: &Tab| t.page().is_some_and(|u| u.host_str() == url.host_str() && u.port() == url.port() && (u.query() == url.query() || url.query().is_none()));
        w.tabs.iter().find(|t| w.helper.is_some_and(|(h, _)| h == t.id)).or_else(|| w.split().and_then(|s| w.tabs.iter().find(|t| s.has(t.id) && is_it(t)))).map(|t| t.id)
    }

    // The conversations from before

    /// Windows seals them for this account, like the passwords.
    fn kept_talks(&mut self) -> &mut Talks {
        let path = self.data_dir.join(TALKS);
        self.kept_talks.get_or_insert_with(|| {
            let Ok(sealed) = std::fs::read_to_string(&path) else { return Talks::default() };
            seal::open(sealed.trim()).and_then(|text| Talks::from_text(&text)).unwrap_or_else(|| {
                // Not readable here, for example from another computer. It is set aside instead of written over.
                let _ = std::fs::rename(&path, path.with_extension("bad"));
                Talks::default()
            })
        })
    }

    fn save_talks(&mut self) {
        let path = self.data_dir.join(TALKS);
        let talks = self.kept_talks();
        let saved = if talks.all().is_empty() {
            std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
        } else {
            match seal::seal(&talks.to_text()) {
                Some(sealed) => {
                    let temp = path.with_extension("tmp");
                    std::fs::write(&temp, sealed).and_then(|()| std::fs::rename(&temp, &path))
                }
                None => Err(std::io::Error::other("Windows couldn't seal the conversations.")),
            }
        };
        self.check(saved);
    }

    /// Those from this time on go, also from the windows where they are open.
    pub(super) fn clear_talks(&mut self, since: u64) {
        self.kept_talks().clear_since(since);
        self.save_talks();
        let left: Vec<u64> = self.kept_talks().all().iter().map(|t| t.id).collect();
        self.leave_talks(|kept| !left.contains(&kept));
    }

    fn leave_talks(&mut self, gone: impl Fn(u64) -> bool) {
        let windows: Vec<WindowId> = self.talks.iter().filter(|(_, t)| t.kept.is_some_and(&gone)).map(|(id, _)| *id).collect();
        for id in windows {
            self.talks.remove(&id);
            if let Some(w) = self.window(id) {
                w.send(&json!({ "type": "assist_forgotten" }));
            }
        }
    }

    /// A private window neither keeps conversations nor shows the others, and a guest has none.
    fn may_keep(&self, id: WindowId) -> bool {
        !self.is_guest() && self.windows.iter().any(|w| w.id == id && !w.private)
    }

    fn send_talks(&mut self, id: WindowId) {
        let list: Vec<Value> = if self.may_keep(id) { self.kept_talks().all().iter().map(|t| json!({ "id": t.id, "at": t.at, "who": t.who, "title": t.title(), "page": t.page() })).collect() } else { Vec::new() };
        if let Some(w) = self.window(id) {
            w.send(&json!({ "type": "assist_talks", "list": list }));
        }
    }

    /// Goes on with one from before, with whoever answered then: what one was told is not sent to another.
    fn open_talk(&mut self, id: WindowId, talk: u64) {
        if !self.may_keep(id) || !self.assistant.on() {
            return;
        }
        let Some(old) = self.kept_talks().get(talk).cloned() else { return };
        // Without the key from before nobody is there to go on with. It can still be read.
        let who = if old.who == Who::Claude && !self.assistant.has_claude_key() { self.assistant.who() } else { old.who };
        if who != self.assistant.who() || self.assistant.site().is_some() {
            self.assist(id, AssistCommand::Who { who });
        }
        let goes_on = who == old.who;
        self.talks.insert(id, Talk { turns: if goes_on { old.turns() } else { Vec::new() }, coming: None, along: None, kept: goes_on.then_some(talk) });
        if let Some(w) = self.window(id) {
            w.send(&json!({ "type": "assist_opened", "lines": old.lines }));
        }
    }

    /// Shows the chosen assistant beside the page, as a tab like any other, or closes it again.
    fn show_beside(&mut self, id: WindowId, stay: bool) {
        let Some(site) = self.assistant.site().filter(|_| self.assistant.on()) else { return };
        let Some(url) = address_of(site) else { return };
        let there = self.windows.iter().find(|w| w.id == id).and_then(|w| self.helper_tab(w));
        let Some(w) = self.window(id) else { return };
        let (active, shown) = (w.active, there.is_some_and(|t| w.active == t || w.split().is_some_and(|s| s.has(t))));
        let same = w.helper.is_none_or(|(_, s)| s == site);
        self.set_panel(id, None);
        match there {
            Some(tab) if shown && !stay => return self.close_tab(tab),
            Some(tab) if same => {
                if shown { self.select(id, tab) } else { self.join(id, tab, parts::Edge { beside: active, before: false, stacked: false }) }
            }
            old => {
                let beside = if old == Some(active) { None } else { Some(active) };
                if let Some(old) = old { self.close_tab(old); }
                if let Some(beside) = beside { self.select(id, beside); }
                self.split_open(id, Some(url));
            }
        }
        let Some(w) = self.window(id).filter(|w| w.active != active || there == Some(active)) else { return };
        let tab = w.active;
        w.helper = Some((tab, site));
        // The page keeps most of the room.
        w.splits.iter_mut().filter(|s| s.tabs.len() == 2 && s.tabs[1] == tab).for_each(|s| s.share(vec![0.64, 0.36]));
    }

    fn forget_talks(&mut self) {
        self.talks.clear();
        for w in &self.windows {
            w.send(&json!({ "type": "assist_forgotten" }));
        }
    }

    fn look_for_models(&self, window: WindowId) {
        let to = dispatcher().0 as isize;
        std::thread::spawn(move || {
            let list = Web::new(3000).ok().and_then(|web| web.get(&place(Who::Here), "/api/tags", 1 << 20).ok());
            tell_from_afar(to, Distant::Models { window, found: list.map(|l| assistant::models_here(&l)) });
        });
    }

    pub(super) fn models_found(&mut self, window: WindowId, found: Option<Vec<String>>) {
        // The first one is taken by itself, so that there is nothing more to do.
        if self.assistant.here().is_empty() && let Some(first) = found.as_ref().and_then(|f| f.first()) {
            let saved = self.assistant.set_here(first);
            self.check(saved);
        }
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "assist_models", "found": found }));
        }
    }

    fn ask_assistant(&mut self, id: WindowId, text: &str, page: bool) {
        let text: String = text.trim().chars().take(20_000).collect();
        let who = self.assistant.who();
        let Some(w) = self.window(id) else { return };
        let private = w.private;
        let tab = w.tab().filter(|t| page && t.is_web() && !t.error_page).and_then(|t| Some((t.id, t.label(), t.committed.clone()?.to_string(), t.core.clone()?)));
        if text.is_empty() || !self.assistant.on() || self.talks.get(&id).is_some_and(|t| t.coming.is_some()) {
            return;
        }
        if private && who != Who::Here {
            return self.say_end(id, "private");
        }
        let trial = who == Who::Dust && self.has_trial();
        if who != Who::Here && !trial && self.assistant.key().is_none() || who == Who::Here && self.assistant.here().is_empty() {
            return self.say_end(id, "setup");
        }
        let number = self.id() as u64;
        self.talks.entry(id).or_default().coming = Some(Coming { number, stop: Arc::default(), got: String::new(), trial });
        let Some((tab, title, url, core)) = tab else { return self.send_question(id, number, text, None) };
        let asked = text.clone();
        // A PDF of this computer can't be fetched by its page.
        if let Some(file) = Url::parse(&url).ok().filter(|u| u.scheme() == "file" && u.path().to_ascii_lowercase().ends_with(".pdf")).and_then(|u| u.to_file_path().ok()) {
            return read_pdf(std::fs::read(file).unwrap_or_default(), id, number, text, title, url, who);
        }
        let read = engine::read_page(&core, tab, who == Who::Claude, move |words| match words.pdf {
            Some(pdf) => read_pdf(pdf, id, number, asked.clone(), title.clone(), url.clone(), who),
            None => {
                let page = Page::new(&title, &url, &words.text, who).map(|p| Page { picture: words.picture.clone(), ..p }).unwrap_or_else(|| Page::without_words(&title, &url, words.picture.clone(), who));
                post(Event::PageText { window: id, number, text: asked.clone(), page: Some(page) });
            }
        });
        if read.is_err() {
            self.send_question(id, number, text, None);
        }
    }

    /// The words of the page are here, or it has none.
    pub(super) fn send_question(&mut self, window: WindowId, number: u64, text: String, page: Option<Page>) {
        let (who, to) = (self.assistant.who(), dispatcher().0 as isize);
        let model = if who == Who::Claude { self.assistant.model() } else { self.assistant.here() }.to_owned();
        let key = self.assistant.key().and_then(seal::open);
        let Some(talk) = self.talks.get_mut(&window) else { return };
        let Some((stop, trial)) = talk.coming.as_ref().filter(|c| c.number == number).map(|c| (c.stop.clone(), c.trial)) else { return };
        // Stopped while the page was still being read: nothing is sent.
        if stop.load(Ordering::Relaxed) {
            talk.coming = None;
            return self.say_end(window, "stopped");
        }
        // A page that went along before is still known, so it isn't sent a second time.
        let known = page.is_some() && talk.turns.iter().rev().find_map(|t| match t { Turn::Asked { page: Some(p), .. } => Some(p), _ => None }) == page.as_ref();
        let said = page.as_ref().map(|p| Note { title: p.title.clone(), words: p.text.split_whitespace().count(), cut: p.cut, known, seen: p.picture.is_some() });
        talk.along = said.clone();
        talk.turns.push(Turn::Asked { text, page: page.filter(|_| !known) });
        let (headers, body) = match who {
            Who::Claude | Who::Dust => {
                let Some(key) = key.or_else(|| trial.then(|| "trial".to_owned())) else {
                    talk.turns.pop();
                    talk.coming = None;
                    return self.say_end(window, "key");
                };
                if who == Who::Dust {
                    (format!("content-type: application/json\r\nauthorization: Bearer {key}\r\n"), assistant::ask_dust(&talk.turns))
                } else {
                let more = if assistant::falls_back(&model) { "anthropic-beta: server-side-fallback-2026-07-01\r\n" } else { "" };
                (format!("content-type: application/json\r\nanthropic-version: {VERSION}\r\n{more}x-api-key: {key}\r\n"), assistant::ask_claude(&model, &talk.turns))
                }
            }
            Who::Here => ("content-type: application/json\r\n".to_owned(), assistant::ask_here(&model, &talk.turns)),
        };
        std::thread::spawn(move || answer(to, window, number, who, &headers, &body.to_string(), &stop));
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "assist_page", "page": said }));
        }
    }

    pub(super) fn assist_said(&mut self, window: WindowId, number: u64, part: &str, end: Option<End>) {
        let keeps = self.assistant.keeps() && self.may_keep(window);
        let mut keep = None;
        let Some(talk) = self.talks.get_mut(&window) else { return };
        let Some(coming) = talk.coming.as_mut().filter(|c| c.number == number) else { return };
        coming.got += part;
        let (mut end, mut tried) = (end.map(|e| json!(e)), false);
        if let Some(why) = &mut end && coming.trial {
            // Refused means that this network had its free ones, and the way on is the same.
            let refused = *why == json!(End::Key);
            if refused { *why = json!("account"); }
            tried = refused || !coming.got.trim().is_empty();
        }
        if let Some(end) = &end {
            let got = std::mem::take(&mut coming.got);
            talk.coming = None;
            // A question without a real answer leaves no trace, so that it can be asked again.
            if got.trim().is_empty() || *end == json!(End::Declined) { talk.turns.pop(); } else {
                if keeps && let Some(Turn::Asked { text, .. }) = talk.turns.last() {
                    keep = Some((talk.kept, Line { mine: true, text: text.clone(), page: talk.along.take() }, Line { mine: false, text: got.clone(), page: None }));
                }
                talk.turns.push(Turn::Answered(got));
            }
        }
        if let Some((kept, question, answer)) = keep {
            let who = self.assistant.who();
            let kept = self.kept_talks().say(kept, who, question, answer);
            if let Some(talk) = self.talks.get_mut(&window) {
                talk.kept = Some(kept);
            }
            self.save_talks();
        }
        if tried {
            self.trial_used();
        }
        match self.window(window) {
            Some(w) => w.send(&match end { None => json!({ "type": "assist", "part": part }), Some(end) => json!({ "type": "assist_end", "end": end }) }),
            // The window is gone, and with it whatever was still coming.
            None => { self.talks.remove(&window); }
        }
    }

    fn say_end(&mut self, window: WindowId, end: &str) {
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "assist_end", "end": end }));
        }
    }

    // What each tab takes

    pub(super) fn ask_tasks(&self, window: WindowId) {
        let _ = engine::weigh(&self.environment, move |weights| post(Event::Tasks(window, weights)));
    }

    pub(super) fn tasks(&mut self, window: WindowId, weights: &Weights) {
        let (now, cores) = (Instant::now(), std::thread::available_parallelism().map_or(1, usize::from) as f64);
        let since = self.busy.at.replace(now).map_or(0.0, |at| (now - at).as_secs_f64());
        let times: HashMap<u32, u64> = weights.parts.iter().filter_map(|p| Some((p.process, window::processor_time(p.process)?))).collect();
        // In percent of the whole computer, as Windows counts it.
        let busy = |process: u32| match (self.busy.times.get(&process), times.get(&process)) {
            (Some(before), Some(now)) if since > 0.2 => (now.saturating_sub(*before) as f64 / 1e7 / since / cores * 100.0).clamp(0.0, 100.0),
            _ => 0.0,
        };
        let frames: Vec<(TabId, u32)> = self.windows.iter().flat_map(|w| &w.tabs).filter_map(|t| Some((t.id, engine::frame_of(t.core.as_ref()?)?))).collect();
        let mut rows = Vec::new();
        let (mut others, mut taken) = (HashMap::<&str, (u64, f64, u32)>::new(), std::collections::HashSet::new());
        for part in &weights.parts {
            let own: Vec<TabId> = frames.iter().filter(|(_, f)| part.pages.contains(f)).map(|(t, _)| *t).collect();
            if own.is_empty() {
                let all = others.entry(part.kind.name()).or_default();
                *all = (all.0 + part.bytes, all.1 + busy(part.process), all.2 + 1);
            } else if taken.insert(part.process) {
                rows.push((own, part.bytes, busy(part.process)));
            }
        }
        // A tab can have several processes, for what other sites put into its page. They count together.
        let mut tabs: Vec<(Vec<TabId>, u64, f64, u32)> = Vec::new();
        for (own, bytes, share) in rows {
            match tabs.iter_mut().find(|t| t.0 == own) {
                Some(t) => (t.1, t.2, t.3) = (t.1 + bytes, t.2 + share, t.3 + 1),
                None => tabs.push((own, bytes, share, 1)),
            }
        }
        tabs.sort_by_key(|t| std::cmp::Reverse(t.1));
        let named = |id: &TabId| self.windows.iter().flat_map(|w| w.tabs.iter().map(move |t| (w, t))).find(|(_, t)| t.id == *id).map(|(w, t)| if w.private { tr("Private tab") } else { t.label() }).unwrap_or_default();
        let list: Vec<Value> = tabs.iter().map(|(own, bytes, share, count)| json!({ "ids": own, "names": own.iter().map(named).collect::<Vec<_>>(), "mb": bytes >> 20, "cpu": share, "count": count })).collect();
        let mut rest: Vec<_> = others.into_iter().map(|(kind, (bytes, share, count))| json!({ "kind": kind, "mb": bytes >> 20, "cpu": share, "count": count })).collect();
        rest.sort_by_key(|r| std::cmp::Reverse(r["mb"].as_u64()));
        let closed = self.windows.iter().flat_map(|w| &w.tabs).filter(|t| t.core.is_none()).count();
        self.busy.times = times;
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "tasks", "tabs": list, "rest": rest, "mb": weights.all >> 20, "count": weights.parts.len(), "closed": closed }));
        }
    }

    /// Ends the processes of a tab's page. They are looked up anew, as a number may belong to another program by now.
    pub(super) fn end_task(&mut self, tab: TabId) {
        let Some(frame) = self.find_tab(tab).and_then(|t| engine::frame_of(t.core.as_ref()?)) else { return };
        let _ = engine::weigh(&self.environment, move |weights| {
            for part in weights.parts.iter().filter(|p| p.kind == PartKind::Page && p.pages.contains(&frame)) {
                window::end_process(part.process);
            }
        });
    }
}
