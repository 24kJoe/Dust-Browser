//! Dust on the Mac: what the model wants done, done with Dust View.

#[cfg(target_os = "macos")]
mod program {
    use dust_mac::{files, model::{Action, Model}};
    use dust_view::{Host, Own, OwnPages, PageEvent, PageId, Start};
    use std::{cell::{Cell, RefCell}, collections::VecDeque, path::PathBuf, rc::Rc, time::{Duration, Instant}};

    /// A click on the menu's button takes the keyboard from the open menu first. That one click must not open it again.
    const SAME_CLICK: Duration = Duration::from_millis(300);

    struct Dust {
        model: RefCell<Model>,
        /// What is still to be done. The engine calls from the middle of its work, so nothing is done at once.
        todo: RefCell<VecDeque<Action>>,
        menu_left: Cell<Option<Instant>>,
        this: std::rc::Weak<Dust>,
    }

    impl Dust {
        fn plan(&self, actions: Vec<Action>) {
            if actions.is_empty() {
                return;
            }
            self.todo.borrow_mut().extend(actions);
            if let Some(dust) = self.this.upgrade() {
                dust_view::later(move || {
                    while let Some(action) = { let next = dust.todo.borrow_mut().pop_front(); next } {
                        dust.perform(action);
                    }
                    let title = dust.model.borrow().title();
                    dust_view::set_title(&title);
                });
            }
        }

        fn place(&self) {
            let ((width, height), scale) = (dust_view::size(), dust_view::scale());
            // The engine can ask in the middle of the model's own work. Then the place is on its way already.
            let Ok(place) = self.model.try_borrow().map(|m| m.place(width, height, scale)) else { return };
            dust_view::place_pages(place);
        }

        fn perform(&self, action: Action) {
            match action {
                Action::Create { tab, url } => dust_view::create_page(tab, &url),
                Action::Load { tab, url } => dust_view::load(tab, &url),
                Action::Back(tab) => dust_view::go_back(tab),
                Action::Forward(tab) => dust_view::go_forward(tab),
                Action::Reload(tab) => dust_view::reload(tab),
                Action::Stop(tab) => dust_view::stop(tab),
                Action::Remove(tab) => dust_view::remove_page(tab),
                Action::Show(tab) => {
                    self.place();
                    dust_view::show_page(tab);
                }
                Action::Place => self.place(),
                Action::Send(json) => dust_view::send(Own::Window, &json),
                Action::SendMenu(json) => dust_view::send(Own::Menu, &json),
                Action::PlaceMenu { right, top, width, height } => {
                    let scale = dust_view::scale().max(0.1);
                    let points = |pixels: i32| (f64::from(pixels) / scale).ceil() as i32;
                    dust_view::show_menu(points(right), points(top), points(width), points(height));
                }
                Action::CloseMenu => dust_view::hide_menu(),
                Action::FocusPage(tab) => dust_view::focus(Some(tab)),
                Action::FocusInterface => dust_view::focus(None),
                Action::Fullscreen(on) => dust_view::set_fullscreen(on),
                Action::CloseWindow => dust_view::close(),
            }
        }
    }

    impl Host for Dust {
        fn heard(&self, from: Own, message: &str) {
            let todo = match from {
                Own::Window if message.starts_with(r#"{"cmd":"menu""#) && self.menu_left.take().is_some_and(|at| at.elapsed() < SAME_CLICK) => return,
                Own::Window => self.model.borrow_mut().heard(message),
                Own::Menu => self.model.borrow_mut().menu_heard(message),
            };
            self.plan(todo);
        }

        fn page(&self, page: PageId, event: PageEvent) {
            let todo = self.model.borrow_mut().page(page, event);
            self.plan(todo);
        }

        fn may_go(&self, page: PageId, url: &str, by_person: bool) -> bool {
            let (may, todo) = self.model.borrow_mut().may_go(page, url, by_person);
            self.plan(todo);
            may
        }

        fn laid_out(&self) {
            self.place();
        }

        fn command(&self, name: &str) {
            let todo = self.model.borrow_mut().shortcut(name);
            self.plan(todo);
        }

        fn menu_left(&self) {
            let todo = self.model.borrow_mut().close_menu();
            if !todo.is_empty() {
                self.menu_left.set(Some(Instant::now()));
            }
            self.plan(todo);
        }

        fn look_changed(&self) {
            let todo = self.model.borrow_mut().set_dark(dust_view::is_dark());
            self.plan(todo);
        }
    }

    /// `#rrggbb` as the engine wants it.
    fn color(text: &str) -> u32 {
        0xff00_0000 | u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0xff_ffff) & 0xff_ffff
    }

    pub fn run() -> Result<(), String> {
        let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("there is no home folder")?;
        let mut start = Start {
            data: home.join("Library/Application Support/Dust"),
            pages: OwnPages { origin: files::ORIGIN, host: files::HOST, headers: &files::HEADERS, find: |path| files::find(path).map(|f| (f.body, f.kind)) },
            background: 0,
            debugging_port: 0,
            mock_keychain: false,
        };
        // Only tests need these, and what people get doesn't have them.
        #[cfg(debug_assertions)]
        {
            if let Some(data) = std::env::var_os("DUST_TEST_DATA") {
                (start.data, start.mock_keychain) = (data.into(), true);
            }
            start.debugging_port = std::env::var("DUST_TEST_PORT").ok().and_then(|port| port.parse().ok()).unwrap_or(0);
        }
        let model = Model::new(dust_view::is_dark());
        start.background = color(model.page_color());
        dust_view::run(start, Rc::new_cyclic(|this| Dust { model: RefCell::new(model), todo: RefCell::default(), menu_left: Cell::default(), this: this.clone() }))
    }
}

#[cfg(target_os = "macos")]
fn main() {
    if let Err(problem) = program::run() {
        eprintln!("Dust: {problem}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This is Dust for the Mac. On Windows, start `browser`.");
}
