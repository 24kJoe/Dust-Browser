//! What can be chosen on the settings page, and making it so.

use super::*;

impl App {
    /// Opens the settings at one of their sections.
    pub(super) fn settings_at(&mut self, window: WindowId, section: &str) {
        if let Some(w) = self.window(window) {
            w.send(&json!({ "type": "settings_at", "section": section }));
        }
        self.show(window, View::Settings);
    }

    /// The engine told which formats the graphics card leaves to the processor.
    pub(super) fn hard_films(&mut self, hard: &[String]) {
        match self.settings.set_hard_films(hard) {
            Ok(true) => {
                self.set_guard();
                self.films_changed();
            }
            Ok(false) => {}
            Err(e) => self.check(Err(e)),
        }
    }

    pub(super) fn choose(&mut self, choice: Choice) {
        let saved = self.settings.choose(choice.clone());
        self.check(saved);
        match choice {
            Choice::Zoom(percent) => {
                // A site that the person gave a size of its own keeps it.
                for t in self.windows.iter().flat_map(|w| &w.tabs) {
                    t.set_zoom(self.zooms.of(t.committed.as_ref()).unwrap_or(percent.clamp(50, 300)));
                }
            }
            Choice::AskDownload(on) => engine::ask_where(on),
            Choice::FocusHush(_) => self.settle_sounds(),
            Choice::AdsLevel(_) | Choice::SkipBetween(_) => self.set_guard(),
            Choice::Films(_) => {
                self.set_guard();
                self.films_changed();
            }
            Choice::SiteFont(_) => crate::guard::set_font(self.settings.site_font()),
            Choice::BlockAds(_) | Choice::Tracking(_) | Choice::AskPrivacy(_) => self.guard_changed(),
            Choice::DarkSites(_) => self.apply_theme(),
            Choice::Language(_) => self.speak(),
            Choice::FocusSound(_) => self.settle_calm(),
            Choice::CountTime(_) => self.count_time(),
            Choice::SmoothScroll(_) | Choice::ForeignCookies(_) | Choice::Graphics(_) | Choice::OnClose(_) | Choice::SearchAi(_) | Choice::StayReady(_) | Choice::Power(_) | Choice::DefaultAfter(_) | Choice::FocusPlain(_) | Choice::FocusTell(_) | Choice::FocusRounds(_) | Choice::FocusRest(_) | Choice::NoticeSound(_) | Choice::NoticeTune(_) | Choice::NoticeTop(_) | Choice::NoticeText(_) | Choice::NoticeWindows(_) | Choice::SleepAfter(_) | Choice::FocusMinutes(_) | Choice::FocusStay(_) => {}
        }
    }

    /// Uses the chosen language, or the one of Windows. The pages of the interface start again in it.
    pub(super) fn speak(&mut self) {
        let language = self.settings.language().unwrap_or_else(window::ui_language);
        if words::now() == language {
            return;
        }
        words::set(language);
        self.forget_guesses();
        self.name_me();
        self.popup.start_again();
        for (_, core) in self.windows.iter_mut().filter_map(|w| { w.last_layout = None; w.ui.as_ref() }) {
            unsafe {
                let _ = core.Reload();
            }
        }
    }

    /// The first profile is called "Me", in the language of Dust.
    pub(super) fn name_me(&mut self) {
        if let Some(name) = self.profiles.named_in_this_language() {
            self.change_profiles(|p| if let Some(first) = p.list.iter_mut().find(|p| p.id == browser_core::profiles::FIRST) { first.name = name });
        }
    }

    pub(super) fn download_folder(&self) -> Option<PathBuf> {
        self.settings.download_folder().map(PathBuf::from).or_else(window::downloads_folder)
    }

    /// Private windows have a profile of their own, so every open page is told.
    pub(super) fn apply_engine_settings(&mut self) {
        let folder = self.download_folder();
        for core in self.windows.iter().flat_map(|w| &w.tabs).filter_map(|t| t.core.as_ref()) {
            let _ = engine::set_profile(core, folder.as_deref());
        }
    }

