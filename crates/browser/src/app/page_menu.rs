//! The menu for a place in a page. Dust decides what is in it; the engine only does what it alone can, such as pasting.

use super::*;
use serde_json::Value;

/// Dust's own lines start here. The engine's numbers are much smaller.
const OWN: usize = 1_000_000;
/// Better words for one that looks wrong.
const SPELLING: usize = 100;
/// How much of the selected text the menu shows.
const SHOWN: usize = 28;

/// The open menu of a page, with what was under the mouse.
pub struct PageMenu {
    tab: TabId,
    request: MenuRequest,
    under: Under,
    /// Words to write instead of the selected one.
    better: Vec<String>,
}

fn own(id: usize, icon: &str, label: &str) -> Value {
    line(OWN + id, icon, label)
}

fn short(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > SHOWN { format!("{}\u{2026}", text.chars().take(SHOWN).collect::<String>().trim_end()) } else { text }
}

/// Addresses that a tab of Dust's own may open.
fn opens(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "data" | "blob"))
}

impl App {
    pub(super) fn source_ready(&mut self, window: WindowId, url: String, text: Option<String>) {
        let Some(text)=text else {return self.notice(window,"Page source is unavailable. Reload the page and try again.")};
        let id=self.id();
        let Some(w)=self.window(window) else {return};
        let mut tab=Tab::new(id,None,w.policy.for_another_tab());tab.view=View::Source;tab.pending=Url::parse(&format!("view-source:{url}")).ok();tab.source=Some((url,text));
        w.tabs.push(tab);self.select(window,id);
    }
    pub(super) fn page_menu(&mut self, tab: TabId, request: MenuRequest, items: &[MenuItem], under: Under, x: i32, y: i32) {
        let private = self.window_of(tab).is_some_and(|w| w.private);
        let engine = search::engine_name(self.search_prefix(private)).unwrap_or("the web");
        let bookmarked = self.windows.iter().flat_map(|w| &w.tabs).find(|t| t.id == tab).and_then(|t| t.page()).is_some_and(|u| self.favorites.contains(u.as_str()));
        // A page nobody is looking at has no menu.
        self.part_entered(tab);
        let at_home = self.windows.iter().flat_map(|w| &w.tabs).find(|t| t.id == tab).and_then(|t| t.page()).is_some_and(|u| self.sites.all().iter().any(|s| s.url == u.as_str()));
        let Some(w) = self.window_of(tab).filter(|w| w.active == tab) else { return };
        let (from, top) = w.last_layout.map_or((0, 0), |(_, site, ..)| (site.left, site.top));
        let (window, focused) = (w.id, w.only.is_some());
        let Some(t) = w.tab() else { return };
        let (back, forward, readable) = (t.can_back(), t.can_forward(), t.readable);
        let public = t.page().is_some_and(|u| matches!(u.scheme(), "http" | "https") && !is_local(u));

        // The engine's own lines, under their names.
        let its = |name: &str, icon: &str, label: &str| items.iter().find(|i| i.name == name && i.id != 0).map(|i| {
            let mut row = line(i.id as usize, icon, label);
            row["disabled"] = (!i.enabled).into();
            if i.checked { row["checked"] = true.into(); }
            row
        });
        let mut content = json!({ "type": "menu", "page": true });
        let mut groups: Vec<Vec<Value>> = Vec::new();
        let mut better = Vec::new();

        if under.editable {
            // They always stand at the same place. What the engine doesn't offer here can't be pressed.
            let there = |name: &str, label: &str| its(name, name, label).unwrap_or_else(|| { let mut row = own(0, name, label); row["disabled"] = true.into(); row });
            content["strip"] = json!([there("cut", "Cut\tCtrl+X"), there("copy", "Copy\tCtrl+C"), there("paste", "Paste\tCtrl+V"), there("undo", "Undo\tCtrl+Z"), there("redo", "Redo\tCtrl+Y")]);
            // The engine marks and selects a word that looks wrong.
            if let Some(word) = under.selection.as_deref().filter(|w| items.iter().any(|i| i.name == "spellcheck") && !w.contains(char::is_whitespace)) {
                better = window::spelling(word);
            } else if let Some(word) = under.word.as_deref().filter(|w| window::looks_wrong(w)) {
                better = window::spelling(word);
            }
            if !better.is_empty() {
                groups.push(better.iter().enumerate().map(|(i, w)| named(OWN + SPELLING + i, "spell", w)).collect());
            }
            groups.push([its("pasteAndMatchStyle", "paste", "Paste as plain text\tCtrl+Shift+V"), its("selectAll", "selectAll", "Select all\tCtrl+A")].into_iter().flatten().collect());
        } else {
            let (star, label) = if bookmarked { ("favorite_on", "Remove bookmark\tCtrl+D") } else { ("favorite", "Add bookmark\tCtrl+D") };
            let mut strip = vec![own(1, "back", "Back\tAlt+Left"), own(2, "forward", "Forward\tAlt+Right"), own(3, "reload", "Reload\tCtrl+R"), own(5, "copyLinkLocation", "Copy the page's link")];
            if !private {
                strip.insert(3, own(4, star, label));
                strip.insert(4, own(48, "home", if at_home { "Remove from homepage" } else { "Add to homepage" }));
            }
            (strip[0]["disabled"], strip[1]["disabled"]) = ((!back).into(), (!forward).into());
            content["strip"] = strip.into();
        }
        if let Some(link) = &under.link {
            content["title"] = Url::parse(link).ok().map_or_else(|| short(link), |u| u.host_str().map_or_else(|| short(link), |_| display_host(&u))).into();
            let mut rows = Vec::new();
            if opens(link) {
                rows.push(own(10, "tab", if focused { "Open link after focusing" } else { "Open link in new tab" }));
                if !focused {
                    rows.push(own(11, "behind", "Open link behind this tab"));
                    rows.push(own(15, "split", "Open link in split view"));
                    if !private { rows.push(own(12, "private", "Open link in private window")); }
                }
            }
            groups.push(rows);
            let mut rows = vec![own(13, "copyLinkLocation", "Copy link")];
            rows.extend(its("saveLinkAs", "save", "Save link as"));
            rows.push(own(14, "code2", "Show link as QR code"));
            groups.push(rows);
        }
        if let Some(source) = &under.source {
            let picture = under.kind == UnderKind::Picture;
            let mut rows = Vec::new();
            if !focused && opens(source) {
                rows.push(own(20, "tab", if picture { "Open picture in new tab" } else { "Open it in new tab" }));
            }
            rows.extend(its("copyImage", "copyImage", "Copy picture"));
            rows.extend(its("saveImageAs", "save", "Save picture as"));
            rows.extend(its("saveMediaAs", "save", if under.kind == UnderKind::Sound { "Save sound as" } else { "Save video as" }));
            rows.push(own(21, "copyLinkLocation", if picture { "Copy picture's link" } else { "Copy its link" }));
            rows.extend([its("loop", "loop", "Repeat"), its("showAllControls", "media", "Show controls"), its("pictureInPicture", "window", "Small window on top"), its("copyVideoFrame", "copyImage", "Copy this frame")].into_iter().flatten());
            groups.push(rows);
        }
        if let Some(words) = under.selection.as_deref().filter(|w| !w.trim().is_empty()) {
            let mut rows = Vec::new();
            if !under.editable {
                rows.extend(its("copy", "copy", "Copy\tCtrl+C"));
            }
            if !focused {
                rows.push(named(OWN + 30, "search", &say!("Search {0~} for \u{201c}{1}\u{201d}", engine, short(words))));
            }
            if !under.editable && public {
                rows.push(own(31, "copyLinkLocation", "Copy link to this text"));
            }
            groups.insert(groups.len().min(usize::from(under.editable) * 2), rows);
        } else if !under.editable && under.link.is_none() && under.source.is_none() {
            let mut rows = Vec::new();
            if readable {
                rows.push(own(40, "reader", "Reader view\tF9"));
            }
            rows.push(own(41, "focus", if focused { "Leave focus mode\tCtrl+Shift+F" } else { "Focus on this tab\tCtrl+Shift+F" }));
            groups.push(rows);
            let mut rows = vec![own(42, "save", "Save page as\tCtrl+S"), own(43, "print", "Print\tCtrl+P"), own(44, "copyImage", "Copy picture of the page"), own(45, "code2", "Show page as QR code")];
            if public && !focused {
                rows.push(own(46, "translate", "Translate"));
            }
            groups.push(rows);
        }
        // Extensions put lines of their own here.
        groups.push(items.iter().filter(|i| i.id != 0 && i.enabled && i.name == "extension").map(|i| named(i.id as usize, "extension", &i.label.replace('\t', " "))).collect());
        let mut last = Vec::new();
        if !focused && !under.editable && t.page().is_some_and(|u| matches!(u.scheme(), "http" | "https")) {
            last.push(own(47, "source", "View source"));
        }
        last.extend(its("inspectElement", "code", "Inspect"));
        groups.push(last);
        groups.retain(|g| !g.is_empty());
        content["groups"] = json!(groups);
        self.open_popup(window, Anchor { x: x + from, y: y + top, side: Side::Start }, Kind::Page(Box::new(PageMenu { tab, request, under, better })), content);
    }

