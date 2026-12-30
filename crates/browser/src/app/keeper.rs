//! Saved passwords: when to offer to save one, filling it in, and the list of them.

use super::*;
use crate::{guard, seal};
use browser_core::{passwords::{self, read_csv_report}, site_rules::site_of};

const MANAGE: usize = 1_000_000;
const SUGGEST: usize = 1_000_001;
/// Who is asked about leaked passwords. Only the first five letters of a fingerprint are sent, which hundreds of passwords share.
const LEAKS: &str = "api.pwnedpasswords.com";
/// Windows is not asked again who is there for this long.
const SURE: Duration = Duration::from_secs(3 * 60);

/// What was typed to sign in, until the page shows whether it worked.
#[derive(Clone)]
pub struct Typed {
    pub site: String,
    pub user: String,
    pub secret: String,
}

/// What the person wants once it is clear that it is them.
#[derive(Clone)]
pub enum Wish {
    Show(usize),
    Copy(usize),
    Check,
    Leaks,
    /// Writes them all to a file that opens with this password.
    Export(String),
    Fill { tab: TabId, context: i64, site: String, id: usize },
}

impl App {
    pub(super) fn login_name(&mut self, tab: TabId, site: String, user: String) {
        if !self.settings.save_passwords() || !passwords::may_keep(&site) || user.is_empty() || user.chars().count()>200 || self.window_of(tab).is_none_or(|w|w.private) { return }
        if let Some(t)=self.find_tab(tab).filter(|t|t.committed.as_ref().and_then(site_of).as_deref()==Some(&site)) {
            t.login_name=Some((site,user,Instant::now()));
        }
    }
    pub(super) fn signed_in(&mut self, tab: TabId, site: String, mut user: String, secret: String) {
        if !self.settings.save_passwords() || secret.is_empty() || !passwords::may_keep(&site) || self.passwords.is_never(&site) {
            return;
        }
        if user.is_empty() {
            if let Some(name)=self.find_tab(tab).and_then(|t|t.login_name.as_ref()).filter(|(s,_,at)|s==&site && at.elapsed()<Duration::from_secs(300)).map(|(_,name,_)|name.clone()) {user=name;}
        }
        let known: Vec<(usize, String, bool)> = self.passwords.of(&site).iter().map(|l| (l.id, l.user.clone(), seal::open(&l.sealed).as_ref() == Some(&secret))).collect();
        if let Some((id, ..)) = known.iter().find(|(_, name, same)| *same && (*name == user || user.is_empty())) {
            let saved = self.passwords.used(*id, site::now());
            return self.check(saved);
        }
        let private = self.window_of(tab).is_none_or(|w| w.private);
        if let Some(t) = self.find_tab(tab).filter(|t| !private && t.committed.as_ref().and_then(site_of).as_ref() == Some(&site)) {
            t.typed = Some(Typed { site, user, secret });
        }
    }

    /// The page has no box for a password any more, so signing in has worked.
    pub(super) fn calmed(&mut self, tab: TabId) {
        let prompt = self.id();
        let Some(typed) = self.find_tab(tab).and_then(|t| t.typed.take()) else { return };
        let new = !self.passwords.of(&typed.site).iter().any(|l| l.user == typed.user);
        if let Some(t) = self.find_tab(tab) {
            t.prompts.retain(|(_, p)| !matches!(p, Prompt::Password { .. }));
            t.prompts.push_back((prompt, Prompt::Password {typed, new}));
        }
        let Some(id) = self.window_of(tab).filter(|w| w.active == tab && !w.aside).map(|w| w.id) else { return };
        self.review_password(id);
    }

