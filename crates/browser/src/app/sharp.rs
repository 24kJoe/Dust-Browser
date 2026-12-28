//! Sharp pictures for the sites on the homepage. A tab only needs a tiny one, which looks washed out as a tile.
//! Dust asks the front page of such a site once, without cookies, and only for sites that someone put there.

use super::*;
use crate::web::{Place, Problem, Web};
use browser_core::{address::is_local, icon_links::{icon_links, picture_kind}};

const PAGE_LIMIT: usize = 3_000_000;
const FILE_LIMIT: usize = 400_000;
const SHARP_LIMIT: usize = 90_000;

impl App {
    /// The picture for a tile: the sharp one when there is one.
    pub(super) fn tile_icon(&self, page: &str) -> Option<String> {
        let sharp = Url::parse(page).ok().and_then(|u| self.sharp.get(u.host_str()?).filter(|p| !p.is_empty()).map(str::to_owned));
        sharp.or_else(|| self.icon_for(page))
    }

    /// Looks for the pictures that are not there yet, once for each site and each start.
    pub(super) fn sharpen(&mut self) {
        let sites: Vec<Url> = self.sites.all().iter().filter(|s| s.picture.is_empty()).filter_map(|s| Url::parse(&s.url).ok()).collect();
        let mut wanted = Vec::new();
        for site in sites {
            let Some(host) = site.host_str() else { continue };
            // The tests reach no website but their own.
            if self.sharp.get(host).is_some() || self.sharpening.contains(host) || window::in_background() && !is_local(&site) {
                continue;
            }
            self.sharpening.insert(host.to_owned());
            wanted.push(site);
        }
        if wanted.is_empty() {
            return;
        }
        let to = dispatcher().0 as isize;
        std::thread::spawn(move || {
            let Ok(web) = Web::new(8000) else { return };
            for site in wanted {
                if let (Some(host), Some(pictures)) = (site.host_str().map(str::to_owned), look_for(&web, &site)) {
                    tell_from_afar(to, Distant::SharpIcons { host, pictures });
                }
            }
        });
    }

    /// The window draws them, because it can read every kind of picture.
    pub(super) fn heard_sharp(&mut self, host: String, pictures: Vec<String>) {
        if pictures.is_empty() {
            return self.keep_sharp(host, String::new());
        }
        if let Some(w) = self.windows.iter().find(|w| !w.private) {
            w.send(&json!({ "type": "sharpen", "host": host, "pictures": pictures }));
        }
    }

    pub(super) fn keep_sharp(&mut self, host: String, picture: String) {
        let ours = self.sites.all().iter().any(|s| Url::parse(&s.url).is_ok_and(|u| u.host_str() == Some(&host)));
        if !ours || picture.len() > SHARP_LIMIT || !(picture.is_empty() || browser_core::look::is_picture(&picture)) {
            return;
        }
        let saved = self.sharp.set(&host, &picture);
        self.check(saved);
        let showing: Vec<WindowId> = self.windows.iter().filter(|w| !w.private && w.tabs.iter().any(|t| t.id == w.active && t.view == View::Start)).map(|w| w.id).collect();
        showing.into_iter().for_each(|w| self.send_home(w));
    }
}

/// Nothing when the site can't be reached now, so that it is asked again another time.
fn look_for(web: &Web, site: &Url) -> Option<Vec<String>> {
    let front = site.join("/").ok()?;
    let html = match load(web, &front, PAGE_LIMIT) {
        Ok(html) => String::from_utf8_lossy(&html).into_owned(),
        Err(Problem::Offline(_)) => return None,
        Err(_) => String::new(),
    };
    let mut pictures = Vec::new();
    // A website must not make Dust ask something in the person's own network, or go without encryption.
    for link in icon_links(&html, &front).into_iter().filter(|u| is_local(u) == is_local(&front) && (u.scheme() == "https" || front.scheme() == "http")) {
        if let Ok(file) = load(web, &link, FILE_LIMIT) && let Some(kind) = picture_kind(&file) {
            pictures.push(format!("data:{kind};base64,{}", STANDARD.encode(file)));
            if pictures.len() == 2 {
                break;
            }
        }
    }
    Some(pictures)
}

fn load(web: &Web, url: &Url, largest: usize) -> std::result::Result<Vec<u8>, Problem> {
    let secure = url.scheme() == "https";
    let place = Place { host: url.host_str().unwrap_or_default(), port: url.port_or_known_default().unwrap_or(if secure { 443 } else { 80 }), secure };
    let path = match url.query() { Some(q) => format!("{}?{q}", url.path()), None => url.path().to_owned() };
    web.get(&place, &path, largest)
}
