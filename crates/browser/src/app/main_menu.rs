//! The menu behind the three dots, the menu of the profile, and everything that can be chosen in them.
//! Every line has one number, which means the same wherever the line is shown.

use super::*;
use crate::{engine::Edit, extensions, popup::Link};
use browser_core::profiles::{GUEST, Person};
use serde_json::Value;

const RECENT: usize = 8;
const CLOSED: usize = 5;
const LINKS: usize = 100;
const PEOPLE: usize = 600;
const GROUPS: usize = 700;
const EXTENSIONS: usize = 800;

/// A line that opens a list of its own beside the menu.
fn more(icon: &str, label: &str, groups: Vec<Vec<Value>>) -> Value {
    titled(icon, label, groups.into_iter().map(|g| ("", g)).collect())
}

/// The same, with a title above some of its groups.
fn titled(icon: &str, label: &str, groups: Vec<(&str, Vec<Value>)>) -> Value {
    let groups: Vec<_> = groups.into_iter().filter(|(_, g)| !g.is_empty()).map(|(title, rows)| json!({ "title": tr(title), "rows": rows })).collect();
    json!({ "id": 0, "icon": icon, "label": tr(label), "sub": { "groups": groups } })
}

fn ticked(mut row: Value, on: bool) -> Value {
    row["checked"] = on.into();
    row
}

fn only_if(mut row: Value, possible: bool) -> Value {
    row["disabled"] = (!possible).into();
    row
}

impl App {
    pub(super) fn is_guest(&self) -> bool {
        self.person == GUEST
    }

    /// The profile of this Dust. A guest is on no list.
    pub(super) fn me(&self) -> Person {
        self.profiles.get(&self.person).cloned().unwrap_or_else(|| Person { id: GUEST.into(), name: tr("Guest"), color: "grey".into(), open: true })
    }

    pub(super) fn menu(&mut self, id: WindowId, anchor: Anchor) {
        let mut zoom = 1.0;
        self.page(id, |controller, _| unsafe {
            let _ = controller.ZoomFactor(&mut zoom);
        });
        self.reload_profiles();
        let mut links = Vec::new();
        let Some(w) = self.window(id) else { return };
        let (focused, private) = (w.only.is_some(), w.private);
        let readable = w.tab().is_some_and(|t| t.readable && t.is_web());
        let reading = w.tab().is_some_and(|t| t.view == View::Reader);
        let page = w.tab().filter(|t| t.is_web()).and_then(|t| t.page()).cloned();
        // Only what others can open too may be sent to a website that translates it.
        let public = page.as_ref().is_some_and(|u| matches!(u.scheme(), "http" | "https") && !is_local(u));
        let shown = self.look.buttons.clone();
        let pin = |row, name| with_pin(row, name, &shown);

        let top = if focused { Vec::new() } else {
            vec![line(10, "add", "New tab\tCtrl+T"), line(11, "window", "New window\tCtrl+N"), line(4, "private", "Private\tCtrl+Shift+N")]
        };

        let me = self.me();
        let mut yours = Vec::new();
        if focused {
            yours.push(line(17, "focus", "Leave focus mode\tCtrl+Shift+F"));
        }
        // A private window belongs to no profile and keeps nothing, so it has none of what a profile has.
        if !private {
            yours.push(json!({ "id": 0, "face": [me.name, me.color], "label": me.name, "tall": true, "sub": self.profile_content(id) }));
            yours.push(self.passwords_line());
            yours.push(self.history_line(focused, &mut links));
        }
        yours.push(pin(line(12, "downloads", "Downloads\tCtrl+J"), "downloads"));
        if !private {
            yours.push(self.bookmarks_line(page.as_ref(), &mut links));
        }
        if !focused {
            yours.push(self.groups_line(id));
        }
        if !focused && !private {
            yours.push(self.extensions_line());
        }
        if !focused && !private {
            yours.push(pin(line(56, "clock", "Screen time"), "time"));
        }
        if !private {
            yours.push(line(34, "remove", "Delete browsing data\tCtrl+Shift+Del"));
        }

        let web = page.is_some();
        let mut tools = vec![only_if(pin(line(13, "print", "Print\tCtrl+P"), "print"), web)];
        if reading || readable {
            tools.push(line(19, "reader", if reading { "Leave reader view\tF9" } else { "Reader view\tF9" }));
        }
        if !focused {
            tools.extend([only_if(line(43, "copyImage", "Copy picture of the page"), web), only_if(line(44, "translate", "Translate"), public)]);
        }
        tools.push(more("findEdit", "Edit", vec![
            vec![only_if(pin(line(5, "find", "Find in page\tCtrl+F"), "find"), web)],
            vec![only_if(line(45, "cut", "Cut\tCtrl+X"), web), only_if(line(46, "copy", "Copy\tCtrl+C"), web), only_if(line(47, "paste", "Paste\tCtrl+V"), web), only_if(line(48, "selectAll", "Select all\tCtrl+A"), web)],
        ]));
        tools.push(more("share", "Save and share", vec![
            vec![line(49, "cast", "Cast to a screen")],
            vec![only_if(line(14, "save", "Save page as\tCtrl+S"), web), only_if(pin(line(20, "copyLinkLocation", "Copy link"), "copy_link"), web), only_if(line(57, "code2", "Show page as QR code"), web)],
        ]));
        let mut others = Vec::new();
        if !focused {
            others.extend([pin(line(17, "focus", "Focus on this tab\tCtrl+Shift+F"), "focus"), line(18, "search", "Search tabs\tCtrl+Shift+A"), line(55, "split", "Split view\tAlt+Shift+N")]);
        }
        others.push(pin(line(22, "media", "Music and video"), "media"));
        tools.push(more("toolbox", "More", vec![
            others,
            vec![pin(line(24, "paint", "Customize Dust"), "customize"), line(26, "pin", "Toolbar buttons")],
            vec![pin(line(50, "tasks", "Task manager\tShift+Esc"), "tasks"), pin(line(21, "code", "Developer tools\tF12"), "devtools")],
        ]));

        let help = more("help", "Help", vec![vec![line(72, "info", "What's new"), line(73, "help", "Help on the web"), line(74, "star", "Rate Dust"), line(16, "keyboard", "Keyboard shortcuts\tF1"), line(53, "info", "About Dust")]]);
        let content = json!({
            "type": "main", "top": top,
            "sections": [{ "title": tr(if private { "Private window" } else { "Yours" }), "rows": yours }, { "title": tr("This page"), "zoom": format!("{:.0}%", zoom * 100.0), "zooms": web, "rows": tools }],
            "foot": [line(41, "exit", "Exit"), line(9, "settings", "Settings\tCtrl+,"), help],
        });
        self.open_popup(id, anchor, Kind::Main(links), content);
    }

