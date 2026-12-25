//! HTTPS first. One policy per tab; a window's tabs share the sites you chose to continue to. Nothing is written to disk.

use crate::address::is_local;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
};
use url::Url;

const BOUNCE_LIMIT: usize = 5;
const BOUNCE_WINDOW: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpsAction {
    Allow,
    Upgrade,
    Warn,
}

#[derive(Default)]
pub struct HttpsPolicy {
    upgraded: HashSet<String>,
    allowed: Rc<RefCell<HashSet<String>>>,
    recent: HashMap<String, Vec<Instant>>,
}

impl HttpsPolicy {
    pub fn for_another_tab(&self) -> Self {
        Self { allowed: self.allowed.clone(), ..Self::default() }
    }

    /// `fresh` means a person started this navigation, so earlier attempts don't count against it.
    pub fn decide(&mut self, url: &Url, fresh: bool) -> HttpsAction {
        let host = url.host_str().unwrap_or_default().to_owned();
        if fresh {
            self.upgraded.remove(&host);
        }
        if self.may_send(url) {
            return HttpsAction::Allow;
        }
        // The same host on http again means its https address sent us back.
        if self.upgraded.contains(&host) {
            return HttpsAction::Warn;
        }
        let recent = self.recent.entry(host.clone()).or_default();
        recent.retain(|at| at.elapsed() < BOUNCE_WINDOW);
        if recent.len() >= BOUNCE_LIMIT {
            return HttpsAction::Warn;
        }
        recent.push(Instant::now());
        self.upgraded.insert(host);
        HttpsAction::Upgrade
    }

    /// Whether a request to this address may leave the computer at all. Changes nothing.
    pub fn may_send(&self, url: &Url) -> bool {
        url.scheme() != "http" || is_local(url) || self.allowed.borrow().contains(url.host_str().unwrap_or_default())
    }

    pub fn upgrade_failed(&mut self, host: &str) {
        self.upgraded.insert(host.to_ascii_lowercase());
    }

    pub fn allow_insecure(&mut self, host: &str) {
        self.allowed.borrow_mut().insert(host.to_ascii_lowercase());
    }

    /// Call when the attempt is over: a page loaded, or the attempt was given up.
    pub fn settle(&mut self) {
        self.upgraded.clear();
    }
}