    pub(super) fn review_password(&mut self, id: WindowId) {
        let Some(tab) = self.window(id).map(|w| w.active) else { return };
        let Some((prompt, typed, new)) = self.find_tab(tab).and_then(|t| t.prompts.iter().find_map(|(id, p)| match p {
            Prompt::Password {typed, new} => Some((*id, typed.clone(), *new)), _ => None,
        })) else { return };
        let Some(w) = self.window_of(tab).filter(|w| w.active == tab && !w.aside) else { return };
        let (id, hwnd, chrome) = (w.id, w.hwnd, w.chrome_height);
        let (width, _) = window::client_size(hwnd);
        let inset = window::scaled(hwnd, 18);
        let anchor = Anchor { x: if from_right() { inset } else { width - inset }, y: window::top_strip(hwnd) + chrome, side: Side::End };
        let host = Url::parse(&typed.site).map(|u| display_host(&u)).unwrap_or_default();
        let content = json!({"type":"save_password", "host":host, "user":typed.user, "new":new});
        self.open_popup(id, anchor, Kind::SavePassword {tab, prompt, typed}, content);
    }

    pub(super) fn keep_password(&mut self, window: WindowId, typed: Typed, allow: bool, never: bool) {
        if never {
            let saved = self.passwords.set_never(&typed.site, true);
            return self.check(saved);
        }
        if !allow {
            return;
        }
        match seal::seal(&typed.secret) {
            Some(sealed) => {
                let saved = self.passwords.put(&typed.site, &typed.user, sealed, site::now());
                self.check(saved);
                self.notice(window, "Password saved. Only you can read it, on this computer.");
            }
            None => self.notice(window, "Windows couldn't protect the password, so it wasn't saved."),
        }
    }

    /// A box to sign in with was clicked: shows the accounts for exactly this site below it.
    pub(super) fn field_clicked(&mut self, tab: TabId, context: i64, site: String, [x, y, w, h]: [i32; 4], fresh: bool, key: String, query: String) {
        self.part_entered(tab);
        let Some(window) = self.window_of(tab).filter(|w| w.active == tab) else { return };
        let (from, top) = window.last_layout.map_or((0, 0), |(_, site, ..)| (site.left, site.top));
        let (id, private) = (window.id, window.private);
        // What the page itself could be made to say counts for nothing here: the engine knows best where it is.
        if self.find_tab(tab).is_none_or(|t| !t.is_web() || t.committed.as_ref().and_then(site_of).as_ref() != Some(&site)) {
            return;
        }
        let query_lower = query.to_lowercase();
        let logins: Vec<_> = self.passwords.of(&site).into_iter().filter(|l| query_lower.is_empty() || l.user.to_lowercase().starts_with(&query_lower)).collect();
        // A new password can be made up here, if Dust may also remember it.
        let fresh = fresh && !private && self.settings.save_passwords() && !self.passwords.is_never(&site);
        if logins.is_empty() && !fresh || !passwords::may_keep(&site) {
            return self.form_field(tab,context,site,key,query,[x,y,w,h]);
        }
        let rows: Vec<_> = logins.iter().map(|l| json!({ "id": l.id, "user": if l.user.is_empty() { tr("No name") } else { l.user.clone() } })).collect();
        let host = Url::parse(&site).map(|u| display_host(&u)).unwrap_or_default();
        let content = json!({ "type": "accounts", "rows": rows, "host": host, "manage": MANAGE, "suggest": fresh.then_some(SUGGEST), "width": w });
        self.open_popup(id, Anchor { x: x + from, y: y + h + top + 4, side: Side::Left }, Kind::Accounts { tab, context, site }, content);
    }

    pub(super) fn field_left(&mut self) {
        if self.popup.open().is_some_and(|o| matches!(o.kind, Kind::Accounts { .. } | Kind::FormFill { .. })) && !self.popup.takes_keyboard() {
            self.popup.close();
        }
    }

    pub(super) fn account_chosen(&mut self, window: WindowId, tab: TabId, context: i64, site: &str, id: usize) {
        if id == MANAGE {
            return self.show(window, View::Passwords);
        }
        if id == SUGGEST {
            let made = passwords::make(18, true, true, seal::random);
            let core = self.find_tab(tab).filter(|t| t.committed.as_ref().and_then(site_of).as_deref() == Some(site)).and_then(|t| t.core.clone());
            if core.is_some_and(|core| guard::answer(&core, context, "dustNew", &[site, &made]).is_ok()) {
                self.notice(window, "A strong password was filled in. Dust offers to remember it when you go on.");
            }
            return;
        }
        if self.settings.fill_asks() {
            return self.wish(window, Wish::Fill { tab, context, site: site.to_owned(), id });
        }
        self.fill_in(window, tab, context, site, id);
    }

