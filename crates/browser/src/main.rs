#![windows_subsystem = "windows"]

// The state sent to the interface is one long json!, which needs more steps than the usual limit.
#![recursion_limit = "512"]

mod app;
mod bring;
mod downloads;
mod engine;
mod events;
mod extensions;
mod guard;
mod guesses;
mod jump;
mod lists;
mod pdf;
mod popup;
mod problems;
mod seal;
mod shortcuts;
mod store;
mod tab;
mod toast;
mod tools;
mod update;
mod window;

use app::{App, Data};
use browser_core::{profiles::{self, Profiles}, rename::adopt_old_data, say, words::{self, tr}};
use events::*;
use fetch::web;
use std::{cell::RefCell, hash::{DefaultHasher, Hash, Hasher}, path::{Path, PathBuf}, thread::sleep, time::Duration};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM},
    System::{
        DataExchange::{AddClipboardFormatListener, COPYDATASTRUCT},
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories},
        Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
    },
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        WindowsAndMessaging::*,
    },
};
use windows::core::{HSTRING, Result, w};

/// Marks a message from another copy of Dust that has an `Arrival` in it.
const ARRIVAL: usize = 0x4475_7374;
/// Every other timer has the number of a tab.
const NAP_TIMER: usize = usize::MAX;
const WARM_TIMER: usize = usize::MAX - 4;