    /// Where the search engine that is used here keeps what belongs to the person. Not every one has accounts.
    fn account(&self, window: WindowId) -> Option<(&'static str, &'static str)> {
        let private = self.windows.iter().any(|w| w.id == window && w.private);
        Some(match search::engine_name(self.search_prefix(private))? {
            "Google" => ("Your Google Account", "https://myaccount.google.com/"),
            "Bing" => ("Your Bing account", "https://account.microsoft.com/"),
            "Brave Search" => ("Brave Search settings", "https://search.brave.com/settings"),
            "DuckDuckGo" => ("DuckDuckGo settings", "https://duckduckgo.com/settings"),
            _ => return None,
        })
    }

    fn passwords_line(&self) -> Value {
        more("key", "Passwords", vec![
            vec![ticked(line(35, "key", "Offer to save passwords"), self.settings.save_passwords()), ticked(line(36, "edit", "Remember form entries"), self.settings.autofill())],
            vec![line(37, "remove", "Delete saved passwords"), line(38, "remove", "Delete form entries")],
            vec![line(54, "key", "Saved passwords")],
        ])
    }

    fn link(&self, links: &mut Vec<Link>, icon: &str, title: &str, link: Link) -> Value {
        let url = match &link { Link::Closed(url) | Link::Page(url) => url.clone() };
        links.push(link);
        json!({ "id": LINKS + links.len() - 1, "icon": icon, "image": self.icon_for(&url), "label": if title.is_empty() { &url } else { title }, "hint": url })
    }

    fn history_line(&self, focused: bool, links: &mut Vec<Link>) -> Value {
        let shown = &self.look.buttons;
        let mut groups = vec![("", vec![line(3, "history", "History\tCtrl+H"), with_pin(line(32, "panel", "History panel"), "history", shown)])];
        {
            if !focused {
                groups.push(("Recently closed", self.closed.newest().take(CLOSED).map(|c| self.link(links, "undo", &c.title, Link::Closed(c.url.clone()))).collect()));
            }
            let mut seen = HashSet::new();
            groups.push(("Recent", self.history.all().filter(|p| seen.insert(p.url.as_str())).take(RECENT).map(|p| self.link(links, "globe", &p.title, Link::Page(p.url.clone()))).collect()));
        }
        titled("history", "History", groups)
    }