    fn fill_in(&mut self, window: WindowId, tab: TabId, context: i64, site: &str, id: usize) {
        let Some((user, sealed)) = self.passwords.get(id).filter(|l| l.site == site).map(|l| (l.user.clone(), l.sealed.clone())) else { return };
        let Some(secret) = seal::open(&sealed) else { return self.notice(window, "This password can't be read. It was saved by another Windows account.") };
        let Some(core) = self.find_tab(tab).filter(|t| t.committed.as_ref().and_then(site_of).as_deref() == Some(site)).and_then(|t| t.core.clone()) else { return };
        if guard::answer(&core, context, "dustFill", &[site, &user, &secret]).is_ok() {
            let saved = self.passwords.used(id, site::now());
            self.check(saved);
        }
    }

    // The list on the settings page

    pub(super) fn send_passwords(&mut self, window: WindowId) {
        let mut logins: Vec<_> = self.passwords.all().iter().map(|l| {
            let host = Url::parse(&l.site).map(|u| display_host(&u)).unwrap_or_default();
            json!({ "id": l.id, "host": host, "group": passwords::website_group(&l.site).unwrap_or_else(|| host.clone()), "site": l.site, "user": l.user, "at": l.at, "used": l.used, "icon": self.icon_for(&l.site) })
        }).collect();
        logins.sort_by_key(|l| l["host"].as_str().unwrap_or_default().trim_start_matches("www.").to_owned());
        let message = json!({ "type": "passwords", "logins": logins, "never": self.passwords.never() });
        if let Some(w) = self.window(window) {
            w.send(&message);
        }
    }

    pub(super) fn wish(&mut self, window: WindowId, wish: Wish) {
        if self.sure.is_some_and(|at| at.elapsed() < SURE) || window::in_background() {
            return self.grant(window, wish);
        }
        let Some(hwnd) = self.window(window).map(|w| w.hwnd.0 as isize) else { return };
        self.wished = Some((window, wish));
        let dispatcher = dispatcher().0 as isize;
        std::thread::spawn(move || tell_from_afar(dispatcher, Distant::Owner(seal::is_owner(hwnd))));
    }

    pub(super) fn owner_known(&mut self, answer: Option<bool>) {
        let Some((window, wish)) = self.wished.take() else { return };
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        // Without a PIN or the like, whoever sits here can only be asked.
        let question = if matches!(wish, Wish::Show(_) | Wish::Copy(_)) { "Anyone who can see your screen will be able to read this password. Go on?" } else { "Dust can't make sure that it's you, because this Windows account has no PIN. Go on?" };
        if answer.unwrap_or_else(|| self.ask(hwnd, question, "Go on")) {
            self.sure = Some(Instant::now());
            self.grant(window, wish);
        }
    }

    fn grant(&mut self, window: WindowId, wish: Wish) {
        let (id, wish) = match wish {
            Wish::Show(id) | Wish::Copy(id) => (id, wish),
            Wish::Check => return self.check_passwords(window),
            Wish::Leaks => return self.ask_leaks(window),
            Wish::Export(password) => return self.export_passwords(window, &password),
            Wish::Fill { tab, context, site, id } => return self.fill_in(window, tab, context, &site, id),
        };
        let Some(secret) = self.passwords.get(id).and_then(|l| seal::open(&l.sealed)) else {
            return self.notice(window, "This password can't be read. It was saved by another Windows account.");
        };
        let Some(w) = self.window(window) else { return };
        match wish {
            Wish::Show(_) => w.send(&json!({ "type": "secret", "id": id, "text": secret })),
            _ => {
                let copied = window::copy_secret(w.hwnd, &secret);
                self.notice(window, if copied { "Password copied. Windows won't keep it in its clipboard history." } else { "The password couldn't be copied. Try again." });
            }
        }
    }