pub(crate) fn warm_profiles_soon() {
    unsafe { SetTimer(Some(dispatcher()), WARM_TIMER, 1500, None); }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn main() {
    if let Err(message) = run() {
        window::tell(None, &message);
        std::process::exit(1);
    }
}

fn run() -> std::result::Result<(), String> {
    let began = problems::now();
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    words::set(window::ui_language());
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let (mut data_dir, mut person) = (None, None);
    let mut beside: Option<(i32, i32)> = None;
    let mut group = false;
    let (mut restarted, mut launch) = (false, Launch::Show);
    let mut begin = Begin::Shown;
    let (mut from, mut url) = (None, None);
    let mut bring = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data-dir" {
            data_dir = args.next().map(PathBuf::from);
        } else if arg == "--profile" {
            person = args.next().and_then(|a| a.into_string().ok());
        } else if arg == "--restart" {
            restarted = true;
        } else if arg == "--instead-of" {
            from = args.next().and_then(|a| a.to_str()?.parse::<isize>().ok());
        } else if arg == "--beside" {
            beside = args.next().and_then(|a| { let (x, y) = a.to_str()?.split_once(',')?; Some((x.parse().ok()?, y.parse().ok()?)) });
        } else if arg == "--open" {
            url = args.next().and_then(|a| a.into_string().ok());
        } else if arg == "--with-group" {
            group = true;
        } else if arg == "--bring" {
            // From the installer: names of browsers, with a line between them.
            bring = args.next().and_then(|a| a.into_string().ok()).unwrap_or_default().split('|').filter(|n| !n.is_empty()).map(str::to_owned).collect();
        } else if arg == "--version" {
            return say_version();
        } else if arg == "--self-check" {
            return self_check();
        } else if arg == "--tell-when-started" {
            args.next().map(PathBuf::from).into_iter().for_each(update::tell_when_started);
        } else if arg == "--tabs-back" {
            update::bring_tabs_back();
        } else if arg == "--ready" {
            begin = Begin::Ready;
        } else if arg == "--behind" {
            begin = Begin::Behind;
        } else if arg == "--private" {
            launch = Launch::Private;
        } else if arg == "--new-window" {
            launch = Launch::Window;
        } else if arg == "--new-tab" {
            launch = Launch::Tab;
        } else if let Some(link) = arg.to_str().filter(|a| a.starts_with("http://") || a.starts_with("https://")) {
            // From another program, as the browser of this computer.
            url = Some(link.to_owned());
        }
    }
    let data_dir = match data_dir {
        Some(dir) => dir,
        None => {
            let local = local.ok_or(tr("The folder for Dust's data couldn't be found."))?;
            adopt_old_data(&local.join("Browser"), &local.join("Dust")).map_err(|e| {
                failed("Your history and favorites are still in use by the old Browser. Close all of its windows, then open Dust again.", &e)
            })?;
            local.join("Dust")
        }
    };
    std::fs::create_dir_all(&data_dir).map_err(|e| say!("Dust's data folder couldn't be created: {0}", e))?;
    let data_dir = std::fs::canonicalize(&data_dir).unwrap_or(data_dir);
    // The engine does not accept the \\?\ form.
    let root = PathBuf::from(data_dir.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
    problems::watch(&root);
    window::look_at_graphics();
    let profiles = Profiles::load(&root).map_err(|e| failed("The list of profiles couldn't be read. Try again in a moment.", &e))?;
    // A profile that was deleted meanwhile gives way to the usual one.
    let guest = person.as_deref() == Some(profiles::GUEST);
    let person = person.filter(|p| guest || profiles.get(p).is_some()).unwrap_or(profiles.start.clone());
    let data_dir = if guest { profiles::guest_folder(&root) } else { profiles.folder(&root, &person).ok_or_else(|| tr("The profile couldn't be found."))? };
    std::fs::create_dir_all(&data_dir).map_err(|e| say!("The profile's folder couldn't be created: {0}", e))?;

    let name = instance_name(&data_dir);
    let Some(_only_copy) = claim(&name, if restarted { 100 } else { 1 }) else {
        match from {
            // It runs already, and everyone who wants to see it asks for that.
            _ if begin != Begin::Shown => {}
            Some(from) => {
                // The other one may just be starting.
                let arrival = Arrival { from, url, beside, group };
                (0..100).any(|_| { let heard = call(&data_dir, &arrival); if !heard { sleep(Duration::from_millis(50)) } heard });
            }
            None if url.is_some() => {
                call(&data_dir, &Arrival { from: 0, url, beside: None, group: false });
            }
            None => wake_existing(&name, launch),
        }
        return Ok(());
    };
    if guest {
        // A guest must never see what the one before did.
        profiles::forget_guest(&root, 50).and_then(|()| std::fs::create_dir_all(&data_dir))
            .map_err(|e| failed("The last guest profile is still closing. Try again in a moment.", &e))?;
    } else if !is_open(&profiles::guest_folder(&root)) {
        // What a guest left when Windows shut down, for example.
        let _ = profiles::forget_guest(&root, 1);
    }
    // Only when nothing else of Dust is open, and nobody waits for a page.
    let plain = launch == Launch::Show && !guest && !restarted && begin != Begin::Behind && from.is_none() && url.is_none();
    let alone = || profiles.list.iter().filter(|p| p.id != person).filter_map(|p| profiles.folder(&root, &p.id)).all(|f| !is_open(&f)) && !is_open(&profiles::guest_folder(&root));
    if plain && alone() && update::at_the_start(&root, (begin == Begin::Shown).then_some(person.as_str())) {
        return Ok(());
    }
    tools::prepare(&data_dir);
    let place = root.clone();
    let data = Data::open(&data_dir, root.clone(), person)
        .map_err(|e| failed("Your saved data couldn't be read, so Dust stopped to keep it safe. Try again in a moment.", &e))?;
    let ended = start(&name, data, begin, launch == Launch::Private, (from.is_some() || url.is_some()).then(|| Arrival { from: from.unwrap_or(0), url, beside, group }), bring, began).map_err(|e| {
        problems::note_start(&e);
        failed("Dust couldn't start. The part of Windows 11 that shows pages (WebView2) is missing.", &e)
    });
    if guest {
        loader::let_go();
        let _ = profiles::forget_guest(&root, 100);
    }
    if ended.is_ok() {
        update::at_the_end(&place);
    }
    ended
}

/// How much of Dust is seen when it starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Begin {
    Shown,
    /// A profile that is about to be wanted: its window is made, but waits behind the one that shows.
    Behind,
    /// Without a window, so that the first one opens at once.
    Ready,
}

/// Answers whoever asks from a command line, without opening anything.
fn say_version() -> std::result::Result<(), String> {
    use std::io::Write;
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
    let _ = writeln!(std::io::stdout(), "Dust {}", env!("CARGO_PKG_VERSION"));
    Ok(())
}

