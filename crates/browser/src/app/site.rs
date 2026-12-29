//! What is behind the lock: the connection, what the site may do, and what it has stored. Also the rules for all sites.

use super::*;
use browser_core::{permission::{self, PermissionAction}, site_rules::{self, CookieSite, KINDS, site_of}};

/// Lets the site show its advertisements, or not.
const FREE: usize = 50;
const TOGGLE: usize = 100;
const RESET: usize = 200;
const PICK: usize = 300;
const FORGET: usize = 1000;

pub(super) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// How the connection of this tab's page is shown.
pub(super) fn security(w: &Window, t: &Tab) -> &'static str {
    if t.view==View::Source { return "local" }
    let loaded = t.committed.is_some() && !t.error_page;
    match t.url() {
        None => "none",
        Some(u) if u.host_str().is_some_and(|h| w.bad_hosts.contains(h)) => "insecure",
        // The lock is only for a page that has really loaded and that the engine itself found secure.
        Some(u) if u.scheme() == "https" => match &t.connection {
            Some(c) if loaded => if c.secure { "secure" } else { "insecure" },
            _ => "none",
        },
        Some(u) if is_local(u) || u.scheme() == "chrome-extension" => "local",
        Some(_) => "insecure",
    }
}

impl App {
    /// What holds for this site in this tab. What was answered for the tab comes first, and a private window never uses what was allowed elsewhere.
    pub(super) fn right(&self, private: bool, tab: &Tab, site: &str, kind: &'static str) -> Option<bool> {
        let kept = self.rules.answer(site, kind).filter(|allow| !(private && *allow));
        tab.decisions.get(&(site.to_owned(), kind)).copied().or(kept)
    }

    fn showing(&self, window: WindowId) -> Option<(&Window, &Tab, String)> {
        let w = self.windows.iter().find(|w| w.id == window)?;
        let t = w.tabs.iter().find(|t| t.id == w.active && t.is_web())?;
        Some((w, t, site_of(t.page()?)?))
    }

    pub(super) fn site_menu(&mut self, window: WindowId, anchor: Anchor) {
        let Some((_, t, site)) = self.showing(window) else { return };
        let (tab, url) = (t.id, t.page().map(Url::to_string).unwrap_or_default());
        if let Some(core) = &t.core {
            let _ = engine::check_connection(core);
            let _ = engine::count_cookies(core, tab, &url);
        }
        self.show_site(window, tab, site, anchor);
    }

    fn show_site(&mut self, window: WindowId, tab: TabId, site: String, anchor: Anchor) {
        let Some((w, t, now)) = self.showing(window) else { return };
        if (t.id, &now) != (tab, &site) {
            self.popup.close();
            return;
        }
        let page = t.page();
        let secure = page.is_some_and(|u| u.scheme() == "https" || is_local(u));
        let rights: Vec<_> = KINDS.into_iter().enumerate().map(|(i, kind)| {
            let rule = self.rules.rule(&site, kind).filter(|r| !(w.private && r.allow));
            json!({
                "at": i, "kind": kind, "now": self.right(w.private, t, &site, kind),
                // Whether it holds only for this tab, or for the site from now on.
                "brief": t.decisions.contains_key(&(site.clone(), kind)), "own": rule.is_some(), "used": rule.and_then(|r| r.used),
                "possible": secure || matches!(kind, "Popups" | "Sound"),
            })
        }).collect();
        let content = json!({
            "type": "site", "host": page.map(display_host), "security": security(w, t), "rights": rights, "is_private": w.private, "stale": t.stale,
            "https": page.is_some_and(|u| u.scheme() == "https"), "bad_certificate": page.and_then(Url::host_str).is_some_and(|h| w.bad_hosts.contains(h)),
            "certificate": t.connection.as_ref().and_then(|c| c.certificate.as_ref()), "cookies": t.cookies, "tracking": self.settings.tracking(),
            "ads": self.settings.watches().then(|| json!({ "on": page.is_some_and(crate::guard::works_on), "stopped": crate::guard::stopped(tab) })),
        });
        self.open_popup(window, anchor, Kind::Site(tab, site), content);
    }

    /// The menu shows something of this tab that has just changed.
    pub(super) fn site_changed(&mut self, tab: TabId) {
        if let Some((window, anchor, site)) = self.popup.open().and_then(|o| match &o.kind {
            Kind::Site(t, site) if *t == tab => Some((o.window, o.anchor, site.clone())),
            _ => None,
        }) {
            self.show_site(window, tab, site, anchor);
        }
    }

    pub(super) fn cookies_counted(&mut self, tab: TabId, sites: Vec<CookieSite>) {
        if let Some(t) = self.find_tab(tab) {
            t.cookies = Some(sites);
        }
        self.site_changed(tab);
    }