    pub(super) fn page_menu_chosen(&mut self, window: WindowId, menu: PageMenu, id: usize) {
        let PageMenu { tab, request, under, better } = menu;
        let Some(own) = id.checked_sub(OWN) else {
            // One of its lines opens the developer tools.
            self.expect_tools(window);
            return request.choose(id as i32);
        };
        drop(request);
        let private = self.window(window).is_some_and(|w| w.private);
        let page = self.find_tab(tab).and_then(|t| t.page()).cloned();
        let link = || under.link.as_deref().and_then(|l| Url::parse(l).ok());
        match own {
            1 => self.shortcut(window, Shortcut::Back),
            2 => self.shortcut(window, Shortcut::Forward),
            3 => self.shortcut(window, Shortcut::Reload),
            4 => self.shortcut(window, Shortcut::Favorite),
            5 => self.copy_link(window, None),
            // Outside this tab nothing opens while focusing, so it is kept for later.
            10 if self.window(window).is_some_and(|w| w.only.is_some()) => if let Some(url) = link() {
                self.keep_for_later(window, url);
            },
            10 | 11 => if let Some(url) = link() {
                self.open_beside(window, tab, url, own == 11);
            },
            15 => if let Some(url) = link() {
                self.split_open(window, Some(url));
            },
            12 => if let Some(url) = link() {
                self.report(|app| app.open_window_at(true, url));
            },
            13 => self.copy_link(window, under.link),
            14 => self.show_code(window, under.link),
            20 => if let Some(url) = under.source.as_deref().and_then(|s| Url::parse(s).ok()) {
                self.open_beside(window, tab, url, false);
            },
            21 => self.copy_link(window, under.source),
            30 => {
                let url = address::search(under.selection.as_deref().unwrap_or_default().trim(), &self.search_start(private));
                self.open_beside(window, tab, url, false);
            }
            31 => if let Some(mut url) = page {
                url.set_fragment(None);
                let words = under.selection.unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
                // The engine scrolls to these words and marks them.
                self.copy_link(window, Some(format!("{url}#:~:text={}", encoded(&words))));
            },
            40 => self.shortcut(window, Shortcut::Reader),
            41 => self.shortcut(window, Shortcut::FocusMode),
            42 => self.shortcut(window, Shortcut::SavePage),
            43 => self.shortcut(window, Shortcut::Print),
            44 => self.ask_picture(window),
            45 => self.show_code(window, page.map(Into::into)),
            46 => self.translate(window),
            48 => self.tab_to_home(window, tab),
            47 => if let Some(core)=self.find_tab(tab).and_then(|t|t.core.clone()) {
                if let Some(url)=page { let _=engine::read_source(&core,window,url.to_string()); }
            },
            SPELLING.. => if let Some(word) = better.get(own - SPELLING) {
                self.web_page(window, |core| {
                    let _ = if under.word.is_some() { engine::replace_word(core, word) } else { engine::type_over(core, word) };
                });
            },
            _ => {}
        }
    }