/// A new version proves that it can run on this computer, before it takes the place of the one that is there.
fn self_check() -> std::result::Result<(), String> {
    let folder = std::env::temp_dir().join(format!("dust-check-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let engine = loader::version(&folder);
    loader::let_go();
    let _ = std::fs::remove_dir_all(&folder);
    // Nobody is asked anything here: only the installer listens.
    if engine.is_none() {
        std::process::exit(3);
    }
    Ok(())
}

/// What went wrong, and below it what Windows says about it.
fn failed(text: &str, details: &dyn std::fmt::Display) -> String {
    format!("{}\n\n{}", tr(text), say!("Details: {0}", details))
}

/// The same for every copy of Dust that uses this folder.
fn instance_name(data_dir: &Path) -> HSTRING {
    HSTRING::from(format!("Dust-{:016x}", number_of(data_dir)))
}

fn number_of(folder: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    folder.to_string_lossy().to_lowercase().hash(&mut hasher);
    hasher.finish()
}

/// Where the copy of Dust that uses this folder gets its messages.
fn dispatcher_of(data_dir: &Path) -> Option<HWND> {
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, w!("BrowserDispatcher"), &instance_name(data_dir)).ok() }
}

/// Asks the profile in this folder to take the place of a window. Says whether it is there to do that.
fn call(data_dir: &Path, arrival: &Arrival) -> bool {
    let Some(other) = dispatcher_of(data_dir) else { return false };
    let Ok(text) = serde_json::to_vec(arrival) else { return false };
    let data = COPYDATASTRUCT { dwData: ARRIVAL, cbData: text.len() as u32, lpData: text.as_ptr() as *mut _ };
    let mut heard = 0;
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        SendMessageTimeoutW(other, WM_COPYDATA, WPARAM(0), LPARAM(&raw const data as isize), SMTO_ABORTIFHUNG, 2000, Some(&mut heard)).0 != 0 && heard == 1
    }
}

/// Asks the profile in this folder to close all of its windows and to end.
fn ask_to_leave(data_dir: &Path) {
    if let Some(other) = dispatcher_of(data_dir) {
        unsafe {
            let _ = PostMessageW(Some(other), WM_LEAVE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Closes a profile. Says whether it is closed now.
fn close_fully(data_dir: &Path) -> bool {
    if !is_open(data_dir) {
        return true;
    }
    ask_to_leave(data_dir);
    for _ in 0..50 {
        if !is_open(data_dir) {
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    false
}

/// Whether some copy of Dust is using this folder now.
fn is_open(data_dir: &Path) -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &instance_name(data_dir)).map(|h| CloseHandle(h)).is_ok() }
}

/// Only one copy may use a data folder at a time.
fn claim(name: &HSTRING, attempts: u32) -> Option<HANDLE> {
    for attempt in 0..attempts {
        if attempt > 0 {
            sleep(Duration::from_millis(100));
        }
        unsafe {
            let handle = CreateMutexW(None, false, name).ok()?;
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Some(handle);
            }
            let _ = CloseHandle(handle);
        }
    }
    None
}

fn wake_existing(name: &HSTRING, launch: Launch) {
    unsafe {
        if let Ok(other) = FindWindowExW(Some(HWND_MESSAGE), None, w!("BrowserDispatcher"), name) {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(other), WM_ACTIVATE_EXISTING, WPARAM(launch as usize), LPARAM(0));
        }
    }
}

fn start(name: &HSTRING, data: Data, begin: Begin, private: bool, arriving: Option<Arrival>, bring: Vec<String>, began: u64) -> webview2_com::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let instance = window::register_classes()?;
        tools::register_class(instance);
        let dispatcher = create_dispatcher(instance, name)?;
        set_dispatcher(dispatcher);
        if !window::in_background() {
            window::hear_of_low_memory();
        }
        SetTimer(Some(dispatcher), NAP_TIMER, if window::test_setting("BROWSER_TEST_SLEEP_MS").is_some() { 300 } else { 60_000 }, None);
        // Paint the native skeleton before starting WebView2. A cold/crash-recovery
        // engine can take seconds, and must not leave an empty unresponsive window.
        let opening = if begin == Begin::Shown && arriving.is_none() {
            Some(data.opening(private)?)
        } else { None };
        let mut app = match App::new(data, arriving, opening) {
            Ok(app) => app,
            Err(e) => { if let Some(hwnd)=opening { window::destroy(hwnd); } return Err(e) },
        };
        app.bring_later(bring);
        match begin {
            Begin::Shown => {
                app.began = Some(began);
                app.open_window(private)?;
            }
            Begin::Behind => app.open_behind()?,
            Begin::Ready => app.begin_waiting(),
        }
        app.fill_taskbar();
        APP.set(Some(app));
        // What an earlier Dust could not tell any more.
        problems::send(Duration::from_secs(if window::in_background() { 1 } else { 20 }));
        drain();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        APP.set(None);
    }
    Ok(())
}

