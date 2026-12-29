#![windows_subsystem = "windows"]
//! Installs Dust and takes it away again, in a window of its own.

mod newest;
mod pack;
mod renew;
mod runtime;
mod window;
mod work;

use browser_core::{say, words::{self, Language, tr}};
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

#[derive(Clone, Default)]
pub struct Wish {
    pub remove: bool,
    pub quiet: bool,
    /// The person's own things go too. Only for a quiet run; the window asks.
    pub data_too: bool,
    /// Already running from a copy, so that the program's own file can go.
    away: bool,
    pub trial: Option<PathBuf>,
    /// The folder in which Dust gets its own, for a quiet run.
    to: Option<PathBuf>,
    /// Exactly the folder that was chosen in the window of an older installer, and whether Dust goes on the desktop.
    at: Option<PathBuf>,
    desktop: Option<bool>,
    /// Takes the place of the version that runs, and keeps that one.
    update: bool,
    /// Lets the version from before the last update come back.
    back: bool,
    /// Waits for Dust to close by itself, and does nothing if it stays open.
    when_closed: bool,
    /// The profile that opens again afterwards.
    reopen: Option<String>,
    /// Opens as if the person had opened it, not with the tabs of a moment ago.
    as_usual: bool,
    data_dir: Option<PathBuf>,
    /// Where Dust reads how it went.
    report: Option<PathBuf>,
    /// Where the Dust is that this uninstaller belongs to.
    from: Option<PathBuf>,
}

fn main() {
    let name = window::language();
    words::set(Language::named(&name).unwrap_or_default());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mut wish = Wish::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_string_lossy().to_ascii_lowercase().as_str() {
            "--remove" => wish.remove = true,
            "--quiet" | "/s" | "/silent" | "/verysilent" => wish.quiet = true,
            "--data-too" => wish.data_too = true,
            "--away" => wish.away = true,
            "--update" => (wish.update, wish.quiet) = (true, true),
            "--back" => (wish.back, wish.quiet) = (true, true),
            "--when-closed" => wish.when_closed = true,
            "--reopen" => wish.reopen = args.next().and_then(|a| a.into_string().ok()),
            "--as-usual" => wish.as_usual = true,
            "--data-dir" => wish.data_dir = args.next().map(PathBuf::from),
            "--report" => wish.report = args.next().map(PathBuf::from),
            "--trial" => wish.trial = args.next().map(PathBuf::from),
            "--to" => wish.to = args.next().map(PathBuf::from),
            "--at" => wish.at = args.next().map(PathBuf::from).filter(|a| a.is_absolute()),
            "--desktop" => wish.desktop = Some(true),
            "--no-desktop" => wish.desktop = Some(false),
            "--from" => wish.from = args.next().map(PathBuf::from),
            "--pack" => {
                let (Some(program), Some(to)) = (args.next(), args.next()) else { std::process::exit(2) };
                let uninstaller = args.next().map(PathBuf::from);
                if let Err(e) = pack::make(Path::new(&program), Path::new(&to), uninstaller.as_deref()) {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
                return;
            }
            _ => {}
        }
    }
    tidy_copies();
    if let Err(message) = run(wish.clone()) {
        if wish.quiet {
            eprintln!("{message}");
        } else {
            window::tell(&message);
        }
        std::process::exit(1);
    }
}

fn run(wish: Wish) -> Result<(), String> {
    let beside = std::env::current_exe().ok().filter(|e| e.file_name().is_some_and(|n| n.eq_ignore_ascii_case("uninstall.exe"))).and_then(|e| Some(e.parent()?.to_path_buf()));
    let own = wish.from.clone().or(beside);
    let mut place = work::Place::find(wish.trial.as_deref(), own.as_deref())?;
    if wish.update || wish.back {
        return renew::run(&wish, &place);
    }
    if wish.remove && !wish.away && std::env::current_exe().is_ok_and(|exe| exe.starts_with(&place.app)) {
        return move_away(&wish, &place.app);
    }
    if !wish.remove && !pack::is_full() {
        // The uninstaller, opened by hand.
        return if place.exe().exists() { run(Wish { remove: true, ..wish }) } else { Err(tr("This installer is damaged. Download it again.")) };
    }
    if !wish.quiet {
        return window::open(wish, place);
    }
    if let Some(to) = wish.to.as_ref().filter(|_| !wish.remove) {
        place = place.moved(to)?;
    }
    if let Some(at) = wish.at.clone().filter(|_| !wish.remove) {
        place = place.at(at);
    }
    if !place.close_running() {
        return Err(tr("A part of Dust is still in use. Close all of its windows, then try again."));
    }
    if wish.remove { work::remove(&place, wish.data_too, |_| {}) } else { work::install(&place, wish.desktop.unwrap_or(place.on_desktop()), |_| {}) }
}

/// The copy below cannot delete itself, so the next one does. One that still runs stays.
fn tidy_copies() {
    for file in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        // What the window of an installer left when its engine was too slow to go. One from the last hour may still be open.
        let old = || file.metadata().and_then(|m| m.created()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age.as_secs() > 3600));
        if name.strip_prefix("dust-setup-").is_some_and(|n| n.parse::<u32>().is_ok()) && old() {
            let _ = std::fs::remove_dir_all(file.path());
        }
        if name.starts_with("dust-newer-") && old() {
            let _ = std::fs::remove_file(file.path());
        }
        if name.strip_prefix("dust-remove-").and_then(|n| n.strip_suffix(".exe")).is_some_and(|n| n.parse::<u32>().is_ok()) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// Nobody can delete a program that is running, so a copy of this one does the work.
fn move_away(wish: &Wish, app: &Path) -> Result<(), String> {
    let copy = std::env::temp_dir().join(format!("dust-remove-{}.exe", std::process::id()));
    let start = || -> std::io::Result<()> {
        std::fs::copy(std::env::current_exe()?, &copy)?;
        let mut program = std::process::Command::new(&copy);
        program.args(["--remove", "--away", "--from"]).arg(app).current_dir(std::env::temp_dir());
        if wish.quiet {
            program.arg("--quiet");
        }
        if wish.data_too {
            program.arg("--data-too");
        }
        if let Some(dir) = &wish.trial {
            program.arg("--trial").arg(dir);
        }
        program.spawn().map(drop)
    };
    start().map_err(|e| format!("{} {}", tr("The uninstaller couldn't start."), say!("Details: {0}", e)))
}
