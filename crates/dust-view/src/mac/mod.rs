//! Dust View on the Mac: Chromium through CEF. One window, in which Dust's own page fills everything and websites lie over it.
//!
//! All of this runs on the main thread, except what `own.rs` says about files. The engine may call back from inside any call,
//! so nothing here stays borrowed while the engine works.

mod app;
mod bridge;
#[cfg(feature = "experiment")]
mod experiment;
mod own;
mod page;
mod window;

pub use app::is_dark;
#[cfg(feature = "experiment")]
pub use experiment::run_experiment;
pub use window::*;

use crate::{PageEvent, PageId};
use cef::{args::Args, library_loader::LibraryLoader, *};
use std::{borrow::Cow, cell::{Cell, RefCell}, path::PathBuf, rc::Rc};

/// Which of Dust's own pages a view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    Window,
    Menu,
}

/// Dust's own pages. They are asked for on another thread, so this holds no state.
#[derive(Clone, Copy)]
pub struct OwnPages {
    /// Their address, with a slash at the end, and the host in it.
    pub origin: &'static str,
    pub host: &'static str,
    pub headers: &'static [(&'static str, &'static str)],
    /// The file at this path below the address, and its kind.
    #[allow(clippy::type_complexity)]
    pub find: fn(&str) -> Option<(Cow<'static, [u8]>, &'static str)>,
}

pub struct Start {
    /// Everything the engine keeps goes below this folder.
    pub data: PathBuf,
    pub pages: OwnPages,
    /// The colour of the window until its page is there, as 0xAARRGGBB.
    pub background: u32,
    /// Lets tests look inside. Zero in everything that people get.
    pub debugging_port: u16,
    /// Tests must not ask for the Mac's keychain.
    pub mock_keychain: bool,
}

/// The program around the views.
pub trait Host {
    /// One of Dust's own pages said something. Only they can.
    fn heard(&self, from: Own, message: &str);
    fn page(&self, page: PageId, event: PageEvent);
    /// Whether a page may go to this address.
    fn may_go(&self, page: PageId, url: &str, by_person: bool) -> bool;
    /// The window has another size.
    fn laid_out(&self);
    /// A line of the menu bar, or its key.
    fn command(&self, name: &str);
    /// The menu lost the keyboard.
    fn menu_left(&self);
    /// The Mac changed between light and dark.
    fn look_changed(&self);
}

thread_local! {
    static HOST: RefCell<Option<Rc<dyn Host>>> = const { RefCell::new(None) };
    /// How many browsers the engine still has. The program ends after the last one.
    static BROWSERS: Cell<usize> = const { Cell::new(0) };
}

fn host() -> Option<Rc<dyn Host>> {
    HOST.with(|h| h.borrow().clone())
}

fn born() {
    BROWSERS.set(BROWSERS.get() + 1);
}

fn died() {
    BROWSERS.set(BROWSERS.get().saturating_sub(1));
    if BROWSERS.get() == 0 {
        quit_message_loop();
    }
}

fn text(string: &CefStringUserfree) -> String {
    CefString::from(string).to_string()
}

wrap_task! {
    struct Later {
        work: Rc<RefCell<Option<Box<dyn FnOnce()>>>>,
    }

    impl Task {
        fn execute(&self) {
            let work = self.work.borrow_mut().take();
            if let Some(work) = work {
                work();
            }
        }
    }
}

/// Does this on the main thread, once the engine is out of the way.
pub fn later(work: impl FnOnce() + 'static) {
    post_task(ThreadId::UI, Some(&mut Later::new(Rc::new(RefCell::new(Some(Box::new(work)))))));
}

const KEYBOARD_RULE: &str = "MacActivateWidgetOnFocusRequest";