fn create_dispatcher(instance: windows::Win32::Foundation::HINSTANCE, name: &HSTRING) -> Result<HWND> {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(dispatcher_proc),
            hInstance: instance,
            lpszClassName: w!("BrowserDispatcher"),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            Default::default(), w!("BrowserDispatcher"), name, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None,
            Some(instance), None,
        )?;
        if !window::in_background() {
            let _ = AddClipboardFormatListener(hwnd);
        }
        Ok(hwnd)
    }
}

/// Handles queued events in order. While a menu or question is open this does nothing; the outer call continues after it.
fn drain() {
    APP.with(|cell| {
        if let Ok(mut app) = cell.try_borrow_mut()
            && let Some(app) = app.as_mut()
        {
            while let Some(event) = next() {
                let mut name = String::new();
                match &event {
                    Event::Ui(_, command) => name = format!("Ui:{}", problems::name_of(command)),
                    Event::Popup(command) => name = format!("Popup:{}", problems::name_of(command)),
                    event => name += &problems::name_of(event),
                }
                problems::timed(|| name, || app.handle(event));
            }
        }
    });
}

unsafe extern "system" fn dispatcher_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_DRAIN => drain(),
        WM_ACTIVATE_EXISTING => post(Event::SecondLaunch(Launch::numbered(wparam.0))),
        WM_CLIPBOARDUPDATE => post(Event::Copied),
        WM_OTHERS_GONE => post(Event::OthersGone),
        WM_LEAVE => post(Event::Leave),
        WM_COPYDATA => {
            // Other programs can send this too, so nothing in it is taken for granted.
            let data = unsafe { (lparam.0 as *const COPYDATASTRUCT).as_ref() }.filter(|d| d.dwData == ARRIVAL && !d.lpData.is_null() && d.cbData < 100_000);
            let text = data.map(|d| unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) });
            let Some(arrival) = text.and_then(|t| serde_json::from_slice::<Arrival>(t).ok()) else { return LRESULT(0) };
            post(Event::Arrival(arrival));
            return LRESULT(1);
        }
        WM_TIMER if wparam.0 == NAP_TIMER => post(Event::Nap),
        WM_TIMER if wparam.0 == WARM_TIMER => {
            unsafe { let _ = KillTimer(Some(hwnd), WARM_TIMER); }
            post(Event::WarmProfiles);
        }
        WM_INPUT => {
            if window::is_press(lparam) {
                post(Event::Pressed);
            }
            // Windows wants to clean up after it.
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        }
        WM_TIMER if wparam.0 == MENU_TIMER => post(Event::MenuTick),
        WM_TIMER if wparam.0 == LOOK_TIMER => post(Event::Look),
        WM_TIMER if matches!(wparam.0, events::STIR_TIMER | events::CROWD_TIMER | events::PROGRAM_TIMER) => events::woken(wparam.0),
        WM_TIMER if wparam.0 == FOCUS_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), wparam.0);
            }
            post(Event::FocusTick);
        }
        WM_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), wparam.0);
            }
            post(Event::UpgradeTimeout(wparam.0));
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}