    pub(super) fn forget_password(&mut self, window: WindowId, id: usize) {
        let Some((host, user)) = self.passwords.get(id).map(|l| (Url::parse(&l.site).map(|u| display_host(&u)).unwrap_or_default(), l.user.clone())) else { return };
        let hwnd = self.window(window).map(|w| w.hwnd).unwrap_or_default();
        let whose = if user.is_empty() { host } else { say!("{0} on {1}", user, host) };
        if self.ask(hwnd, &say!("Delete the saved password of {0}? This can't be undone.", whose), "Delete") {
            let saved = self.passwords.remove(id);
            self.check(saved);
        }
        self.send_passwords(window);
    }

    /// Adds an account by hand, or changes one.
    pub(super) fn put_password(&mut self, window: WindowId, id: Option<usize>, site: &str, user: &str, secret: Option<&str>) {
        let sealed = secret.map(seal::seal);
        if sealed == Some(None) {
            return self.notice(window, "Windows couldn't protect the password, so it wasn't saved.");
        }
        let sealed = sealed.flatten();
        let now = site::now();
        let done = match id {
            Some(id) => self.passwords.edit(id, user, sealed, now),
            None => {
                let address = if site.contains("://") { site.trim().to_owned() } else { format!("https://{}", site.trim()) };
                let site = Url::parse(&address).ok().as_ref().and_then(site_of).filter(|s| passwords::may_keep(s));
                let (Some(site), Some(sealed)) = (site, sealed) else { return self.notice(window, "Enter the address of a site with https, and a password.") };
                if self.passwords.of(&site).iter().any(|l| l.user == user) { Ok(false) } else { self.passwords.put(&site, user, sealed, now).map(|()| true) }
            }
        };
        match done {
            Ok(true) => self.notice(window, "Saved."),
            Ok(false) => self.notice(window, "There is already an account with this name on that site."),
            Err(e) => self.check(Err(e)),
        }
        self.send_passwords(window);
    }

    fn opened(&self) -> Vec<passwords::Opened> {
        self.passwords.all().iter().filter_map(|l| Some(passwords::Opened { id: l.id, user: l.user.clone(), host: Url::parse(&l.site).map(|u| display_host(&u)).unwrap_or_default(), secret: seal::open(&l.sealed)? })).collect()
    }