wrap_app! {
    struct Main {
        pages: OwnPages,
        background: u32,
        mock_keychain: bool,
    }

    impl App {
        fn on_before_command_line_processing(&self, _process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let Some(line) = command_line else { return };
            if self.mock_keychain {
                line.append_switch(Some(&"use-mock-keychain".into()));
            }
            // Each website lies in a window of its own over the main one, and both share what Chromium remembers about the keyboard.
            // With this, Chromium sees that a website got the keyboard while the main window has it not, and gives it back to that one.
            // Then nobody can type into a website. `window::focus` does what this was for.
            let name = "disable-features".into();
            let before = text(&line.switch_value(Some(&name)));
            let all = if before.is_empty() { KEYBOARD_RULE.to_owned() } else { format!("{before},{KEYBOARD_RULE}") };
            line.remove_switch(Some(&name));
            line.append_switch_with_value(Some(&name), Some(&all.as_str().into()));
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(Browsing::new(self.pages, self.background))
        }
    }
}

wrap_browser_process_handler! {
    struct Browsing {
        pages: OwnPages,
        background: u32,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            // Dust's own pages have a store of their own, in memory only. Websites never see what is served there.
            let mut ready = own::Ready::new(self.pages, self.background);
            if request_context_create_context(Some(&RequestContextSettings::default()), Some(&mut ready)).is_none() {
                quit_message_loop();
            }
        }

        fn on_already_running_app_relaunch(&self, _command_line: Option<&mut CommandLine>, _current_directory: Option<&CefString>) -> i32 {
            window::bring_forward();
            1
        }
    }
}

/// The engine's library, which has to stay loaded until everything of it is gone.
fn load_engine(helper: bool) -> Result<LibraryLoader, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let loader = LibraryLoader::new(&exe, helper);
    if !loader.load() {
        return Err("Chromium could not be loaded".into());
    }
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    Ok(loader)
}

/// Opens the window and runs until it is closed.
pub fn run(start: Start, host: Rc<dyn Host>) -> Result<(), String> {
    let _loader = load_engine(false)?;
    app::install();
    let args = Args::new();
    let engine = start.data.join("Engine");
    std::fs::create_dir_all(&engine).map_err(|e| format!("{}: {e}", engine.display()))?;
    // The engine compares paths as they really are. One that leads over a link would make it keep everything in memory only.
    let engine = engine.canonicalize().map_err(|e| format!("{}: {e}", engine.display()))?;
    let path = |path: PathBuf| CefString::from(path.to_string_lossy().as_ref());
    let settings = Settings {
        // Chromium's switches can turn protections off, so only a build for tests listens to them.
        command_line_args_disabled: i32::from(!cfg!(debug_assertions)),
        root_cache_path: path(engine.clone()),
        cache_path: path(engine.join("Default")),
        log_file: path(engine.join("chromium.log")),
        log_severity: LogSeverity::WARNING,
        remote_debugging_port: if cfg!(debug_assertions) { i32::from(start.debugging_port) } else { 0 },
        ..Default::default()
    };
    HOST.with(|h| *h.borrow_mut() = Some(host));
    let started = initialize(Some(args.as_main_args()), Some(&settings), Some(&mut Main::new(start.pages, start.background, start.mock_keychain)), std::ptr::null_mut());
    if started != 1 {
        return Err("Chromium could not start".into());
    }
    let _delegate = app::finish();
    run_message_loop();
    HOST.with(|h| h.borrow_mut().take());
    window::forget();
    shutdown();
    Ok(())
}

/// The whole of the helper programs, in which Chromium runs pages and draws them.
pub fn run_helper() -> Result<(), String> {
    let args = Args::new();
    // Before anything else, so that nothing runs outside of it.
    let mut sandbox = cef::sandbox::Sandbox::new();
    sandbox.initialize(args.as_main_args());
    let _loader = load_engine(true)?;
    let code = execute_process(Some(args.as_main_args()), Some(&mut bridge::Helper::new()), std::ptr::null_mut());
    if code < 0 { Err("this program is only started by Dust".into()) } else { Ok(()) }
}
