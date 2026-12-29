//! The account at Dust's website: connecting it, the copy of the settings that it keeps, and what Dust offers now and then.

use super::*;
use crate::{events::AccountCommand, seal, update, web::Web};
use browser_core::account::{self, Copy, Next, Offer};

/// How long the page that connects may take after it was opened from here.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
/// How often another computer's changes are looked for, and how long to wait after nobody answered.
const LOOK: Duration = Duration::from_secs(30 * 60);
const AGAIN: Duration = Duration::from_secs(10 * 60);
/// Nobody is asked for anything in the first minutes.
const SETTLED: Duration = Duration::from_secs(10 * 60);
/// A website that forgets its sessions at once is not asked again and again.
const ENTER_AGAIN: Duration = Duration::from_secs(60);
const SETTINGS: &str = "/api/v1/account/settings";

/// What there is of it while Dust is open.
#[derive(Default)]
pub(super) struct Joined {
    asked: Option<Instant>,
    /// When a session for the website was asked for last.
    entered: Option<Instant>,
    busy: bool,
    /// Why the last try led to nothing, as a word for the interface.
    said: &'static str,
    looked: Option<Instant>,
    /// What was here a moment ago. Only what has settled is sent.
    before: String,
    /// Settings from before, until the person says whether they should come here.
    waiting: Option<(Copy, u32, u64)>,
    offer: Option<Offer>,
    /// Something else was asked already, and once is enough.
    asked_enough: bool,
}

/// What the website answered.
pub enum AccountNews {
    Copy(Option<(u32, Vec<u8>)>),
    Sent { mark: String, answer: Option<(u32, Vec<u8>)> },
    Rated { window: WindowId, ok: bool },
    /// Nobody is signed in on the website in this tab.
    Outside(TabId),
    Session { tab: TabId, answer: Option<(u32, Vec<u8>)> },
    /// The tab has its session.
    Inside(TabId),
}

/// Settings and bookmarks never end up in a message about a mistake.
impl std::fmt::Debug for AccountNews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AccountNews")
    }
}

/// Asks the website beside the program.
fn ask(method: &'static str, path: String, key: Option<String>, body: Option<String>, news: impl FnOnce(Option<(u32, Vec<u8>)>) -> AccountNews + Send + 'static) {
    let to = dispatcher().0 as isize;
    std::thread::spawn(move || {
        let headers = format!("content-type: application/json\r\n{}", key.map(|k| format!("authorization: Bearer {k}\r\n")).unwrap_or_default());
        let answer = Web::new(30_000).ok().and_then(|web| web.say(method, &assist::place(browser_core::assistant::Who::Dust), &path, &headers, body.as_deref().map(str::as_bytes), 5_000_000).ok());
        tell_from_afar(to, Distant::Account(news(answer)));
    });
}

impl App {
    pub(super) fn account_state(&self) -> serde_json::Value {
        let (k, j) = (&self.account.kept, &self.joined);
        json!({ "can": !self.is_guest(), "connected": self.assistant.dust_key().is_some(), "name": k.name, "email": k.email, "keeps": k.keeps, "saved_at": k.saved_at, "busy": j.busy, "said": j.said, "tried": k.tried })
    }

    /// What the line at the top asks about the account, if nothing about versions stands there.
    pub(super) fn account_asks(&self) -> (&'static str, serde_json::Value) {
        if let Some((_, _, at)) = &self.joined.waiting {
            return ("copy", json!({ "at": at }));
        }
        match self.joined.offer {
            Some(Offer::Account) => ("account", json!({ "times": self.account.kept.account_times })),
            Some(Offer::Rate) => ("rate", json!({ "times": self.account.kept.rate_at })),
            None => ("", json!(null)),
        }
    }

    /// Whether the homepage begins with the few questions for somebody new.
    pub(super) fn welcomes(&self) -> bool {
        self.account.kept.welcome == 1 && !self.is_guest() && (!window::in_background() || window::test_setting("BROWSER_TEST_WELCOME").is_some())
    }