    fn check_passwords(&mut self, window: WindowId) {
        let found = passwords::check(&self.opened());
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "checkup", "weak": found.weak, "reused": found.reused }));
        }
    }

    /// Asks a list of known leaks, beside the program. Neither a password nor its whole fingerprint leaves this computer.
    fn ask_leaks(&mut self, window: WindowId) {
        if self.asking_leaks.replace(window).is_some() {
            return;
        }
        let prints: Vec<(usize, String)> = self.opened().iter().filter_map(|o| Some((o.id, seal::fingerprint(&o.secret)?))).collect();
        let dispatcher = dispatcher().0 as isize;
        std::thread::spawn(move || tell_from_afar(dispatcher, Distant::Leaked(leaked(prints))));
    }

    pub(super) fn leaks_known(&mut self, found: Option<Vec<usize>>) {
        let Some(window) = self.asking_leaks.take() else { return };
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "leaks", "found": found }));
        }
    }

    fn export_passwords(&mut self, window: WindowId, password: &str) {
        if password.chars().count() < 8 {
            return self.notice(window, "Give the file a password of at least 8 characters.");
        }
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let list: Vec<(String, String, String)> = self.passwords.all().iter().filter_map(|l| Some((l.site.clone(), l.user.clone(), seal::open(&l.sealed)?))).collect();
        let Some(file) = window::choose_new(hwnd, "Save your passwords", "Dust passwords.dustkeys", ("Locked passwords (*.dustkeys)", "dustkeys")) else { return };
        let written = serde_json::to_string(&list).ok().and_then(|text| seal::lock(&text, password)).is_some_and(|text| std::fs::write(&file, text).is_ok());
        self.notice(window, &if written { say!("{0} passwords were written to a locked file. Without its password nobody can open it, not even you.", list.len()) } else { tr("The file couldn't be written.") });
    }

    pub(super) fn unlock_passwords(&mut self, window: WindowId, password: &str) {
        let Some(file) = self.locked.take() else { return };
        match seal::unlock(&file, password).and_then(|text| serde_json::from_str::<Vec<(String, String, String)>>(&text).ok()) {
            Some(list) => self.bring_in(window, list, 0),
            None => {
                self.locked = Some(file);
                self.notice(window, "That password doesn't open the file.");
            }
        }
    }

    /// Reads a file that another browser wrote.
    pub(super) fn import_passwords(&mut self, window: WindowId) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let downloads = window::downloads_folder();
        let Some(file) = window::choose_in(hwnd, "Choose the password file you exported", Some(("Password files (*.csv; *.dustkeys)", "*.csv;*.dustkeys")), downloads.as_deref()) else { return };
        // Do not alter a secret by replacing invalid text, or let an accidental huge file hold the UI.
        use std::io::Read;
        const MAX: u64 = 16 * 1024 * 1024;
        let mut bytes = Vec::new();
        let read = std::fs::File::open(&file).and_then(|f| f.take(MAX + 1).read_to_end(&mut bytes));
        if read.is_err() { return self.notice(window, "The password file couldn't be read. Choose the exported file again.") }
        if bytes.len() as u64 > MAX { return self.notice(window, "This password file is too large. Choose an export smaller than 16 MB.") }
        let Ok(text) = String::from_utf8(bytes) else { return self.notice(window, "This file isn't UTF-8 text. Export a new CSV from Google Password Manager and choose that file.") };
        if seal::is_locked(&text) {
            self.locked = Some(text);
            if let Some(w) = self.window(window) {
                w.send(&json!({ "type": "locked" }));
            }
            return;
        }
        let (found, skipped) = read_csv_report(&text);
        self.bring_in(window, found, skipped);
    }

    fn bring_in(&mut self, window: WindowId, found: Vec<(String, String, String)>, unsupported: usize) {
        if found.is_empty() {
            return self.notice(window, "No passwords were found in that file. It should be the CSV file that your other browser exports.");
        }
        let sealed: Option<Vec<_>> = found.into_iter().map(|(site, user, secret)| Some((site, user, seal::seal(&secret)?))).collect();
        let Some(sealed) = sealed else { return self.notice(window, "Windows couldn't protect these passwords. Nothing was imported.") };
        match self.passwords.bring_all(sealed, site::now()) {
            Ok((added, skipped)) => self.notice(window, &say!("Imported {0} passwords. Skipped {1} duplicate, unsupported or excess entries. Existing passwords were kept. Delete your exported CSV after importing.", added, skipped + unsupported)),
            failed => self.check(failed.map(|_| ())),
        }
        self.send_passwords(window);
    }
}

fn leaked(prints: Vec<(usize, String)>) -> Option<Vec<usize>> {
    use crate::web::{Place, Web};
    let web = Web::new(8000).ok()?;
    let (mut lists, mut found) = (HashMap::<String, String>::new(), Vec::new());
    for (id, print) in prints {
        let (start, rest) = print.split_at(5);
        if !lists.contains_key(start) {
            let own = if window::in_background() { Some(crate::store::test_store()?.port()?) } else { None };
            let place = own.map_or(Place { host: LEAKS, port: 443, secure: true }, |port| Place { host: "127.0.0.1", port, secure: false });
            // With this the size of the answer tells nobody on the way anything either.
            let list = web.get_with(&place, &format!("/range/{start}"), 512 * 1024, "Add-Padding: true\r\n").ok()?;
            lists.insert(start.to_owned(), String::from_utf8_lossy(&list).into_owned());
        }
        if passwords::is_leaked(&lists[start], rest) {
            found.push(id);
        }
    }
    Some(found)
}