    /// Another page belongs to another site, so what the menu says is over.
    pub(super) fn site_left(&mut self, tab: TabId) {
        if self.popup.open().is_some_and(|o| matches!(&o.kind, Kind::Site(t, _) if *t == tab)) {
            self.popup.close();
        }
    }

    /// Switches in the menu can be pressed one after the other, so it stays open. Says whether this was one.
    pub(super) fn switched_in_site(&mut self, turn: usize, id: usize) -> bool {
        if id == FREE && let Some(tab) = self.popup.current(turn).and_then(|o| if let Kind::Site(tab, _) = &o.kind { Some(*tab) } else { None }) {
            self.free_site(tab);
            self.site_changed(tab);
            return true;
        }
        let Some((window, anchor, tab, site)) = self.popup.current(turn).filter(|_| id >= TOGGLE).and_then(|o| match &o.kind {
            Kind::Site(tab, site) => Some((o.window, o.anchor, *tab, site.clone())),
            _ => None,
        }) else { return false };
        let Some((w, t, now)) = self.showing(window) else { return true };
        if t.id == tab && now == site {
            // The cookies of one site. The menu stays, and tells when they are gone.
            if let Some(at) = id.checked_sub(FORGET) {
                let url = t.page().map(Url::to_string).unwrap_or_default();
                let name = t.cookies.as_ref().and_then(|c| c.get(at)).map(|c| c.name.clone());
                if let (Some(core), Some(name)) = (&t.core, name) && engine::clear_site(core, tab, &url, Some(name)).is_err() {
                    post(Event::SiteCleared { tab, ok: false, whole: false });
                }
                return true;
            }
            let usual = |kind| kind == "Sound";
            let (at, choice) = match id {
                PICK.. => ((id - PICK) / 3, match (id - PICK) % 3 { 0 => None, 1 => Some(true), _ => Some(false) }),
                RESET.. => (id - RESET, None),
                _ => (id - TOGGLE, KINDS.get(id - TOGGLE).map(|kind| !self.right(w.private, t, &site, kind).unwrap_or(usual(*kind)))),
            };
            if let Some(kind) = KINDS.get(at) {
                self.set_right(window, tab, &site, kind, choice);
            }
        }
        self.show_site(window, tab, site, anchor);
        true
    }

    /// A private window keeps the choice only as long as the tab is open.
    fn set_right(&mut self, window: WindowId, tab: TabId, site: &str, kind: &'static str, allow: Option<bool>) {
        let private = self.window(window).is_none_or(|w| w.private);
        if let Some(t) = self.find_tab(tab) {
            t.decisions.remove(&(site.to_owned(), kind));
            if let (true, Some(allow)) = (private, allow) {
                t.decisions.insert((site.to_owned(), kind), allow);
            }
            // Sound changes at once, and nothing opens until a page asks for it. The rest is asked only by a fresh page.
            t.stale |= !matches!(kind, "Popups" | "Sound");
        }
        if !private {
            let saved = self.rules.set(site, kind, allow);
            self.check(saved);
        }
        self.settle_sounds();
    }

    pub(super) fn site_chosen(&mut self, window: WindowId, tab: TabId, site: &str, id: usize) {
        match id {
            1 => self.settings_at(window, "sites"),
            2 => self.settings_at(window, "privacy"),
            3 => self.command(window, Command::Reload),
            4 => {
                let Some((_, t, now)) = self.showing(window) else { return };
                if (t.id, now.as_str()) != (tab, site) {
                    return;
                }
                let url = t.page().map(Url::to_string).unwrap_or_default();
                if t.core.as_ref().is_none_or(|core| engine::clear_site(core, tab, &url, None).is_err()) {
                    post(Event::SiteCleared { tab, ok: false, whole: true });
                }
            }
            _ => {}
        }
    }

    pub(super) fn site_cleared(&mut self, tab: TabId, ok: bool, whole: bool) {
        let Some(t) = self.find_tab(tab) else { return };
        if ok && !whole {
            // The page still holds what it read before, so it says that it should be loaded again.
            t.stale = true;
            let url = t.page().map(Url::to_string).unwrap_or_default();
            if let Some(core) = &t.core {
                let _ = engine::count_cookies(core, tab, &url);
            }
            return;
        }
        t.cookies = None;
        if let Some(core) = t.core.as_ref().filter(|_| ok) {
            unsafe {
                let _ = core.Reload();
            }
        }
        if let Some(id) = self.window_of(tab).map(|w| w.id) {
            self.notice(id, if ok { "Cookies and site data deleted." } else { "The site's data couldn't be deleted. Try again." });
        }
    }

    // What sites ask for