    /// Decided once, when a profile is first used. Who has used Dust before is asked nothing.
    pub(super) fn decide_welcome(&mut self, known_here: bool) {
        if self.account.kept.welcome == 0 && !self.is_guest() {
            self.change_account(|k| k.welcome = if known_here { 2 } else { 1 });
        }
    }

    /// Everybody may ask the assistant once without an account.
    pub(super) fn has_trial(&self) -> bool {
        self.assistant.dust_key().is_none() && !self.account.kept.tried
    }

    pub(super) fn trial_used(&mut self) {
        self.change_account(|k| k.tried = true);
    }

    fn change_account(&mut self, change: impl FnOnce(&mut account::Kept)) {
        let saved = self.account.change(change);
        self.check(saved);
    }

    pub(super) fn account_command(&mut self, window: WindowId, command: AccountCommand) {
        if self.is_guest() && !matches!(command, AccountCommand::Rate { .. }) {
            return;
        }
        match command {
            AccountCommand::Connect => {
                self.joined.offer = None;
                self.joined.asked = Some(Instant::now());
                let before = match words::now().code() { "en" => String::new(), code => format!("/{code}") };
                self.new_tab(window, update::on_the_site(&format!("{before}/connect")));
            }
            AccountCommand::Key { key } => {
                if !account::is_key(key.trim()) {
                    return self.notice(window, "This doesn't look like a key.");
                }
                self.take_key(window, key.trim());
            }
            AccountCommand::Disconnect => {
                self.leave_account();
            }
            AccountCommand::Keep { on } => {
                self.joined.waiting = None;
                self.joined.looked = None;
                self.change_account(|k| (k.keeps, k.revision) = (on, 0));
                self.look_at_copy();
            }
            AccountCommand::Now => self.look_at_copy(),
            AccountCommand::Bring { yes } => self.answer_copy(window, yes),
            AccountCommand::Welcomed => self.change_account(|k| k.welcome = 2),
            AccountCommand::Later => self.joined.offer = None,
            AccountCommand::Never => match self.joined.offer.take() {
                Some(Offer::Account) => self.change_account(|k| k.account_never = true),
                Some(Offer::Rate) => self.change_account(|k| k.rate_never = true),
                None => {}
            },
            AccountCommand::Rate { stars, text } => {
                self.joined.offer = None;
                let text: String = text.trim().chars().take(2000).collect();
                let mut body = json!({ "stars": stars.clamp(1, 5), "version": update::NOW, "language": words::now().code() });
                if !text.is_empty() {
                    body["text"] = json!(text);
                }
                ask("POST", "/api/v1/feedback".into(), None, Some(body.to_string()), move |answer| AccountNews::Rated { window, ok: answer.is_some_and(|(status, _)| status == 200) });
            }
        }
    }

    /// The page on the website gave a key. It counts only if this Dust had just opened that page.
    pub(super) fn key_given(&mut self, tab: TabId, key: &str) {
        let asked = self.joined.asked.is_some_and(|at| at.elapsed() < PATIENCE);
        let Some(window) = self.window_of(tab).map(|w| w.id) else { return };
        if !asked || !account::is_key(key) || self.is_guest() {
            return;
        }
        self.joined.asked = None;
        if self.take_key(window, key) {
            if self.window(window).is_some_and(|w| w.tabs.len() > 1) {
                self.close_tab(tab);
            } else {
                self.settings_at(window, "account");
            }
        }
    }

    /// Whether a tab shows Dust's own website, where the account of this Dust may be signed in by itself.
    fn site_in(&mut self, tab: TabId) -> Option<(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, Url)> {
        if self.is_guest() || self.assistant.dust_key().is_none() || self.window_of(tab).is_none_or(|w| w.private) {
            return None;
        }
        let t = self.find_tab(tab)?;
        let url = t.committed.clone().filter(update::is_the_site)?;
        Some((t.core.clone()?, url))
    }

