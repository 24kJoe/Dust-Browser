//! Looks, side panels, tab groups, media, profiles and extensions.

use super::*;
use crate::extensions::{self, Candidate};
use browser_core::{download_log::Logged, extension::{reach, store_id}, groups::{GROUP_COLORS, Group}, look, media::Media, profiles};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;

/// Work on the whole profile, which needs any one of its views.
pub(super) type Task = Box<dyn FnOnce(&ICoreWebView2)>;

/// A hidden view that stands in when no normal page is open.
#[derive(Default)]
pub(super) struct Helper {
    view: Option<(WindowId, ICoreWebView2Controller, ICoreWebView2)>,
    starting: Option<WindowId>,
    waiting: Vec<Task>,
}

impl Helper {
    pub(super) fn window_closed(&mut self, id: WindowId) {
        if let Some((_, controller, _)) = self.view.take_if(|(window, ..)| *window == id) {
            unsafe {
                let _ = controller.Close();
            }
        }
        if self.starting == Some(id) {
            self.starting = None;
            self.waiting.clear();
        }
    }
}

const PICTURE_LIMIT: usize = 12_000_000;

/// A short name for a picture: the same picture always has the same.
fn key_of(picture: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    picture.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

impl App {
    // Looks

    pub(super) fn colors(&self, private: bool) -> look::Palette {
        if private { look::private_palette() } else { look::palette(&self.look.style, self.dark(false)) }
    }

    pub(super) fn set_look(&mut self, mut new: look::Look) {
        // The interface may not have heard of another picture yet.
        (new.picture, new.picture_key) = (self.look.picture, self.look.picture_key.clone());
        new.clean();
        if new == self.look {
            return;
        }
        let before = std::mem::replace(&mut self.look, new);
        self.save_look();
        if before.pictures() != self.look.pictures() {
            self.sweep_themes();
        }
        self.apply_theme();
    }

    pub(super) fn save_look(&mut self) {
        let saved = self.look.save(&self.data_dir);
        self.check(saved);
    }

    pub(super) fn set_background(&mut self, picture: Option<String>) {
        let file = self.data_dir.join("background.json");
        let picture = match picture {
            Some(p) if p.len() > PICTURE_LIMIT || !look::is_picture(&p) => return,
            Some(p) => {
                let saved = json_file::save(&file, &p);
                self.check(saved);
                Some(p)
            }
            None => {
                let _ = std::fs::remove_file(&file);
                None
            }
        };
        self.look.picture = picture.is_some();
        self.look.picture_key = picture.as_deref().map(key_of).unwrap_or_default();
        self.look.scene.clear();
        self.save_look();
        let message = json!({ "type": "background", "picture": picture });
        self.windows.iter().filter(|w| !w.private).for_each(|w| w.send(&message));
    }

    /// Keeps the look as a theme, with its background. A picture of the person's own is kept beside it.
    pub(super) fn save_theme(&mut self, name: &str) {
        let mut look = self.look.clone();
        if look.picture && look.scene.is_empty() {
            let picture: String = json_file::load(&self.data_dir.join("background.json")).unwrap_or_default();
            if look::is_picture(&picture) {
                look.picture_key = key_of(&picture);
                let folder = self.data_dir.join("Themes");
                let saved = std::fs::create_dir_all(&folder).and_then(|()| json_file::save(&folder.join(format!("{}.json", look.picture_key)), &picture));
                if saved.is_err() {
                    return self.check(saved);
                }
            }
        }
        look.keep(name);
        self.set_look(look);
    }

    pub(super) fn wear_theme(&mut self, name: &str) {
        let Some(theme) = self.look.saved.iter().find(|s| s.name == name).cloned() else { return };
        if let Some(back) = theme.back.as_ref().filter(|b| !b.picture.is_empty() && (b.picture != self.look.picture_key || !self.look.picture)) {
            let picture: String = json_file::load(&self.data_dir.join("Themes").join(format!("{}.json", back.picture))).unwrap_or_default();
            if look::is_picture(&picture) {
                self.set_background(Some(picture));
            }
        }
        let mut look = self.look.clone();
        look.style = theme.style;
        if let Some(back) = theme.back {
            (look.scene, look.dim, look.motes, look.moving) = (back.scene, back.dim, back.motes, back.moving);
        }
        self.set_look(look);
    }

    /// Pictures of themes that are gone take no room.
    fn sweep_themes(&self) {
        let needed = self.look.pictures();
        for file in std::fs::read_dir(self.data_dir.join("Themes")).into_iter().flatten().flatten() {
            let path = file.path();
            if path.file_stem().and_then(|n| n.to_str()).is_some_and(|n| look::is_key(n) && !needed.contains(&n)) {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    pub(super) fn send_background(&mut self, window: WindowId) {
        let picture: String = json_file::load(&self.data_dir.join("background.json")).unwrap_or_default();
        if let Some(w) = self.window(window).filter(|w| !w.private && look::is_picture(&picture)) {
            w.send(&json!({ "type": "background", "picture": picture }));
        }
    }

    // Bookmarks

    /// The bar and the panel show pictures, which are too large to send with every change of state.
    pub(super) fn send_bookmarks(&self) {
        let items: Vec<_> = self.favorites.search("").into_iter().enumerate()
            .map(|(i, p)| json!({ "entry": p, "icon": if i < 300 { self.icon_for(&p.url) } else { None } })).collect();
        let message = json!({ "type": "bookmarks", "items": items });
        self.windows.iter().for_each(|w| w.send(&message));
    }

    pub(super) fn favorite_menu(&mut self, window: WindowId, url: String, x: i32, y: i32) {
        let Some(title) = self.favorites.search("").into_iter().find(|p| p.url == url).map(|p| p.title.clone()) else { return };
        let groups = json!([[line(1, "globe", "Open"), line(2, "openLinkInNewWindow", "Open in new tab"), line(4, "copyLinkLocation", "Copy link")], [line(3, "remove", "Remove")]]);
        self.open_popup(window, Anchor { x, y, side: Side::Start }, Kind::Bookmark(url), json!({ "type": "form", "label": tr("Name of the bookmark"), "name": title, "groups": groups }));
    }

    pub(super) fn favorite_menu_chosen(&mut self, window: WindowId, url: String, id: usize) {
        match id {
            1 => self.command(window, Command::Open { url }),
            2 => self.command(window, Command::OpenBehind { url }),
            3 => {
                let entry = self.favorites.search("").into_iter().find(|p| p.url == url).cloned();
                if let Some(entry) = entry {
                    let saved = self.favorites.toggle(entry);
                    self.check(saved);
                    self.send_bookmarks();
                }
            }
            4 => self.copy_link(window, Some(url)),
            _ => {}
        }
    }

    pub(super) fn copy_link(&mut self, window: WindowId, url: Option<String>) {
        let Some(w) = self.window(window) else { return };
        let hwnd = w.hwnd;
        let url = url.or_else(|| w.tab().and_then(|t| t.page()).map(Url::to_string));
        w.focus_page();
        let text = match url {
            None => "There is no link to copy here.",
            Some(url) if window::copy_text(hwnd, &url) => "Link copied.",
            Some(_) => "The link couldn't be copied. Try again.",
        };
        self.notice(window, text);
    }

    // Tab groups

    /// Drops groups without tabs, and keeps the tabs of each group side by side.
    pub(super) fn settle_groups(w: &mut Window) {
        let tabs = &w.tabs;
        w.groups.retain(|(id, _)| tabs.iter().any(|t| t.group == Some(*id)));
        if !w.groups.is_empty() {
            browser_core::groups::gather(&mut w.tabs, |t| t.group);
            let away: Vec<usize> = w.groups.iter().filter(|(_, g)| g.away).map(|(id, _)| *id).collect();
            w.tabs.sort_by_key(|t| t.group.is_some_and(|g| away.contains(&g)));
        }
    }

    pub(super) fn new_group(&mut self, window: WindowId, tab: TabId, anchor: Anchor) {
        let id = self.id();
        let Some(w) = self.window(window) else { return };
        // Each new one gets the first colour that is not in use.
        let color = GROUP_COLORS.iter().skip(1).find(|c| !w.groups.iter().any(|(_, g)| g.color == **c)).unwrap_or(&GROUP_COLORS[0]);
        w.groups.push((id, Group::new("", color)));
        self.set_group(tab, Some(id));
        self.group_menu(window, id, anchor);
    }

    pub(super) fn set_group(&mut self, tab: TabId, group: Option<usize>) {
        let Some(w) = self.window_of(tab) else { return };
        let Some(at) = w.tabs.iter().position(|t| t.id == tab) else { return };
        let old = w.tabs[at].group;
        let mut moved = w.tabs.remove(at);
        moved.pinned = false;
        moved.group = group;
        // After the last tab of its group: the new one, or the one it leaves.
        let to = w.tabs.iter().rposition(|t| t.group.is_some() && t.group == group.or(old)).map_or(at, |i| i + 1).max(pinned(&w.tabs)).min(w.tabs.len());
        w.tabs.insert(to, moved);
        Self::settle_groups(w);
    }

    pub(super) fn fold_group(&mut self, window: WindowId, group: usize) {
        let Some(w) = self.window(window) else { return };
        let Some((_, g)) = w.groups.iter_mut().find(|(id, _)| *id == group) else { return };
        g.folded = !g.folded;
        let folded: Vec<usize> = w.groups.iter().filter(|(_, g)| g.hidden()).map(|(id, _)| *id).collect();
        let hidden = |t: &Tab| t.group.is_some_and(|g| folded.contains(&g));
        let Some(at) = w.tabs.iter().position(|t| t.id == w.active).filter(|at| hidden(&w.tabs[*at])) else { return };
        let next = w.tabs[at..].iter().chain(w.tabs[..at].iter().rev()).find(|t| !hidden(t)).map(|t| t.id);
        match next {
            Some(tab) => self.select(window, tab),
            None => self.new_tab(window, None),
        }
    }

    pub(super) fn group_menu(&mut self, window: WindowId, group: usize, anchor: Anchor) {
        self.reload_profiles();
        let Some(w) = self.windows.iter().find(|w| w.id == window) else { return };
        let Some((_, g)) = w.groups.iter().find(|(id, _)| *id == group) else { return };
        let fold = if g.folded { line(5, "unfold", "Show its tabs") } else { line(5, "fold", "Fold into its name") };
        let mut groups = vec![vec![line(1, "add", "New tab in this group"), fold]];
        groups.extend(self.carry_lines(w.private || w.only.is_some()));
        groups.push(vec![line(2, "ungroup", "Ungroup"), line(3, "close", "Close group")]);
        let content = json!({ "type": "form", "label": tr("Name of the group"), "name": g.name, "color": g.color, "palette": GROUP_COLORS,
            "groups": groups });
        self.open_popup(window, anchor, Kind::Group(group), content);
    }

    pub(super) fn group_menu_chosen(&mut self, window: WindowId, group: usize, id: usize, anchor: Anchor) {
        match id {
            1 => {
                let new = self.id();
                let Some(w) = self.window(window).filter(|w| w.only.is_none()) else { return };
                let Some(last) = w.tabs.iter().rposition(|t| t.group == Some(group)) else { return };
                let mut tab = Tab::new(new, None, w.policy.for_another_tab());
                tab.group = Some(group);
                w.tabs.insert(last + 1, tab);
                self.select(window, new);
            }
            2 => {
                let Some(w) = self.window(window) else { return };
                w.tabs.iter_mut().filter(|t| t.group == Some(group)).for_each(|t| t.group = None);
                // Its tabs go on without it, so there is nothing left to keep.
                if let Some(kept) = w.groups.iter().find(|(id, _)| *id == group).and_then(|(_, g)| g.saved) {
                    let saved = self.saved_groups.remove(kept);
                    self.check(saved);
                }
            }
            3 => self.close_group(window, group),
            5 => self.fold_group(window, group),
            20_000.. => self.carry_chosen(window, Which::Open(group), id, anchor),
            _ => {}
        }
    }

    /// The name or colour that is being chosen in the popup.
    pub(super) fn edited(&mut self, turn: usize, name: String, color: String) {
        let Some(open) = self.popup.current(turn) else { return };
        let window = open.window;
        match &open.kind {
            Kind::Group(group) => {
                let group = *group;
                if let Some((_, g)) = self.window(window).and_then(|w| w.groups.iter_mut().find(|(id, _)| *id == group)) {
                    *g = Group { folded: g.folded, away: g.away, saved: g.saved, ..Group::new(&name, &color) };
                }
            }
            Kind::Kept(group) => {
                let group = *group;
                self.edit_kept(group, &name, &color);
            }
            Kind::WindowName => if let Some(w) = self.window(window) {
                w.name = browser_core::look::short(&name, 60);
                w.last_state.clear();
            },
            Kind::Bookmark(url) => {
                let url = url.clone();
                self.rename_favorite(&url, &name);
            }
            _ => {}
        }
    }

    pub(super) fn rename_favorite(&mut self, url: &str, title: &str) {
        let saved = self.favorites.rename(url, title);
        self.check(saved);
        self.send_bookmarks();
    }

    // Media

    pub(super) fn ask_media(&mut self, window: WindowId) {
        for t in self.tabs_for(window) {
            if let Some(core) = t.core.as_ref().filter(|_| t.heard && !t.asleep) {
                let _ = engine::media(core, t.id, MediaAction::Look, 0.0);
            }
        }
        self.send_media(window);
    }

    pub(super) fn media_action(&mut self, window: WindowId, tab: TabId, action: MediaAction, value: f64) {
        if let Some(core) = self.tabs_for(window).into_iter().find(|t| t.id == tab).and_then(|t| t.core.as_ref()) {
            let _ = engine::media(core, tab, action, value);
        }
    }

    pub(super) fn media_answer(&mut self, tab: TabId, media: Option<Media>) {
        if let Some(t) = self.find_tab(tab) {
            t.media = media;
        }
        let showing: Vec<WindowId> = self.windows.iter().filter(|w| w.panel == Some(Panel::Media)).map(|w| w.id).collect();
        showing.into_iter().for_each(|w| self.send_media(w));
    }

    fn send_media(&mut self, window: WindowId) {
        let items: Vec<_> = self.tabs_for(window).into_iter().filter(|t| t.heard && t.core.is_some())
            .map(|t| json!({ "id": t.id, "tab": t.label(), "icon": t.icon(), "playing": t.playing, "muted": t.muted, "media": t.media })).collect();
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "media", "items": items }));
        }
    }

    // Downloads

    /// Puts what is over into the list that is kept. Private windows keep none.
    pub(super) fn log_finished(&mut self) {
        let mut failed = None;
        for d in self.downloads.iter_mut().filter(|d| !d.private && !d.active() && d.logged.is_none()) {
            match self.log.add(d.log()) {
                Ok(id) => d.logged = Some(id),
                Err(e) => {
                    d.logged = Some(0);
                    failed = Some(e);
                }
            }
        }
        if let Some(e) = failed {
            self.check(Err(e));
        }
    }

    /// Finished files of earlier times and other windows, without those the window lists itself.
    pub(super) fn earlier(&self, window: WindowId) -> Vec<&Logged> {
        let own: Vec<usize> = self.downloads.iter().filter(|d| d.window == window).filter_map(|d| d.logged).collect();
        self.log.items().iter().filter(|i| !own.contains(&i.id)).collect()
    }

    /// A finished file by its number: name, place, and the site it came from.
    pub(super) fn finished_file(&self, id: usize) -> Option<(String, PathBuf, String)> {
        let now = self.downloads.iter().find(|d| d.id == id && d.done()).map(|d| (d.name(), d.path.clone(), d.from.clone()));
        now.or_else(|| self.log.items().iter().find(|i| i.id == id && i.end == browser_core::download_log::End::Done).map(|i| (i.name(), i.path.clone(), i.from.clone())))
    }

    /// The downloads of a window, the ones that wait for an answer first.
    pub(super) fn files_of(&self, window: WindowId) -> Vec<serde_json::Value> {
        self.held.iter().filter(|h| h.window == window).map(super::gate::Held::describe).chain(self.downloads.iter().filter(|d| d.window == window).map(Download::describe)).collect()
    }

    pub(super) fn files_menu(&mut self, window: WindowId, anchor: Anchor, asked: bool) {
        // Nothing that opens by itself may take away what the person has open.
        if if asked { self.popup.just_left() } else { self.popup.open().is_some() && !self.popup.shows_files() } {
            return;
        }
        let asked = asked || self.popup.open().is_some_and(|o| matches!(o.kind, Kind::Files { asked: true }));
        let files = json!(self.files_of(window));
        self.shown_files = files.to_string();
        self.open_popup(window, anchor, Kind::Files { asked }, json!({ "type": "files", "files": files, "asked": asked }));
    }

    /// Keeps the open list as it is now, without making it anew.
    pub(super) fn follow_files(&mut self) {
        let Some(window) = self.popup.open().filter(|_| self.popup.shows_files()).map(|o| o.window) else { return };
        let files = json!(self.files_of(window));
        let text = files.to_string();
        if text != self.shown_files {
            self.shown_files = text;
            self.popup.send(&json!({ "type": "files_now", "files": files }));
        }
    }

    pub(super) fn file_pressed(&mut self, turn: usize, id: usize, act: &str) {
        let Some(window) = self.popup.current(turn).filter(|_| self.popup.shows_files()).map(|o| o.window) else { return };
        let command = match act {
            "open" => Command::DownloadOpen { id },
            "show" => Command::DownloadShow { id },
            "pause" => Command::DownloadPause { id },
            "cancel" => Command::DownloadCancel { id },
            "keep" => Command::DownloadKeep { id, keep: true },
            "discard" => Command::DownloadKeep { id, keep: false },
            "remove" => Command::DownloadRemove { id },
            "folder" => Command::DownloadsFolder,
            "all" => Command::ShowDownloads,
            // The list has been there long enough. A menu that took its place stays.
            "over" => {
                self.popup.close();
                return;
            }
            _ => return,
        };
        if matches!(act, "open" | "show" | "folder" | "all") {
            self.popup.close();
        }
        self.command(window, command);
    }

    pub(super) fn forget_download(&mut self, id: usize) {
        let logged = self.downloads.iter().find(|d| d.id == id && !d.active()).and_then(|d| d.logged);
        self.downloads.retain(|d| d.id != id || d.active());
        let saved = self.log.remove(logged.unwrap_or(id));
        self.check(saved);
    }

    pub(super) fn clear_downloads(&mut self, window: WindowId) {
        let private = self.window(window).is_some_and(|w| w.private);
        self.downloads.retain(|d| d.active() || d.private != private || private && d.window != window);
        if !private {
            let saved = self.log.clear();
            self.check(saved);
        }
    }

    // The whole profile

    pub(super) fn keeps(&self, _private: bool) -> engine::Keeps {
        engine::Keeps
    }

    pub(super) fn apply_keeps(&mut self) {
        let keeps = self.keeps(false);
        for core in self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs).filter_map(|t| t.core.as_ref()) {
            let _ = engine::set_keeps(core, keeps);
        }
    }

    /// Runs the task now if a normal page is open, or else as soon as a hidden view is ready.
    pub(super) fn on_profile(&mut self, task: Task) {
        let open = self.windows.iter().filter(|w| !w.private).flat_map(|w| &w.tabs).find_map(|t| t.core.clone());
        if let Some(core) = open.or_else(|| self.helper.view.as_ref().map(|(_, _, core)| core.clone())) {
            return task(&core);
        }
        self.helper.waiting.push(task);
        if self.helper.starting.is_none() && let Some((id, hwnd)) = self.windows.first().map(|w| (w.id, w.hwnd)) {
            self.helper.starting = Some(id);
            if let Err(e) = engine::create_view(&self.environment, hwnd, Profile::Normal, |r| post(Event::HelperReady(r))) {
                post(Event::HelperReady(Err(e)));
            }
        }
    }

    pub(super) fn helper_ready(&mut self, result: Result<ICoreWebView2Controller>) {
        let Some(window) = self.helper.starting.take() else {
            if let Ok(controller) = result {
                unsafe {
                    let _ = controller.Close();
                }
            }
            return;
        };
        let waiting = std::mem::take(&mut self.helper.waiting);
        match result.and_then(|c| Ok((unsafe { c.CoreWebView2()? }, c))) {
            Ok((core, controller)) => {
                waiting.into_iter().for_each(|task| task(&core));
                self.helper.view = Some((window, controller, core));
            }
            Err(_) => self.notice(window, "That didn't work. Try again."),
        }
    }

    pub(super) fn forget(&mut self, what: Cleared) {
        self.on_profile(Box::new(move |core| {
            if engine::clear(core, what).is_err() {
                post(Event::Cleared { ok: false, what });
            }
        }));
    }

    pub(super) fn cleared(&mut self, ok: bool, what: Cleared) {
        let notice = match (what, ok) {
            (Cleared::Browsing, true) => "Browsing data cleared.",
            (Cleared::Browsing, false) => "Some browsing data couldn't be cleared. Try again.",
            (Cleared::Passwords, true) => "Saved passwords deleted.",
            (Cleared::Autofill, true) => "Saved form entries deleted.",
            (_, false) => "They couldn't be deleted. Try again.",
        };
        self.windows.iter_mut().for_each(|w| w.notice = tr(notice));
    }

    // Extensions

    pub(super) fn add_extension(&mut self, window: WindowId, folder: bool) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        if self.candidate.is_some() {
            return;
        }
        let kinds = (!folder).then_some(("Extensions (*.zip, *.crx)", "*.zip;*.crx"));
        let Some(from) = window::choose(hwnd, if folder { "Choose the extension's folder" } else { "Choose the extension's file" }, kinds) else { return };
        match extensions::bring_in(&self.data_dir, &from) {
            Ok(found) => self.offer_extension(window, found),
            Err(problem) => self.notice(window, &problem),
        }
    }

    /// Says what the extension could do, and gives it to the engine if that is fine.
    fn offer_extension(&mut self, window: WindowId, found: Candidate) {
        let already_kept = self.extensions.iter().any(|e| e.folder == found.folder);
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else {
            if !already_kept { extensions::throw_away(&self.data_dir, &found.folder); } return;
        };
        let m = &found.manifest;
        let powers = if m.powers.is_empty() { tr("It asks for no special access.") } else { format!("{}\n{}", tr("It will be able to:"), m.powers.iter().map(|p| format!("\u{2022} {}", power(p))).collect::<Vec<_>>().join("\n")) };
        let question = format!("{}\n\n{powers}\n\n{}", say!("Add \"{0}\"?", m.name), tr("Only add extensions from people you trust."));
        if !self.ask(hwnd, &question, "Add extension") {
            if !already_kept { extensions::throw_away(&self.data_dir, &found.folder); }
            self.refresh(); return;
        }
        let root = found.root.clone();
        self.candidate = Some((window, found));
        self.on_profile(Box::new(move |core| {
            if let Err(e) = engine::add_extension(core, &root) {
                post(Event::ExtensionAdded(Err(e.message())));
            }
        }));
    }

    pub(super) fn extension_added(&mut self, result: std::result::Result<String, String>) {
        let Some((window, Candidate { manifest: m, folder, store, .. })) = self.candidate.take() else {
            // It was read again after its sites changed, which also switches it on.
            if let Some(e) = result.ok().and_then(|id| self.extensions.iter().find(|e| e.id == id && !e.on)) {
                self.switch_extension(e.id.clone(), false);
            }
            return;
        };
        match result {
            Ok(id) => {
                // One that opens something gets a button at once, unless it was here before.
                if m.popup.is_some() && !self.extensions.iter().any(|e| e.id == id) {
                    self.look.pin(&format!("ext:{id}"), true);
                    self.save_look();
                }
                // The same one again replaces the old copy.
                let mut sites = Vec::new();
                let mut source_id = String::new();
                if let Some(at) = self.extensions.iter().position(|e| e.id == id || e.folder == folder) {
                    let old = self.extensions.remove(at);
                    if old.folder != folder { extensions::throw_away(&self.data_dir, &old.folder); }
                    sites = old.sites;
                    source_id = old.source_id;
                }
                let known = id.clone();
                self.notice(window, &say!("\"{0}\" was added. Reload open pages to use it there.", m.name));
                self.extensions.push(extensions::Extension { id, name: m.name, version: m.version, about: m.about, powers: m.powers, options: m.options, popup: m.popup, on: true, folder, store, sites: Vec::new(), pending: false, source_id });
                self.save_extensions();
                if !sites.is_empty() {
                    self.limit_extension(window, &known, &sites);
                }
                self.send_extension_pictures();
            }
            Err(problem) => {
                if !self.extensions.iter().any(|e| e.folder == folder) { extensions::throw_away(&self.data_dir, &folder); }
                self.notice(window, &say!("\"{0}\" couldn't be added. {1~}", m.name, problem));
            }
        }
    }

    /// What the engine should have, once: when the first normal page is made.
    pub(super) fn unchecked_extensions(&mut self) -> Option<Vec<(String, PathBuf, bool)>> {
        if std::mem::replace(&mut self.extensions_checked, true) || self.extensions.is_empty() {
            return None;
        }
        Some(self.extensions.iter().filter(|e| !e.pending).filter_map(|e| Some((e.id.clone(), extensions::root_of(&self.data_dir, &e.folder)?, e.on))).collect())
    }

    fn save_extensions(&mut self) {
        let saved = json_file::save(&extensions::list_file(&self.data_dir), &self.extensions);
        self.check(saved);
    }

    /// The engine has no switch for this, so it reads the extension again with fewer sites in what it asks for.
    pub(super) fn limit_extension(&mut self, window: WindowId, id: &str, sites: &[String]) {
        let mut names: Vec<String> = sites.iter().filter_map(|s| browser_core::extension::site_name(s)).collect();
        names.sort();
        names.dedup();
        names.truncate(100);
        if names.is_empty() && !sites.is_empty() {
            return self.notice(window, "That isn't the address of a site.");
        }
        let Some(root) = self.extensions.iter().find(|e| e.id == id).and_then(|e| extensions::root_of(&self.data_dir, &e.folder)) else { return };
        if let Err(problem) = browser_core::extension::limit(&root, &names) {
            return self.notice(window, &problem);
        }
        if let Some(e) = self.extensions.iter_mut().find(|e| e.id == id) {
            e.sites = names;
        }
        self.save_extensions();
        self.notice(window, "Changed. Reload open pages to see it there.");
        self.on_profile(Box::new(move |core| {
            if let Err(e) = engine::add_extension(core, &root) {
                post(Event::ExtensionAdded(Err(e.message())));
            }
        }));
    }

    pub(super) fn switch_extension(&mut self, id: String, on: bool) {
        if self.extensions.iter().any(|e| e.id == id && e.pending) {
            if on && self.candidate.is_none() {
                let Some(e) = self.extensions.iter().find(|e| e.id == id) else { return };
                let Some(root) = extensions::root_of(&self.data_dir, &e.folder) else { return };
                let Ok(manifest) = browser_core::extension::Manifest::read(&root) else { return };
                let found = Candidate { manifest, root, folder: e.folder.clone(), store: false };
                if let Some(window) = self.windows.iter().find(|w| !w.private).map(|w| w.id) { self.offer_extension(window, found); }
            }
            return;
        }
        let Some(e) = self.extensions.iter_mut().find(|e| e.id == id) else { return };
        e.on = on;
        self.save_extensions();
        self.on_profile(Box::new(move |core| {
            let _ = engine::change_extension(core, id, Some(on));
        }));
    }

    pub(super) fn remove_extension(&mut self, window: WindowId, id: String) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let Some(name) = self.extensions.iter().find(|e| e.id == id).map(|e| e.name.clone()) else { return };
        if self.ask(hwnd, &say!("Remove \"{0}\" and what it has saved?", name), "Remove") {
            if self.extensions.iter().any(|e| e.id == id && e.pending) { self.extension_removed(&id, true); return }
            self.on_profile(Box::new(move |core| {
                if engine::change_extension(core, id.clone(), None).is_err() {
                    post(Event::ExtensionRemoved { id, ok: false });
                }
            }));
        }
    }

    pub(super) fn extension_removed(&mut self, id: &str, ok: bool) {
        if !ok {
            return self.windows.iter_mut().for_each(|w| w.notice = tr("The extension couldn't be removed. Try again."));
        }
        if let Some(at) = self.extensions.iter().position(|e| e.id == id) {
            extensions::throw_away(&self.data_dir, &self.extensions.remove(at).folder);
            self.save_extensions();
            self.look.pin(&format!("ext:{id}"), false);
            self.save_look();
        }
    }

    /// Opens the action above the page; options keep their own tab.
    pub(super) fn open_extension(&mut self, window: WindowId, id: &str, page: ExtensionPage, anchor: Option<Anchor>) {
        if self.window(window).is_none_or(|w| w.private) || self.refuses(window) {
            return;
        }
        let Some(e) = self.extensions.iter().find(|e| e.id == id && e.on) else { return };
        let Some(path) = (if page == ExtensionPage::Options { &e.options } else { &e.popup }) else { return };
        let Ok(url) = Url::parse(&format!("chrome-extension://{id}/{path}")) else { return };
        if page == ExtensionPage::Popup {
            let environment = self.environment.clone();
            let Some(w) = self.window(window) else { return };
            let hwnd = w.hwnd;
            let anchor = anchor.unwrap_or(Anchor { x: window::client_size(hwnd).0 - window::scaled(hwnd, 16), y: window::scaled(hwnd, 86), side: Side::End });
            self.popup.show_extension(&environment, window, hwnd, anchor, url.as_str());
            return;
        }
        let tab = self.id();
        engine::allow_extension(tab, id.to_owned());
        if let Some(w) = self.window(window) {
            w.tabs.push(Tab::new(tab, Some(url), w.policy.for_another_tab()));
            self.select(window, tab);
        }
    }

    /// The number of the extension whose page in the store this tab shows.
    pub(super) fn in_store(&self, t: &Tab) -> Option<String> {
        let page = t.committed.as_ref().filter(|_| t.is_web() && !t.error_page)?;
        match crate::store::test_store().filter(|own| own.origin() == page.origin()) {
            Some(_) => store_id(&Url::parse("https://chromewebstore.google.com").ok()?.join(page.path()).ok()?),
            None => store_id(page),
        }
    }

    /// Fetches the one that is showing in the store, or a newer copy of one that is here.
    pub(super) fn add_from_store(&mut self, window: WindowId, known: Option<String>) {
        if self.fetching.is_some() || self.candidate.is_some() {
            return;
        }
        let Some(w) = self.windows.iter().find(|w| w.id == window && !w.private) else { return };
        let id = match known {
            Some(id) => self.extensions.iter().find(|e| e.id == id && e.store).map(|e| e.id.clone()),
            None => w.tabs.iter().find(|t| t.id == w.active).and_then(|t| self.in_store(t)),
        };
        let Some(id) = id else { return };
        self.fetching = Some((window, id.clone()));
        let (data, version) = (self.data_dir.clone(), self.engine_version.clone());
        fetch(move || extensions::from_store(&data, &id, &version));
    }

    pub(super) fn fetched(&mut self, result: std::result::Result<Candidate, String>) {
        let Some((window, id)) = self.fetching.take() else { return };
        match result {
            Err(problem) => self.notice(window, &problem),
            Ok(found) => {
                if let Some(e) = self.extensions.iter().find(|e| e.id == id && e.version == found.manifest.version) {
                    let text = say!("\"{0}\" is already the newest version.", e.name);
                    extensions::throw_away(&self.data_dir, &found.folder);
                    return self.notice(window, &text);
                }
                self.offer_extension(window, found);
            }
        }
    }

    pub(super) fn send_extension_pictures(&self) {
        let pictures: std::collections::BTreeMap<_, _> = self.extensions.iter().filter_map(|e| Some((&e.id, extensions::picture(&extensions::root_of(&self.data_dir, &e.folder)?)?))).collect();
        let message = json!({ "type": "extension_pictures", "pictures": pictures });
        self.windows.iter().for_each(|w| w.send(&message));
    }

    // The toolbar

    pub(super) fn extensions_menu(&mut self, window: WindowId, anchor: Anchor) {
        let list: Vec<String> = self.extensions.iter().map(|e| e.id.clone()).collect();
        let rows: Vec<_> = self.extensions.iter().enumerate().map(|(i, e)| {
            let picture = extensions::root_of(&self.data_dir, &e.folder).and_then(|r| extensions::picture(&r));
            json!({ "id": 100 + i, "image": picture, "name": e.name, "reach": if e.sites.is_empty() { tr(reach(&e.powers)) } else { say!("Only on {0}", e.sites.join(", ")) }, "on": e.on, "switch": 3000 + i, "opens": e.on && (e.popup.is_some() || e.options.is_some()),
                "pin": { "id": 1000 + i, "on": e.on && self.look.buttons.contains(&format!("ext:{}", e.id)), "off": !e.on } })
        }).collect();
        self.open_popup(window, anchor, Kind::Extensions(list), json!({ "type": "extensions", "rows": rows, "all": 4000 }));
    }

    pub(super) fn extensions_menu_chosen(&mut self, window: WindowId, list: &[String], id: usize, anchor: Anchor) {
        match id {
            1 => self.command(window, Command::OpenStore),
            2 => self.show(window, View::Extensions),
            _ => if let Some(extension) = id.checked_sub(100).and_then(|i| list.get(i)) {
                self.press_extension(window, extension, anchor);
            },
        }
    }

    /// Opens what the extension has to show.
    pub(super) fn press_extension(&mut self, window: WindowId, id: &str, anchor: Anchor) {
        let Some(e) = self.extensions.iter().find(|e| e.id == id) else { return };
        let page = if e.popup.is_some() { ExtensionPage::Popup } else { ExtensionPage::Options };
        if e.popup.is_none() && e.options.is_none() {
            let text = say!("\"{0}\" works by itself and has nothing to open.", e.name);
            return self.notice(window, &text);
        }
        self.open_extension(window, id, page, Some(anchor));
    }

    pub(super) fn button_menu(&mut self, window: WindowId, name: String, anchor: Anchor) {
        let Some(at) = self.look.buttons.iter().position(|b| *b == name) else { return };
        let extension = name.strip_prefix("ext:").and_then(|id| self.extensions.iter().find(|e| e.id == id));
        let mut first = vec![line(1, "unpin", "Unpin from toolbar")];
        if at > 0 {
            first.push(line(2, "back", "Move left"));
        }
        if at + 1 < self.look.buttons.len() {
            first.push(line(3, "forward", "Move right"));
        }
        let mut groups = vec![first];
        if let Some(e) = extension {
            let mut own = Vec::new();
            if e.options.is_some() {
                own.push(line(6, "settings", "Options"));
            }
            own.push(line(7, "remove", "Remove from Dust"));
            groups.push(own);
        }
        if name == "devtools" {
            let place = |id, icon, label, side| { let mut row = line(id, icon, label); row["checked"] = (self.tools.side == side).into(); row };
            groups.push(vec![place(8, "dockRight", "Open beside the page", ToolsSide::Right), place(9, "dockBottom", "Open below the page", ToolsSide::Bottom), place(10, "window", "Open in their own window", ToolsSide::Window)]);
        }
        groups.push(vec![line(4, "pin", "Choose toolbar buttons"), line(5, "paint", "Customize Dust")]);
        self.open_popup(window, anchor, Kind::Button(name), json!({ "type": "menu", "groups": groups }));
    }

    pub(super) fn button_menu_chosen(&mut self, window: WindowId, name: &str, id: usize, anchor: Anchor) {
        let mut look = self.look.clone();
        let Some(at) = look.buttons.iter().position(|b| b == name) else { return };
        let extension = name.strip_prefix("ext:").map(str::to_owned);
        match (id, extension) {
            (1, _) => look.pin(name, false),
            (2, _) => look.place(name, at.saturating_sub(1)),
            (3, _) => look.place(name, at + 1),
            (4, _) => return self.buttons_menu(window, anchor),
            (5, _) => return self.set_panel(window, Some(Panel::Customize)),
            (8, None) => return self.place_tools(window, ToolsSide::Right),
            (9, None) => return self.place_tools(window, ToolsSide::Bottom),
            (10, None) => return self.place_tools(window, ToolsSide::Window),
            (6, Some(e)) => return self.open_extension(window, &e, ExtensionPage::Options, None),
            (7, Some(e)) => return self.remove_extension(window, e),
            _ => return,
        }
        self.set_look(look);
    }

    /// Whether this is the button of an extension that is switched off. It has none then, and gets it back when it is on again.
    pub(super) fn is_off(&self, button: &str) -> bool {
        button.strip_prefix("ext:").is_some_and(|id| self.extensions.iter().any(|e| e.id == id && !e.on))
    }

    /// Everything the toolbar can have, with a tick at what it has.
    pub(super) fn buttons_menu(&mut self, window: WindowId, anchor: Anchor) {
        const LINES: [(&str, &str); 16] = [("extension", "Extensions"), ("private", "Private window"), ("history", "History"), ("favorites", "Bookmarks"), ("copyLinkLocation", "Copy link"), ("code", "Developer tools"),
            ("media", "Music and video"), ("downloads", "Downloads"), ("find", "Find in page"), ("print", "Print"), ("focus", "Focus mode"), ("paint", "Customize"), ("person", "Profile"), ("sparkle", "Assistant"), ("tasks", "Task manager"), ("clock", "Screen time")];
        let pin = |id: usize, name: &str| json!({ "id": id, "on": self.look.buttons.iter().any(|b| b == name) });
        let own: Vec<_> = BUTTONS.iter().zip(LINES).enumerate().map(|(i, (name, (icon, label)))| json!({ "id": 2000 + i, "icon": icon, "label": tr(label), "pin": pin(2000 + i, name) })).collect();
        let added: Vec<_> = self.extensions.iter().enumerate().filter(|(_, e)| e.on).map(|(i, e)| json!({ "id": 1000 + i, "icon": "extension", "label": e.name, "pin": pin(1000 + i, &format!("ext:{}", e.id)) })).collect();
        let groups: Vec<_> = [own, added].into_iter().filter(|g| !g.is_empty()).collect();
        self.open_popup(window, anchor, Kind::Buttons, json!({ "type": "menu", "title": tr("Toolbar buttons"), "groups": groups }));
    }

    /// Pins or unpins what was chosen in a list with pins, and keeps the list open.
    pub(super) fn pinned_in_menu(&mut self, id: usize) -> bool {
        let again = match self.popup.open().map(|o| &o.kind) {
            Some(Kind::Extensions(_)) => Self::extensions_menu,
            Some(Kind::Buttons) => Self::buttons_menu,
            Some(Kind::Main(_)) => Self::menu,
            Some(Kind::Person) => Self::profile_menu,
            _ => return false,
        };
        let Some((window, anchor)) = self.popup.open().map(|o| (o.window, o.anchor)) else { return false };
        if matches!(self.popup.open().map(|o| &o.kind), Some(Kind::Extensions(_))) && id >= 3000 {
            // One switch, or the one for all of them: that turns all off, or all on if none is.
            let any = self.extensions.iter().any(|e| e.on);
            let change: Vec<_> = self.extensions.iter().enumerate().filter(|(i, _)| id == 4000 || id == 3000 + i).map(|(_, e)| (e.id.clone(), if id == 4000 { !any } else { !e.on })).filter(|(id, on)| self.extensions.iter().any(|e| e.id == *id && e.on != *on)).collect();
            for (id, on) in change {
                self.switch_extension(id, on);
            }
            again(self, window, anchor);
            return true;
        }
        let name = match id {
            2000.. => BUTTONS.get(id - 2000).map(|b| b.to_string()),
            1000.. => self.extensions.get(id - 1000).map(|e| format!("ext:{}", e.id)),
            _ => return false,
        };
        let Some(name) = name.filter(|n| !self.is_off(n)) else { return true };
        let mut look = self.look.clone();
        let on = !look.buttons.contains(&name);
        look.pin(&name, on);
        self.set_look(look);
        again(self, window, anchor);
        true
    }

    // Developer tools

    /// The next window with tools belongs to the page in front here.
    pub(super) fn expect_tools(&mut self, window: WindowId) {
        let Some(t) = self.window(window).and_then(Window::tab) else { return };
        let (tab, process) = (t.id, t.core.as_ref().map_or(0, engine::process));
        crate::tools::watch(process);
        self.tools_for = Some(tab);
    }

    pub(super) fn toggle_tools(&mut self, window: WindowId) {
        let Some(t) = self.window(window).and_then(Window::tab).filter(|t| t.is_web()) else { return };
        if let Some(tools) = &t.tools {
            return tools.close();
        }
        self.expect_tools(window);
        self.web_page(window, |core| unsafe {
            let _ = core.OpenDevToolsWindow();
        });
    }

    pub(super) fn tools_opened(&mut self, hwnd: HWND) {
        let (docked, tab) = (self.tools.side != ToolsSide::Window, self.tools_for.take());
        let Some(w) = tab.and_then(|t| self.window_of(t)) else { return };
        let parent = w.hwnd;
        w.last_layout = None;
        let Some(t) = w.tabs.iter_mut().find(|t| Some(t.id) == tab).filter(|t| t.tools.is_none()) else { return };
        let mut tools = Tools::new(hwnd);
        if docked {
            let _ = tools.dock(parent);
        }
        t.tools = Some(tools);
    }

    pub(super) fn tools_closed(&mut self, hwnd: HWND) {
        for w in &mut self.windows {
            for t in &mut w.tabs {
                if let Some(mut tools) = t.tools.take_if(|t| t.inner == hwnd) {
                    tools.release(false);
                    t.page_width = None;
                    w.last_layout = None;
                }
            }
        }
    }

    /// The tab goes, and its tools with it.
    pub(super) fn drop_tools(tab: &mut Tab) {
        if let Some(mut tools) = tab.tools.take() {
            tools.release(false);
            tools.close();
        }
    }

    pub(super) fn size_tools(&mut self, window: WindowId, size: i32) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let (width, height) = window::client_size(hwnd);
        let plain = |size: i32| size * 1000 / window::scaled(hwnd, 1000).max(1);
        match self.tools.side {
            ToolsSide::Bottom => self.tools.height = plain(size.min(height)).max(120),
            _ => self.tools.width = plain(size.min(width)).max(200),
        }
        let saved = self.tools.save(&self.data_dir);
        self.check(saved);
    }

    pub(super) fn place_tools(&mut self, window: WindowId, side: ToolsSide) {
        self.tools.side = side;
        let saved = self.tools.save(&self.data_dir);
        self.check(saved);
        for w in &mut self.windows {
            w.last_layout = None;
            for tools in w.tabs.iter_mut().filter_map(|t| t.tools.as_mut()) {
                if side == ToolsSide::Window {
                    tools.release(true);
                } else {
                    let _ = tools.dock(w.hwnd);
                }
            }
        }
        if side != ToolsSide::Window && let Some(w) = self.window(window) {
            w.focus_page();
        }
    }

    // Profiles

    pub(super) fn reload_profiles(&mut self) {
        if let Ok(now) = Profiles::load(&self.root) {
            self.profiles = now;
        }
    }

    pub(super) fn change_profiles<T>(&mut self, change: impl FnOnce(&mut Profiles) -> T) -> Option<T> {
        let changed = Profiles::change(&self.root, change);
        self.reload_profiles();
        match changed {
            Ok(value) => Some(value),
            Err(e) => {
                self.check(Err(e));
                None
            }
        }
    }

    pub(super) fn add_profile(&mut self, window: WindowId, name: &str, color: &str, open: bool) {
        if let Some(id) = self.change_profiles(|p| {
            let id = p.add(name, color);
            p.set_open(&id, true);
            id
        }).filter(|_| open) {
            self.switch_profile(window, &id, None, None);
        }
    }

    pub(super) fn edit_profile(&mut self, id: &str, name: &str, color: &str) {
        self.change_profiles(|p| p.edit(id, name, color));
    }

    pub(super) fn start_with(&mut self, id: String) {
        self.change_profiles(|p| if p.get(&id).is_some() { p.start = id });
    }

    /// Every profile runs as a Dust of its own, so nothing can pass from one to another.
    pub(super) fn open_profile(&mut self, window: WindowId, id: &str) {
        self.reload_profiles();
        self.stand_in_row(id);
        let started = (id == profiles::GUEST || self.profiles.get(id).is_some())
            && std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--data-dir").arg(&self.root).arg("--profile").arg(id).spawn()).is_ok();
        if !started {
            self.notice(window, "The profile couldn't be opened.");
        }
    }

    /// The interface paints the profile's sign, and then asks for the shortcut.
    pub(super) fn paint_shortcut(&mut self, window: WindowId, id: &str) {
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "paint_shortcut", "id": id }));
        }
    }

    /// Puts an icon on the desktop that opens Dust with this profile.
    pub(super) fn profile_shortcut(&mut self, window: WindowId, id: &str, pictures: &[String]) {
        self.reload_profiles();
        let Some(name) = self.profiles.get(id).map(|p| p.name.clone()) else { return };
        let sizes: Vec<Vec<u8>> = pictures.iter().take(8).filter_map(|p| STANDARD.decode(p.strip_prefix("data:image/png;base64,")?).ok()).collect();
        // Windows remembers a picture by the name of its file, so another look needs another name.
        let picture = icon_file(&sizes).and_then(|file| {
            let folder = self.root.join("Shortcuts");
            let mut look = std::hash::DefaultHasher::new();
            std::hash::Hash::hash(&file, &mut look);
            let path = folder.join(format!("{id}-{:08x}.ico", std::hash::Hasher::finish(&look) as u32));
            std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, file)).ok().map(|()| path)
        });
        let made = window::desktop_link(&format!("Dust - {name}"), &format!("--data-dir \"{}\" --profile {id}", self.root.display()), picture.as_deref(), window::in_background().then_some(&self.root));
        self.notice(window, &if made { say!("\"{0}\" is on your desktop now.", format!("Dust - {name}")) } else { tr("The shortcut couldn't be made.") });
    }

    pub(super) fn delete_profile(&mut self, window: WindowId, id: &str) {
        self.reload_profiles();
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let Some((name, folder)) = self.profiles.get(id).map(|p| p.name.clone()).zip(self.profiles.folder(&self.root, id)) else { return };
        let question = format!("{}\n\n{}", say!("Delete the profile \"{0}\"?", name), tr("Its bookmarks, history, passwords and everything else in it will be gone for good. Files it downloaded stay."));
        if id == self.person {
            return self.notice(window, "You are in this profile now. Switch to another one, then delete it there.");
        }
        if id == profiles::FIRST || !self.ask(hwnd, &question, "Delete profile") {
            return;
        }
        if !crate::close_fully(&folder) {
            return self.notice(window, "This profile is still open. Close all of its windows, then delete it.");
        }
        let deleted = profiles::delete(&self.root, id);
        self.reload_profiles();
        self.notice(window, if deleted.is_ok() { "The profile was deleted." } else { "Some of its files are still in use. Wait a moment, then delete it again." });
    }

    // Side panels

    pub(super) fn set_panel(&mut self, window: WindowId, panel: Option<Panel>) {
        let Some(w) = self.window(window) else { return };
        w.panel = panel;
        if panel.is_none() {
            w.focus_page();
        }
    }
}

/// A file for Windows with the same picture in several sizes, each a PNG.
fn icon_file(pictures: &[Vec<u8>]) -> Option<Vec<u8>> {
    // The size is written in the first part of every PNG.
    let size = |p: &[u8]| p.starts_with(b"\x89PNG\r\n\x1a\n").then(|| p.get(16..24)).flatten().map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]])).filter(|s| (1..=256).contains(s));
    if pictures.is_empty() {
        return None;
    }
    let mut file = [0u16, 1, pictures.len() as u16].iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    let mut at = 6 + 16 * pictures.len() as u32;
    for picture in pictures {
        // 256 is written as 0.
        let side = size(picture)? as u8;
        file.extend([side, side, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend(at.to_le_bytes());
        at += picture.len() as u32;
    }
    pictures.iter().for_each(|p| file.extend(p));
    Some(file)
}
