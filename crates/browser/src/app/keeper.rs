//! Saved passwords: when to offer to save one, filling it in, and the list of them.

use super::*;
use crate::{guard, seal};
use browser_core::{passwords::{self, read_csv}, site_rules::site_of};

const MANAGE: usize = 1_000_000;
/// Windows is not asked again who is there for this long.
const SURE: Duration = Duration::from_secs(3 * 60);

/// What was typed to sign in, until the page shows whether it worked.
pub struct Typed {
    pub site: String,
    pub user: String,
    pub secret: String,
}

/// What the person wants once it is clear that it is them.
#[derive(Clone, Copy)]
pub enum Wish {
    Show(usize),
    Copy(usize),
}

impl App {
    pub(super) fn signed_in(&mut self, tab: TabId, site: String, user: String, secret: String) {
        if !self.settings.save_passwords() || secret.is_empty() || !passwords::may_keep(&site) || self.passwords.is_never(&site) {
            return;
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
        let id = self.id();
        let Some(typed) = self.find_tab(tab).and_then(|t| t.typed.take()) else { return };
        let new = !self.passwords.of(&typed.site).iter().any(|l| l.user == typed.user);
        if let Some(t) = self.find_tab(tab) {
            t.prompts.retain(|(_, p)| !matches!(p, Prompt::Password { .. }));
            t.prompts.push_back((id, Prompt::Password { typed, new }));
        }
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
    pub(super) fn field_clicked(&mut self, tab: TabId, context: i64, site: String, [x, y, w, h]: [i32; 4]) {
        let Some(window) = self.window_of(tab).filter(|w| w.active == tab) else { return };
        let from = window.last_layout.map_or(0, |(_, site, ..)| site.left);
        let (id, top) = (window.id, if window.fullscreen.is_some() { 0 } else { window::top_strip(window.hwnd) + window.chrome_height });
        // What the page itself could be made to say counts for nothing here: the engine knows best where it is.
        if self.find_tab(tab).is_none_or(|t| !t.is_web() || t.committed.as_ref().and_then(site_of).as_ref() != Some(&site)) {
            return;
        }
        let logins = self.passwords.of(&site);
        if logins.is_empty() || !passwords::may_keep(&site) {
            return;
        }
        let rows: Vec<_> = logins.iter().map(|l| json!({ "id": l.id, "user": if l.user.is_empty() { tr("No name") } else { l.user.clone() } })).collect();
        let host = Url::parse(&site).map(|u| display_host(&u)).unwrap_or_default();
        let content = json!({ "type": "accounts", "rows": rows, "host": host, "manage": MANAGE, "width": w });
        self.open_popup(id, Anchor { x: x + from, y: y + h + top + 4, side: Side::Left }, Kind::Accounts { tab, context, site }, content);
    }

    pub(super) fn field_left(&mut self) {
        if self.popup.open().is_some_and(|o| matches!(o.kind, Kind::Accounts { .. })) && !self.popup.takes_keyboard() {
            self.popup.close();
        }
    }

    pub(super) fn account_chosen(&mut self, window: WindowId, tab: TabId, context: i64, site: &str, id: usize) {
        if id == MANAGE {
            return self.settings_at(window, "passwords");
        }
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
            json!({ "id": l.id, "host": host, "site": l.site, "user": l.user, "at": l.at, "used": l.used, "icon": self.icon_for(&l.site) })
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
        if answer.unwrap_or_else(|| self.ask(hwnd, "Anyone who can see your screen will be able to read this password. Go on?", "Go on")) {
            self.sure = Some(Instant::now());
            self.grant(window, wish);
        }
    }

    fn grant(&mut self, window: WindowId, wish: Wish) {
        let (Wish::Show(id) | Wish::Copy(id)) = wish;
        let Some(secret) = self.passwords.get(id).and_then(|l| seal::open(&l.sealed)) else {
            return self.notice(window, "This password can't be read. It was saved by another Windows account.");
        };
        let Some(w) = self.window(window) else { return };
        match wish {
            Wish::Show(_) => w.send(&json!({ "type": "secret", "id": id, "text": secret })),
            Wish::Copy(_) => {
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

    /// Reads a file that another browser wrote.
    pub(super) fn import_passwords(&mut self, window: WindowId) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let Some(file) = window::choose(hwnd, "Choose the file with your passwords", Some(("Passwords (*.csv)", "*.csv"))) else { return };
        let found = std::fs::read(&file).map(|bytes| read_csv(&String::from_utf8_lossy(&bytes))).unwrap_or_default();
        if found.is_empty() {
            return self.notice(window, "No passwords were found in that file. It should be the CSV file that your other browser exports.");
        }
        let sealed = found.into_iter().filter_map(|(site, user, secret)| Some((site, user, seal::seal(&secret)?))).collect();
        match self.passwords.put_all(sealed, site::now()) {
            Ok(count) => self.notice(window, &if count == 1 { tr("1 password was brought in. Delete the file now, as anyone can read it.") } else { say!("{0} passwords were brought in. Delete the file now, as anyone can read it.", count) }),
            failed => self.check(failed.map(|_| ())),
        }
        self.send_passwords(window);
    }
}