    /// A page of the website is there. Who is connected with Dust needn't sign in there once more.
    pub(super) fn look_for_session(&mut self, tab: TabId) {
        if self.joined.entered.is_some_and(|at| at.elapsed() < ENTER_AGAIN) {
            return;
        }
        let Some((core, url)) = self.site_in(tab) else { return };
        let to = dispatcher().0 as isize;
        let _ = engine::has_session(&core, &url, move |has| if !has {
            tell_from_afar(to, Distant::Account(AccountNews::Outside(tab)));
        });
    }

    fn enter(&mut self, tab: TabId, body: &serde_json::Value) {
        let (Some(name), Some(value), Some(expires)) = (body["name"].as_str(), body["value"].as_str(), body["expires"].as_u64()) else { return };
        let Some((core, url)) = self.site_in(tab).filter(|_| name.ends_with("better-auth.session_token")) else { return };
        let to = dispatcher().0 as isize;
        let _ = engine::keep_session(&core, &url, name, value, expires, move |done| if done {
            tell_from_afar(to, Distant::Account(AccountNews::Inside(tab)));
        });
    }

    /// Only the page that asks to sign in has nothing more to say. It gives way to the one that was wanted.
    fn entered(&mut self, tab: TabId) {
        let Some((_, url)) = self.site_in(tab) else { return };
        let Some(before) = url.path().trim_end_matches('/').strip_suffix("/sign-in") else { return };
        let wanted = url.query_pairs().find(|(name, _)| name == "next").map(|(_, to)| to.into_owned());
        let to = wanted.filter(|to| account::is_page(to)).unwrap_or_else(|| format!("{before}/account"));
        let Ok(to) = url.join(&to) else { return };
        if let Some(t) = self.find_tab(tab) {
            t.navigate(to);
        }
    }

    fn take_key(&mut self, window: WindowId, key: &str) -> bool {
        let Some(sealed) = seal::seal(key) else {
            self.notice(window, "Windows couldn't seal the key, so it wasn't kept.");
            return false;
        };
        let saved = self.assistant.set_dust_key(Some(sealed));
        self.check(saved);
        self.change_account(|k| (k.name, k.email, k.keeps, k.revision, k.mark) = (String::new(), String::new(), true, 0, String::new()));
        self.joined = Joined { asked_enough: true, ..Default::default() };
        self.notice(window, "Dust is connected to your account.");
        self.look_at_copy();
        true
    }

    fn leave_account(&mut self) {
        let saved = self.assistant.set_dust_key(None);
        self.check(saved);
        self.change_account(|k| (k.name, k.email, k.keeps, k.revision, k.mark, k.saved_at) = (String::new(), String::new(), false, 0, String::new(), 0));
        self.joined = Joined { asked_enough: true, ..Default::default() };
    }

    fn copy_now(&self) -> Copy {
        Copy::new(self.settings.to_value(), serde_json::to_value(&self.look).unwrap_or_default(), self.favorites.all().to_vec(), self.sites.all().to_vec(), crate::shortcuts::copy(), json!(self.assistant.skills()))
    }

    /// Once a minute: whether something was changed here, and whether there is something to offer.
    pub(super) fn keep_account(&mut self) {
        if self.is_guest() {
            return;
        }
        let test = window::test_setting("BROWSER_TEST_OFFERS").is_some();
        if self.account.kept.since == 0 {
            self.change_account(|k| k.since = site::now());
        }
        if !self.renewal_asks().is_empty() {
            self.joined.asked_enough = true;
        }
        let can_ask = self.windows.iter().any(|w| w.ready && !w.aside && !w.private && w.work.is_none());
        if !self.joined.asked_enough && self.joined.waiting.is_none() && can_ask && (test || self.started.elapsed() > SETTLED && !window::in_background()) {
            let connected = self.assistant.dust_key().is_some();
            if let Some(offer) = self.account.kept.offer(site::now(), connected) {
                self.joined.asked_enough = true;
                self.joined.offer = Some(offer);
                self.change_account(|k| match offer {
                    Offer::Account => (k.account_at, k.account_times) = (site::now(), k.account_times + 1),
                    Offer::Rate => k.rate_at = site::now(),
                });
            }
        }
        if !self.account.kept.keeps || self.joined.busy || self.joined.waiting.is_some() || self.assistant.dust_key().is_none() {
            return;
        }
        let mark = self.copy_now().mark();
        let settled = mark == self.joined.before && mark != self.account.kept.mark;
        self.joined.before = mark;
        let rest = if self.joined.said.is_empty() { LOOK } else { AGAIN };
        if self.joined.looked.is_none_or(|at| at.elapsed() > rest) || settled && self.joined.said.is_empty() {
            self.look_at_copy();
        }
    }

