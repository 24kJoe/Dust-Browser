//! What each site may do, as the person chose it. Nothing here lets a site do more than `permission` allows to be asked for.

use crate::{address::is_local, json_file};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::{Path, PathBuf}};
use url::Url;

/// Everything that can be chosen for a site. The last two need no question: pages may play sound, and may not open windows by themselves.
pub const KINDS: [&str; 8] = ["Camera", "Microphone", "Geolocation", "Notifications", "ClipboardRead", "MultipleDownloads", "Popups", "Sound"];
const SITE_LIMIT: usize = 1000;

/// The known name of a kind, or none for one that cannot be chosen.
pub fn kind(name: &str) -> Option<&'static str> {
    KINDS.into_iter().find(|k| *k == name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub allow: bool,
    /// When the site last used it, in seconds since 1970.
    #[serde(default)]
    pub used: Option<u64>,
    /// For notifications: the sound of this site. Empty for the one that all have.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sound: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Rules {
    /// Kinds that no site may use or ask for, unless a rule of its own says so.
    blocked: Vec<String>,
    sites: BTreeMap<String, BTreeMap<String, Rule>>,
}

pub struct SiteRules {
    path: PathBuf,
    data: Rules,
}

/// The name under which a site is kept. Only websites have one.
pub fn site_of(url: &Url) -> Option<String> {
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()).then(|| url.origin().ascii_serialization())
}

/// A site that has cookies on a page, and how many. `own` is the site the page itself belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CookieSite {
    pub name: String,
    pub count: usize,
    pub own: bool,
}

/// Whether a cookie's domain is this site or a part of it.
pub fn is_part_of(domain: &str, site: &str) -> bool {
    let domain = domain.trim_start_matches('.');
    domain == site || domain.strip_suffix(site).is_some_and(|rest| rest.ends_with('.'))
}

/// Puts cookies together by site, from the domain of each. The page's own site comes first, then those with the most.
pub fn cookie_sites<'a>(host: &str, domains: impl IntoIterator<Item = &'a str>) -> Vec<CookieSite> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for domain in domains {
        *counts.entry(domain.trim_start_matches('.')).or_default() += 1;
    }
    let mut sites: Vec<CookieSite> = Vec::new();
    // The shorter names first, so that a part finds the site it belongs to.
    let mut names: Vec<_> = counts.into_iter().filter(|(name, _)| !name.is_empty()).collect();
    names.sort_by_key(|(name, _)| name.len());
    for (name, count) in names {
        match sites.iter_mut().find(|s| is_part_of(name, &s.name)) {
            Some(site) => site.count += count,
            None => sites.push(CookieSite { name: name.into(), count, own: is_part_of(host, name) || is_part_of(name, host) }),
        }
    }
    sites.sort_by(|a, b| b.own.cmp(&a.own).then(b.count.cmp(&a.count)).then(a.name.cmp(&b.name)));
    sites
}

/// Over an open connection anyone on the way could pose as the site, so an "allow" for something private counts for nothing there.
fn may_keep(site: &str, kind: &str, allow: bool) -> bool {
    let Ok(url) = Url::parse(site) else { return false };
    site_of(&url).is_some_and(|name| name == site) && KINDS.contains(&kind)
        && (!allow || matches!(kind, "Popups" | "Sound") || url.scheme() == "https" || is_local(&url))
}

impl SiteRules {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("site-rules.json");
        let mut data: Rules = json_file::load(&path)?;
        data.blocked.retain(|k| KINDS.contains(&k.as_str()));
        for (site, rules) in &mut data.sites {
            rules.retain(|kind, rule| may_keep(site, kind, rule.allow));
        }
        data.sites.retain(|_, rules| !rules.is_empty());
        Ok(Self { path, data })
    }

    fn save(&self) -> io::Result<()> {
        json_file::save(&self.path, &self.data)
    }

    /// What was chosen for this site itself.
    pub fn rule(&self, site: &str, kind: &str) -> Option<&Rule> {
        self.data.sites.get(site)?.get(kind)
    }

    /// What holds for this site: its own rule, or the one for all sites. Without either it is asked, or happens as usual.
    pub fn answer(&self, site: &str, kind: &str) -> Option<bool> {
        self.rule(site, kind).map(|r| r.allow).or_else(|| self.is_blocked(kind).then_some(false))
    }

    pub fn is_blocked(&self, kind: &str) -> bool {
        self.data.blocked.iter().any(|k| k == kind)
    }

    pub fn block_everywhere(&mut self, kind: &str, on: bool) -> io::Result<()> {
        self.data.blocked.retain(|k| k != kind);
        if on && KINDS.contains(&kind) {
            self.data.blocked.push(kind.to_owned());
        }
        self.save()
    }

    /// Without an answer the site goes back to what holds for all sites.
    pub fn set(&mut self, site: &str, kind: &str, allow: Option<bool>) -> io::Result<()> {
        match allow {
            Some(allow) if !may_keep(site, kind, allow) => return Ok(()),
            Some(allow) => {
                if !self.data.sites.contains_key(site) && self.data.sites.len() >= SITE_LIMIT {
                    return Err(io::Error::other("there are too many sites with their own permissions"));
                }
                let rules = self.data.sites.entry(site.to_owned()).or_default();
                let (used, sound) = rules.get(kind).map(|r| (r.used, r.sound.clone())).unwrap_or_default();
                rules.insert(kind.to_owned(), Rule { allow, used, sound });
            }
            None => {
                if let Some(rules) = self.data.sites.get_mut(site) {
                    rules.remove(kind);
                }
                self.data.sites.retain(|_, rules| !rules.is_empty());
            }
        }
        self.save()
    }

    /// The sound of a site's notifications. Without a name it has the usual one again.
    pub fn set_sound(&mut self, site: &str, name: &str) -> io::Result<()> {
        match self.data.sites.get_mut(site).and_then(|r| r.get_mut("Notifications")) {
            Some(rule) => rule.sound = crate::tunes::known(name).unwrap_or_default().to_owned(),
            None => return Ok(()),
        }
        self.save()
    }

    /// Notes that the site has just used what it is allowed.
    pub fn used(&mut self, site: &str, kind: &str, now: u64) -> io::Result<()> {
        match self.data.sites.get_mut(site).and_then(|r| r.get_mut(kind)) {
            Some(rule) if rule.allow => rule.used = Some(now),
            _ => return Ok(()),
        }
        self.save()
    }

    pub fn all(&self) -> impl Iterator<Item = (&str, &BTreeMap<String, Rule>)> {
        self.data.sites.iter().map(|(site, rules)| (site.as_str(), rules))
    }

    pub fn forget(&mut self, site: &str) -> io::Result<()> {
        self.data.sites.remove(site);
        self.save()
    }

    /// Forgets what was chosen for single sites. What holds for all of them stays.
    pub fn forget_sites(&mut self) -> io::Result<()> {
        self.data.sites.clear();
        self.save()
    }
}