    pub(super) fn choose_download_folder(&mut self, window: WindowId, change: bool) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let folder = if change {
            let Some(folder) = window::choose(hwnd, "Choose where downloads go", None) else { return };
            Some(folder)
        } else {
            None
        };
        let saved = self.settings.set_download_folder(folder.as_deref());
        self.check(saved);
        self.apply_engine_settings();
    }

    /// The person says whether they want a program at all, and where a file goes if they like to be asked. Anything but a place means it is not wanted.
    pub(super) fn place_download(&mut self, tab: TabId, request: PlaceRequest, wanted: bool) {
        if !wanted && is_risky(&request.path) {
            return self.hold(tab, request);
        }
        let hwnd = self.window_of(tab).map(|w| w.hwnd).unwrap_or_default();
        let place = if self.settings.ask_download() { window::save_dialog(hwnd, std::path::Path::new(&request.path), false).map(|(path, _)| path) } else { Some(request.path.clone()) };
        let placed = place.filter(|path| unsafe { request.args.SetResultFilePath(&HSTRING::from(path.as_str())).is_ok() });
        match placed {
            Some(path) => {
                self.handle(Event::Download { tab, operation: request.operation.clone(), path });
            }
            None => unsafe {
                let _ = request.args.SetCancel(true);
            },
        }
    }

    pub(super) fn clear_some(&mut self, window: WindowId, what: Clearing) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        let Clearing { history, cookies, cache, downloads, rules, hours } = what;
        if !(history || cookies || cache || downloads || rules) {
            return self.notice(window, "Choose what to delete first.");
        }
        let names: Vec<String> = [(history, "history"), (cookies, "cookies and site data"), (cache, "saved website files"), (downloads, "the list of downloads"), (rules, "site permissions")]
            .into_iter().filter(|(on, _)| *on).map(|(_, name)| tr(name)).collect();
        let listed = match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => say!("{0} and {1}", rest.join(if words::now() == Language::Ar { "، " } else { ", " }), last),
            _ => names.concat(),
        };
        let when = match hours { 0 => tr("from all time"), 1 => tr("from the last hour"), 24 => tr("from the last 24 hours"), h => say!("from the last {0} days", h / 24) };
        let signs_out = if cookies { format!(" {}", tr("You may be signed out of websites.")) } else { String::new() };
        if !self.ask(hwnd, &format!("{}{signs_out} {}", say!("Delete {0} {1}?", listed, when), tr("This can't be undone.")), "Delete") {
            return;
        }
        let since = if hours == 0 { 0 } else { site::now().saturating_sub(u64::from(hours) * 3600) };
        if history {
            let saved = self.history.clear_since(since);
            self.closed = ClosedTabs::default();
            self.forget_guesses();
            self.check(saved);
            self.clear_talks(since);
            self.forget_mended();
            if since == 0 {
                self.forget_icons();
            }
        }
        if downloads {
            self.downloads.retain(Download::active);
            let saved = self.log.clear_since(since);
            self.check(saved);
        }
        if rules {
            // They have no time of their own, so all of them go.
            let saved = self.rules.forget_sites();
            self.check(saved);
            self.settle_sounds();
            self.send_rules(window);
        }
        if history || cookies || cache || downloads {
            self.on_profile(Box::new(move |core| {
                if engine::clear_since(core, history, cookies, cache, downloads, since).is_err() {
                    post(Event::Cleared { ok: false, what: Cleared::Browsing });
                }
            }));
        } else {
            self.notice(window, "Browsing data cleared.");
        }
    }

    pub(super) fn reset_settings(&mut self, window: WindowId) {
        let Some(hwnd) = self.window(window).map(|w| w.hwnd) else { return };
        if !self.ask(hwnd, "Set every setting back to how it was at first? Your bookmarks, history, passwords, site permissions, colors and extensions stay.", "Reset settings") {
            return;
        }
        let saved = self.settings.reset();
        self.check(saved);
        self.assist(window, crate::events::AssistCommand::On { on: false });
        self.settings_changed();
        self.notice(window, "Settings are back to how they were at first.");
    }

    /// Lets everything follow after many settings changed at once.
    pub(super) fn settings_changed(&mut self) {
        self.forget_guesses();
        self.guard_changed();
        self.apply_theme();
        self.apply_keeps();
        self.apply_engine_settings();
        self.speak();
        crate::guard::set_font(self.settings.site_font());
        for choice in [Choice::Zoom(self.settings.zoom()), Choice::AskDownload(self.settings.ask_download())] {
            self.choose(choice);
        }
        self.settle_sounds();
    }
}