    fn bookmarks_line(&self, page: Option<&Url>, links: &mut Vec<Link>) -> Value {
        let mut first = Vec::new();
        if let Some(url) = page {
            first.push(if self.favorites.contains(url.as_str()) { line(1, "favorite_on", "Remove bookmark\tCtrl+D") } else { line(1, "favorite", "Add bookmark\tCtrl+D") });
        }
        first.extend([ticked(line(30, "bar", "Show bookmarks bar"), self.look.bookmarks_bar), with_pin(line(31, "panel", "Bookmarks panel"), "bookmarks", &self.look.buttons), line(2, "favorites", "All bookmarks\tCtrl+Shift+O")]);
        let kept = self.favorites.search("").into_iter().rev().take(RECENT).map(|p| self.link(links, "globe", &p.title, Link::Page(p.url.clone()))).collect();
        more("favorite", "Bookmarks", vec![first, kept])
    }

    fn groups_line(&mut self, window: WindowId) -> Value {
        let Some(w) = self.windows.iter().find(|w| w.id == window) else { return Value::Null };
        if !w.private {
            // All that are kept, open or not.
            let groups = self.saved_groups.all().iter().take(EXTENSIONS - GROUPS).enumerate().map(|(i, g)| {
                let mut row = named(GROUPS + i, "group", &if g.name.is_empty() { tr("Unnamed group") } else { g.name.clone() });
                (row["color"], row["chip"]) = (g.color.as_str().into(), g.tabs.len().to_string().into());
                row
            }).collect();
            return more("group", "Tab groups", vec![vec![line(39, "add", "New group with this tab")], groups]);
        }
        let groups = w.groups.iter().enumerate().map(|(i, (id, g))| {
            let mut row = named(GROUPS + i, "group", &if g.name.is_empty() { tr("Unnamed group") } else { g.name.clone() });
            row["color"] = g.color.as_str().into();
            row["chip"] = w.tabs.iter().filter(|t| t.group == Some(*id)).count().to_string().into();
            row
        }).collect();
        more("group", "Tab groups", vec![vec![line(39, "add", "New group with this tab")], groups])
    }

    fn extensions_line(&self) -> Value {
        let own = self.extensions.iter().enumerate().filter(|(_, e)| e.on).map(|(i, e)| {
            let picture = extensions::root_of(&self.data_dir, &e.folder).and_then(|r| extensions::picture(&r));
            json!({ "id": EXTENSIONS + i, "icon": "extension", "image": picture, "label": e.name })
        }).collect();
        let manage = with_pin(line(23, "extension", "Manage extensions"), "extensions", &self.look.buttons);
        more("extension", "Extensions", vec![vec![manage, line(51, "globe", "Visit Chrome Web Store")], own])
    }

    /// What is in the menu of the profile, whether it hangs on its button or beside the main menu.
    fn profile_content(&self, window: WindowId) -> Value {
        let (me, guest) = (self.me(), self.is_guest());
        let pin = with_pin(json!({}), "profile", &self.look.buttons)["pin"].clone();
        let mut own = vec![line(64, "key", "Passwords")];
        if let Some((label, _)) = self.account(window) {
            own.push(line(63, "account", label));
        }
        if !guest {
            own.extend([line(25, "edit", "Edit this profile"), line(67, "openLinkInNewWindow", "Put on the desktop")]);
        }
        own.extend([with_pin(line(24, "paint", "Customize Dust"), "customize", &self.look.buttons), line(62, "exit", if guest { "Close guest profile" } else { "Close this profile" })]);
        let mut groups = vec![json!({ "rows": own })];
        if !guest {
            let others: Vec<_> = self.profiles.list.iter().enumerate().filter(|(_, p)| p.id != self.person)
                .map(|(i, p)| json!({ "id": PEOPLE + i, "face": [p.name, p.color], "label": p.name })).collect();
            if !others.is_empty() {
                groups.push(json!({ "title": tr("Other profiles"), "rows": others }));
            }
            if self.windows.iter().any(|w| w.id == window && !w.private) && window::relative_seen().is_some() {
                groups.push(json!({ "rows": [line(66, "people", "Back into one window")] }));
            }
            groups.push(json!({ "rows": [line(60, "addPerson", "Add profile"), line(61, "guest", "Open guest profile"), line(65, "people", "Manage profiles")] }));
        }
        let about = if guest { "Nothing is kept after you close it" } else { "Profile on this computer" };
        json!({ "head": [me.name, me.color], "about": tr(about), "head_pin": pin, "groups": groups })
    }