    /// Opens a page in a tab right after this one, in the same group.
    fn open_beside(&mut self, window: WindowId, tab: TabId, url: Url, behind: bool) {
        if self.refuses(window) {
            return;
        }
        let id = self.id();
        let Some(w) = self.window(window) else { return };
        let mut new = Tab::new(id, Some(url), w.policy.for_another_tab());
        new.group = w.tabs.iter().find(|t| t.id == tab).and_then(|t| t.group);
        let at = w.tabs.iter().position(|t| t.id == tab).map_or(w.tabs.len(), |i| i + 1).max(pinned(&w.tabs));
        w.tabs.insert(at, new);
        if behind { self.wake(window, id) } else { self.select(window, id) }
    }

    fn open_window_at(&mut self, private: bool, url: Url) -> Result<()> {
        self.open_window(private)?;
        if let Some(w) = self.windows.last_mut() {
            let policy = w.policy.for_another_tab();
            if let Some(t) = w.tabs.iter_mut().find(|t| t.id == w.active) {
                *t = Tab::new(t.id, Some(url), policy);
            }
        }
        Ok(())
    }

    /// A phone can open the page by looking at this.
    pub(super) fn show_code(&mut self, window: WindowId, url: Option<String>) {
        let Some(url) = url else { return };
        let Ok(code) = qrcodegen::QrCode::encode_text(&url, qrcodegen::QrCodeEcc::Medium) else {
            return self.notice(window, "This link is too long for a QR code.");
        };
        let rows: Vec<String> = (0..code.size()).map(|y| (0..code.size()).map(|x| if code.get_module(x, y) { '1' } else { '0' }).collect()).collect();
        let Some(w) = self.window(window) else { return };
        let anchor = Anchor { x: window::client_size(w.hwnd).0 / 2, y: w.chrome_height + window::top_strip(w.hwnd) + window::scaled(w.hwnd, 24), side: Side::Center };
        let host = Url::parse(&url).map(|u| display_host(&u)).unwrap_or_default();
        self.open_popup(window, anchor, Kind::Code(url), json!({ "type": "code", "rows": rows, "host": host }));
    }
}

/// Only letters and digits stay as they are, as "-" and "," have a meaning of their own there.
fn encoded(words: &str) -> String {
    words.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}