    /// Something went wrong in Dust, so this is no moment to ask how it is liked.
    pub(super) fn ask_nothing_more(&mut self) {
        self.joined.asked_enough = true;
    }

    fn look_at_copy(&mut self) {
        let Some(key) = self.assistant.dust_key().and_then(seal::open) else { return };
        if self.joined.busy {
            return;
        }
        (self.joined.busy, self.joined.looked) = (true, Some(Instant::now()));
        ask("GET", format!("{SETTINGS}?seen={}", self.account.kept.revision), Some(key), None, AccountNews::Copy);
    }

    fn send_copy(&mut self, seen: u32) {
        let Some(key) = self.assistant.dust_key().and_then(seal::open) else { return };
        let copy = self.copy_now();
        let mark = copy.mark();
        let picture = self.look.picture.then(|| json_file::load::<String>(&self.data_dir.join("background.json")).ok()).flatten();
        let Some(letter) = copy.letter(picture, seen) else {
            self.joined.said = "large";
            return;
        };
        self.joined.busy = true;
        ask("PUT", SETTINGS.into(), Some(key), Some(letter), move |answer| AccountNews::Sent { mark, answer });
    }

    pub(super) fn account_heard(&mut self, news: AccountNews) {
        let read = |body: &[u8]| serde_json::from_slice::<serde_json::Value>(body).unwrap_or_default();
        match news {
            AccountNews::Rated { window, ok } => {
                if ok {
                    self.change_account(|k| (k.rated, k.rate_at) = (true, site::now()));
                }
                if let Some(w) = self.window(window) {
                    w.send(&json!({ "type": "rated", "ok": ok }));
                }
            }
            // Disconnected while the answer was on its way.
            _ if self.assistant.dust_key().is_none() => self.joined.busy = false,
            AccountNews::Outside(tab) => {
                let Some(key) = self.assistant.dust_key().and_then(seal::open).filter(|_| self.joined.entered.is_none_or(|at| at.elapsed() >= ENTER_AGAIN)) else { return };
                self.joined.entered = Some(Instant::now());
                ask("POST", "/api/v1/account/session".into(), Some(key), Some("{}".into()), move |answer| AccountNews::Session { tab, answer });
            }
            AccountNews::Session { tab, answer } => match answer {
                Some((200, body)) => self.enter(tab, &read(&body)),
                Some((401, _)) => {
                    self.leave_account();
                    self.joined.said = "key";
                }
                _ => {}
            },
            AccountNews::Inside(tab) => self.entered(tab),
            AccountNews::Copy(answer) => {
                self.joined.busy = false;
                self.joined.said = "";
                match answer {
                    Some((200, body)) if read(&body)["revision"].is_u64() => self.copy_heard(read(&body)),
                    Some((401, _)) => {
                        self.leave_account();
                        self.joined.said = "key";
                    }
                    _ => self.joined.said = "offline",
                }
            }
            AccountNews::Sent { mark, answer } => {
                self.joined.busy = false;
                match answer {
                    Some((200, body)) if read(&body)["revision"].is_u64() => {
                        let revision = read(&body)["revision"].as_u64().unwrap_or_default() as u32;
                        self.change_account(|k| (k.revision, k.mark, k.saved_at) = (revision, mark, site::now()));
                    }
                    // Another computer was faster. Its copy is looked at first.
                    Some((409, _)) => self.joined.looked = None,
                    _ => self.joined.said = "offline",
                }
            }
        }
    }