    pub(super) fn profile_menu(&mut self, window: WindowId, anchor: Anchor) {
        self.reload_profiles();
        let mut content = self.profile_content(window);
        content["type"] = "menu".into();
        self.open_popup(window, anchor, Kind::Person, content);
    }

    pub(super) fn menu_chosen(&mut self, id: WindowId, choice: usize, links: &[Link], anchor: Anchor) {
        match choice {
            1 => self.shortcut(id, Shortcut::Favorite),
            2 => self.show(id, View::Favorites),
            3 => self.show(id, View::History),
            4 => self.shortcut(id, Shortcut::PrivateWindow),
            5 => self.shortcut(id, Shortcut::Find),
            55 => self.shortcut(id, Shortcut::SplitView),
            56 => self.show(id, View::Time),
            6 => self.shortcut(id, Shortcut::ZoomIn),
            7 => self.shortcut(id, Shortcut::ZoomOut),
            8 => self.shortcut(id, Shortcut::ZoomReset),
            9 => self.show(id, View::Settings),
            53 => self.settings_at(id, "about"),
            72 => self.update_command(id, UpdateCommand::News),
            73 => self.update_command(id, UpdateCommand::Help),
            74 => self.settings_at(id, "feedback"),
            54 | 64 => self.show(id, View::Passwords),
            10 => self.shortcut(id, Shortcut::NewTab),
            11 => self.shortcut(id, Shortcut::NewWindow),
            12 => self.shortcut(id, Shortcut::Downloads),
            13 => self.shortcut(id, Shortcut::Print),
            14 => self.shortcut(id, Shortcut::SavePage),
            15 => self.shortcut(id, Shortcut::FullScreen),
            16 => self.shortcut(id, Shortcut::Help),
            17 => self.shortcut(id, Shortcut::FocusMode),
            18 => self.shortcut(id, Shortcut::SearchTabs),
            19 => self.shortcut(id, Shortcut::Reader),
            20 => self.copy_link(id, None),
            57 => {
                let page = self.window(id).and_then(Window::tab).and_then(|t| t.page()).map(Url::to_string);
                self.show_code(id, page);
            }
            21 => self.shortcut(id, Shortcut::DevTools),
            22 => self.set_panel(id, Some(Panel::Media)),
            23 => self.show(id, View::Extensions),
            24 => self.set_panel(id, Some(Panel::Customize)),
            25 | 65 => self.show(id, View::Profiles),
            26 => self.buttons_menu(id, anchor),
            30 => {
                let mut look = self.look.clone();
                look.bookmarks_bar = !look.bookmarks_bar;
                self.set_look(look);
            }
            31 => self.set_panel(id, Some(Panel::Bookmarks)),
            32 => self.set_panel(id, Some(Panel::History)),
            34 => self.shortcut(id, Shortcut::ClearData),
            // The menu is gone by then, so what has changed is said.
            35 => {
                let on = !self.settings.save_passwords();
                self.command(id, Command::SetPasswords { on });
                self.notice(id, if on { "Dust offers to save passwords now." } else { "Dust doesn't offer to save passwords any more." });
            }
            36 => {
                let on = !self.settings.autofill();
                self.command(id, Command::SetAutofill { on });
                self.notice(id, if on { "Dust remembers what you type into forms now." } else { "Dust doesn't remember what you type into forms any more." });
            }
            37 => self.command(id, Command::ForgetPasswords),
            38 => self.command(id, Command::ForgetAutofill),
            39 => {
                if let Some(tab) = self.window(id).filter(|w| w.only.is_none()).map(|w| w.active) {
                    self.new_group(id, tab, anchor);
                }
            }
            41 => self.exit(),
            62 => {
                let person = self.person.clone();
                self.close_profile(id, &person);
            }
            43 => self.ask_picture(id),
            44 => self.translate(id),
            45 => self.edit(id, Edit::Cut),
            46 => self.edit(id, Edit::Copy),
            47 => self.edit(id, Edit::Paste),
            48 => self.edit(id, Edit::SelectAll),
            49 => {
                if let Some(hwnd) = self.window(id).map(|w| w.hwnd) && !window::cast(hwnd) {
                    self.notice(id, "Windows couldn't look for screens. Try Windows key + K.");
                }
            }
            50 => self.set_panel(id, Some(Panel::Tasks)),
            51 => self.command(id, Command::OpenStore),
            60 => {
                self.show(id, View::Profiles);
                if let Some(w) = self.window(id) {
                    w.focus_ui("profile-name");
                }
            }
            61 => self.open_profile(id, GUEST),
            67 => {
                let person = self.person.clone();
                self.paint_shortcut(id, &person);
            }
            66 => if let Some(relative) = window::relative_seen() {
                self.join_relative(id, relative);
            },
            63 => if let Some((_, address)) = self.account(id) {
                self.new_tab(id, Url::parse(address).ok());
            },
            LINKS..PEOPLE => match links.get(choice - LINKS) {
                Some(Link::Page(url)) => self.command(id, Command::Open { url: url.clone() }),
                Some(Link::Closed(url)) => {
                    if !self.refuses(id) && let Ok(page) = Url::parse(url) {
                        self.closed.take(url);
                        self.new_tab(id, Some(page));
                    }
                }
                None => {}
            },
            PEOPLE..GROUPS => {
                if let Some(person) = self.profiles.list.get(choice - PEOPLE).map(|p| p.id.clone()) {
                    self.switch_profile(id, &person, None, None);
                }
            }
            GROUPS..EXTENSIONS => {
                let Some(w) = self.window(id) else { return };
                if !w.private {
                    if let Some(group) = self.saved_groups.all().get(choice - GROUPS).map(|g| g.id) {
                        self.show_group(id, group);
                    }
                    return;
                }
                let Some((group, g)) = w.groups.get_mut(choice - GROUPS) else { return };
                g.folded = false;
                let group = *group;
                if let Some(tab) = w.tabs.iter().find(|t| t.group == Some(group)).map(|t| t.id) {
                    self.select(id, tab);
                }
            }
            EXTENSIONS..1000 => {
                if let Some(extension) = self.extensions.get(choice - EXTENSIONS).map(|e| e.id.clone()) {
                    self.press_extension(id, &extension, anchor);
                }
            }
            _ => {}
        }
    }

