//! Two pages in Chrome's own style, each in a window without a frame that hangs on a third one. See `dust-mac-experiment.rs`.

use super::{app, load_engine};
use cef::{args::Args, *};
use std::{cell::RefCell, path::Path};

#[derive(Default)]
struct Seen {
    main: Option<Window>,
    pages: Vec<Window>,
    loaded: usize,
    extended: usize,
    before: Vec<Rect>,
    line: String,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::new(Seen::default());
}

fn seen<T>(look: impl FnOnce(&mut Seen) -> T) -> T {
    SEEN.with(|s| look(&mut s.borrow_mut()))
}

fn in_a_while(milliseconds: i64, work: impl FnOnce() + 'static) {
    post_delayed_task(ThreadId::UI, Some(&mut super::Later::new(std::rc::Rc::new(RefCell::new(Some(Box::new(work)))))), milliseconds);
}

wrap_app! {
    struct Trial {
        extension: String,
        address: String,
    }

    impl App {
        fn on_before_command_line_processing(&self, _process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            if let Some(line) = command_line {
                line.append_switch(Some(&"use-mock-keychain".into()));
                line.append_switch_with_value(Some(&"load-extension".into()), Some(&self.extension.as_str().into()));
                line.append_switch_with_value(Some(&"disable-features".into()), Some(&"DisableLoadExtensionCommandLineSwitch".into()));
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(Begin::new(self.address.clone()))
        }
    }
}

wrap_browser_process_handler! {
    struct Begin {
        address: String,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let main = window_create_top_level(Some(&mut Plain::new(None, 0)));
            seen(|s| s.main = main);
            // The extension has to be there before the pages.
            let address = self.address.clone();
            in_a_while(4000, move || {
                for number in 0..2 {
                    let view = browser_view_create(Some(&mut Watch::new()), Some(&address.as_str().into()), Some(&BrowserSettings::default()), None, None, Some(&mut Chrome::new()));
                    if let Some(window) = window_create_top_level(Some(&mut Plain::new(view, number))) {
                        seen(|s| s.pages.push(window));
                    }
                }
            });
            in_a_while(14000, || {
                let main = seen(|s| { s.before = s.pages.iter().map(|w| w.bounds_in_screen()).collect(); s.main.clone() });
                if let Some(main) = main {
                    let at = main.bounds_in_screen();
                    main.set_position(Some(&Point { x: at.x + 60, y: at.y + 40 }));
                }
            });
            in_a_while(16000, || {
                let after: Vec<Rect> = seen(|s| s.pages.clone()).iter().map(|w| w.bounds_in_screen()).collect();
                seen(|s| {
                    let followed = after.len() == 2 && s.before.iter().zip(&after).all(|(b, a)| (a.x - b.x, a.y - b.y) == (60, 40));
                    s.line = format!(r#"{{"windows":{},"loaded":{},"followed":{followed},"extended":{}}}"#, after.len(), s.loaded, s.extended);
                });
                quit_message_loop();
            });
        }
    }
}

wrap_client! {
    struct Watch;

    impl Client {
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(Loaded::new())
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(Titled::new())
        }
    }
}

wrap_load_handler! {
    struct Loaded;

    impl LoadHandler {
        fn on_load_end(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, http_status_code: i32) {
            if http_status_code == 200 {
                seen(|s| s.loaded += 1);
            }
        }
    }
}

wrap_display_handler! {
    struct Titled;

    impl DisplayHandler {
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if title.is_some_and(|t| t.to_string() == "extended") {
                seen(|s| s.extended += 1);
            }
        }
    }
}

wrap_browser_view_delegate! {
    struct Chrome {}

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::CHROME
        }
    }
}

wrap_window_delegate! {
    struct Plain {
        page: Option<BrowserView>,
        number: i32,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            if let Some(page) = &self.page {
                window.add_child_view(Some(&mut View::from(page)));
            }
            window.show();
        }

        fn parent_window(&self, _window: Option<&mut Window>, _is_menu: Option<&mut i32>, _can_activate_menu: Option<&mut i32>) -> Option<Window> {
            self.page.as_ref().and_then(|_| seen(|s| s.main.clone()))
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            if self.page.is_some() { Rect { x: 120 + 420 * self.number, y: 200, width: 400, height: 400 } } else { Rect { x: 100, y: 100, width: 880, height: 540 } }
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 {
            i32::from(self.page.is_some())
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            1
        }
    }
}

/// Runs the trial, and says in one line of JSON what was seen.
pub fn run_experiment(data: &Path, extension: &Path, address: &str) -> Result<String, String> {
    let loader = load_engine(false)?;
    app::install();
    let args = Args::new();
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let data = CefString::from(data.to_string_lossy().as_ref());
    let settings = Settings { root_cache_path: data.clone(), cache_path: data, ..Default::default() };
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut Trial::new(extension.to_string_lossy().into_owned(), address.to_owned())), std::ptr::null_mut()) != 1 {
        return Err("Chromium could not start".into());
    }
    run_message_loop();
    // The process ends right after this. Nothing is taken apart, so nothing can go wrong with what was seen.
    let mut seen = seen(std::mem::take);
    let line = std::mem::take(&mut seen.line);
    std::mem::forget((loader, seen));
    Ok(line)
}