    fn copy_heard(&mut self, mut answer: serde_json::Value) {
        let text = |name: &str| answer[name].as_str().unwrap_or_default().chars().take(200).collect::<String>();
        let (name, email) = (text("name"), text("email"));
        let (there, at) = (answer["revision"].as_u64().unwrap_or_default() as u32, answer["savedAt"].as_u64().unwrap_or_default());
        self.change_account(|k| (k.name, k.email) = (name, email));
        if !self.account.kept.keeps {
            return;
        }
        let mark = self.copy_now().mark();
        let known = self.account.kept.revision;
        let theirs = Copy::read(answer["data"].take());
        match (self.account.kept.next(there, &mark), theirs) {
            (Next::Nothing, _) => self.change_account(|k| k.saved_at = at),
            (Next::Stop, _) => {
                self.change_account(|k| (k.keeps, k.revision, k.saved_at) = (false, 0, 0));
                self.joined.said = "deleted";
            }
            // A copy that nobody can read any more gives way to a new one.
            (Next::Send, _) | (_, None) => self.send_copy(if there == known { known } else { there }),
            (Next::Take, Some(theirs)) => self.take_copy(theirs, there, at),
            (Next::Join, Some(theirs)) => {
                let saved = self.favorites.bring(theirs.bookmarks);
                self.check(saved.map(|_| ()));
                self.brought_changed();
                self.send_copy(there);
            }
            (Next::Ask, Some(theirs)) if theirs.mark() == mark => self.change_account(|k| (k.revision, k.mark, k.saved_at) = (there, mark, at)),
            (Next::Ask, Some(theirs)) => self.joined.waiting = Some((theirs, there, at)),
        }
    }

    fn answer_copy(&mut self, window: WindowId, yes: bool) {
        let Some((theirs, there, at)) = self.joined.waiting.take() else { return };
        if !yes {
            // What is here goes there instead, soon.
            self.joined.looked = None;
            return self.change_account(|k| (k.revision, k.mark) = (there, String::new()));
        }
        let own = self.favorites.all().to_vec();
        self.take_copy(theirs, there, at);
        let new = match self.favorites.bring(own) {
            Ok(new) => new,
            Err(e) => return self.check(Err(e)),
        };
        if !new.is_empty() {
            self.joined.looked = None;
            self.change_account(|k| k.mark.clear());
            self.brought_changed();
        }
        self.notice(window, "Your settings are back.");
    }

    /// Puts a copy in the place of what is here. Things of this computer alone stay.
    fn take_copy(&mut self, theirs: Copy, there: u32, at: u64) {
        let bookmarks = theirs.bookmarks.into_iter().filter(|p| Url::parse(&p.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))).collect();
        for saved in [self.settings.take_copy(&theirs.settings), self.favorites.replace(bookmarks), self.sites.replace(theirs.sites), crate::shortcuts::take(&theirs.shortcuts, &self.data_dir), self.assistant.replace_skills(serde_json::from_value(theirs.skills).unwrap_or_default())] {
            self.check(saved);
        }
        let own: Vec<String> = self.look.buttons.iter().filter(|b| b.starts_with("ext:")).cloned().collect();
        let has = theirs.look.get("picture").and_then(serde_json::Value::as_bool);
        let other = theirs.look.get("picture_key").and_then(serde_json::Value::as_str) != Some(&self.look.picture_key);
        match (has, theirs.picture) {
            (Some(true), Some(picture)) if other || !self.look.picture => self.set_background(Some(picture)),
            (Some(false), _) if self.look.picture => self.set_background(None),
            _ => {}
        }
        if let Some(mut look) = Copy::over(&self.look, &theirs.look, &["picture", "picture_key", "settled"]) {
            look.buttons.extend(own);
            self.set_look(look);
        }
        let keys = crate::shortcuts::describe();
        self.windows.iter().for_each(|w| w.send(&keys));
        self.settings_changed();
        self.brought_changed();
        let mark = self.copy_now().mark();
        self.change_account(|k| (k.revision, k.mark, k.saved_at) = (there, mark, at));
    }
}