    /// Closes every window of this profile. One that has to stay, because of a download, stops it.
    pub(super) fn exit(&mut self) {
        let ids: Vec<WindowId> = self.windows.iter().map(|w| w.id).collect();
        // The first normal window is the one whose tabs come back, so it goes last.
        let last = self.windows.iter().find(|w| !w.private).map(|w| w.id);
        for id in ids.into_iter().filter(|id| Some(*id) != last).chain(last) {
            self.close_window(id);
            if self.windows.iter().any(|w| w.id == id) {
                return;
            }
        }
    }

    fn edit(&mut self, window: WindowId, what: Edit) {
        let Some(tab) = self.window(window).map(|w| w.active) else { return };
        self.web_page(window, |core| {
            // First, as cutting takes the selection away.
            engine::check_edit(core, tab, what);
            let _ = engine::edit(core, what);
        });
    }

    /// Opens Google's translation of the page, in the language of Dust.
    pub(super) fn translate(&mut self, window: WindowId) {
        let Some(page) = self.window(window).and_then(Window::tab).filter(|t| t.is_web()).and_then(|t| t.page()).cloned() else { return };
        let address = Url::parse_with_params("https://translate.google.com/translate", [("sl", "auto"), ("tl", words::now().code()), ("u", page.as_str())]);
        self.new_tab(window, address.ok());
    }

    pub(super) fn ask_picture(&mut self, window: WindowId) {
        let Some(tab) = self.window(window).map(|w| w.active) else { return };
        self.web_page(window, |core| {
            if engine::picture(core, tab).is_err() {
                post(Event::Picture { tab, png: Vec::new() });
            }
        });
    }

    pub(super) fn picture_ready(&mut self, tab: TabId, png: &[u8]) {
        let Some((window, hwnd)) = self.window_of(tab).map(|w| (w.id, w.hwnd)) else { return };
        if png.is_empty() || !window::copy_picture(hwnd, png) {
            return self.notice(window, "The picture of the page couldn't be copied. Try again.");
        }
        self.notice(window, "A picture of the page was copied. Paste it wherever you like.");
    }
}