    pub(super) fn permission_asked(&mut self, tab: TabId, request: PermissionRequest) {
        let id = self.id();
        let Some(w) = self.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == tab)) else { return };
        let Some(t) = w.tabs.iter().find(|t| t.id == tab) else { return };
        let site = request.origin.origin().ascii_serialization();
        // What was allowed for good counts for the site itself, not for a part of it inside another site's page.
        let own = t.committed.as_ref().and_then(site_of).is_some_and(|s| s == site);
        let answer = self.right(w.private, t, &site, request.kind).filter(|allow| !allow || own || t.decisions.contains_key(&(site.clone(), request.kind)));
        let private = w.private;
        match answer {
            Some(true) => {
                if !private {
                    let saved = self.rules.used(&site, request.kind, now());
                    self.check(saved);
                }
                request.allow();
            }
            Some(false) => {}
            None => if let Some(t) = self.find_tab(tab) {
                // The site asks by itself now.
                if request.kind == "Notifications" {
                    t.prompts.retain(|(_, p)| !matches!(p, Prompt::News { .. }));
                }
                t.prompts.push_back((id, Prompt::Permission(request)));
            },
        }
    }

    /// Whether the answer to this question may be kept for the site.
    pub(super) fn may_always(private: bool, tab: &Tab, request: &PermissionRequest) -> bool {
        !private && permission::decide(request.kind, &request.origin) == PermissionAction::Ask
            && tab.committed.as_ref().is_some_and(|page| page.origin() == request.origin.origin())
    }

    pub(super) fn permission_answered(&mut self, window: WindowId, tab: TabId, request: PermissionRequest, allow: bool, always: bool) {
        let private = self.window(window).is_none_or(|w| w.private);
        let site = request.origin.origin().ascii_serialization();
        let Some(t) = self.find_tab(tab) else { return };
        if allow && always && Self::may_always(private, t, &request) {
            let saved = self.rules.set(&site, request.kind, Some(true)).and_then(|()| self.rules.used(&site, request.kind, now()));
            self.check(saved);
        } else {
            t.decisions.insert((site, request.kind), allow);
        }
        if allow {
            request.allow();
        }
    }

    /// What a page's own window comes to: opened, dropped, or asked about.
    pub(super) fn popup_right(&self, tab: TabId) -> Option<bool> {
        let w = self.windows.iter().find(|w| w.tabs.iter().any(|t| t.id == tab))?;
        let t = w.tabs.iter().find(|t| t.id == tab)?;
        self.right(w.private, t, &site_of(t.committed.as_ref()?)?, "Popups")
    }

    /// Silences what should be silent, and gives back the sound that Dust itself took away.
    pub(super) fn settle_sounds(&mut self) {
        let hush = self.settings.focus_hush();
        let wanted: Vec<(TabId, bool)> = self.windows.iter().flat_map(|w| w.tabs.iter().map(move |t| (w, t))).map(|(w, t)| {
            let site = t.committed.as_ref().and_then(site_of);
            let ruled = site.is_some_and(|site| self.right(w.private, t, &site, "Sound") == Some(false));
            (t.id, ruled || t.view == View::Enough || hush && w.only.is_some_and(|only| only != t.id))
        }).collect();
        for (tab, silent) in wanted {
            if let Some(t) = self.find_tab(tab) {
                t.hush(silent);
            }
        }
    }

    // The rules for all sites, on the settings page

    pub(super) fn send_rules(&mut self, window: WindowId) {
        let blocked: Vec<_> = KINDS.into_iter().filter(|k| self.rules.is_blocked(k)).collect();
        let sites: Vec<_> = self.rules.all().map(|(site, rules)| {
            let host = Url::parse(site).map(|u| display_host(&u)).unwrap_or_default();
            json!({ "site": site, "host": host, "icon": self.icon_for(site), "rules": rules })
        }).collect();
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "rules", "blocked": blocked, "sites": sites }));
        }
    }

    pub(super) fn change_rules(&mut self, window: WindowId, change: RuleChange) {
        let hwnd = self.window(window).map(|w| w.hwnd).unwrap_or_default();
        let saved = match change {
            RuleChange::Look => Ok(()),
            RuleChange::Everywhere { kind, block } => match site_rules::kind(&kind) {
                Some(kind) => self.rules.block_everywhere(kind, block),
                None => Ok(()),
            },
            RuleChange::Site { site, kind, allow } => match site_rules::kind(&kind) {
                Some(kind) => self.rules.set(&site, kind, allow),
                None => Ok(()),
            },
            RuleChange::Tune { site, tune } => self.rules.set_sound(&site, &tune),
            RuleChange::Forget { site } => self.rules.forget(&site),
            RuleChange::ForgetAll => if self.ask(hwnd, "Forget what you allowed and blocked for every site? They will ask again.", "Forget all") { self.rules.forget_sites() } else { Ok(()) },
        };
        self.check(saved);
        self.settle_sounds();
        self.settle_notices();
        self.send_rules(window);
    }
}
