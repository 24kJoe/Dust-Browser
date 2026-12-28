//! Brings an installed Dust up to date, or back to the version before. The program that runs stays whole until the new one has shown that it works here.

use crate::{Wish, pack, work::{self, Place, patiently}};
use browser_core::words::tr;
use std::{fs, path::{Path, PathBuf}, process::{Child, Command, Stdio}, thread::sleep, time::{Duration, Instant}};

/// How long a new version may take until its window is there.
const PATIENCE: Duration = Duration::from_secs(45);

pub fn run(wish: &Wish, place: &Place) -> Result<(), String> {
    if !place.exe().exists() || wish.update && !pack::is_full() {
        return Err(tr("This installer is damaged. Download it again."));
    }
    let version = if wish.back { place.version().unwrap_or_default() } else { env!("CARGO_PKG_VERSION").to_owned() };
    let done = if wish.back { back(wish, place) } else { forward(wish, place) };
    // Dust stayed open, so nothing happened and there is nothing to tell. The next time it closes, this comes again.
    if matches!(done, Ok(false)) {
        return Ok(());
    }
    if let Some(report) = &wish.report {
        let about = serde_json::json!({ "ok": done.is_ok(), "back": wish.back, "version": version, "why": done.as_ref().err() });
        let _ = fs::write(report, about.to_string());
    }
    // It is open again already when all went well and somebody wanted that.
    if done.is_err() && wish.reopen.is_some() && !place.is_running() {
        let _ = open(wish, &place.exe(), None);
    }
    done.map(drop)
}

/// Says whether anything was changed.
fn forward(wish: &Wish, place: &Place) -> Result<bool, String> {
    let (_, program) = pack::open().map_err(|e| e.to_string())?;
    let trial = place.app.join(format!("dust-check-{}.exe", std::process::id()));
    fs::write(&trial, &program).map_err(|e| e.to_string())?;
    let works = works(&trial);
    let _ = patiently(|| fs::remove_file(&trial));
    if !works {
        return Err("the new version does not start on this computer".into());
    }
    if !is_free(wish, place) {
        return if wish.when_closed { Ok(false) } else { Err(tr("A part of Dust is still in use. Close all of its windows, then try again.")) };
    }
    work::put(place, place.on_desktop(), true, |_| {})?;
    if wish.reopen.is_none() || opens(wish, place) {
        return Ok(true);
    }
    undo(place)?;
    Err("the new version did not open its window".into())
}

fn back(wish: &Wish, place: &Place) -> Result<bool, String> {
    if !place.app.join("dust-before.exe").exists() {
        return Err("there is no earlier version".into());
    }
    if !is_free(wish, place) {
        return Err(tr("A part of Dust is still in use. Close all of its windows, then try again."));
    }
    undo(place)?;
    if wish.reopen.is_some() {
        let _ = open(wish, &place.exe(), None);
    }
    Ok(true)
}

fn is_free(wish: &Wish, place: &Place) -> bool {
    if !wish.when_closed {
        return place.close_running();
    }
    // The engine lets go of its files a little after the last window. Another profile may be open for hours.
    (0..100).any(|_| { let free = !place.is_running(); if !free { sleep(Duration::from_millis(100)) } free })
}

/// Puts the kept program back in its place.
fn undo(place: &Place) -> Result<(), String> {
    let (exe, kept, aside) = (place.exe(), place.app.join("dust-before.exe"), place.app.join("dust.old"));
    let _ = fs::remove_file(&aside);
    patiently(|| fs::rename(&exe, &aside)).map_err(|e| e.to_string())?;
    if let Err(e) = patiently(|| fs::rename(&kept, &exe)) {
        let _ = fs::rename(&aside, &exe);
        return Err(e.to_string());
    }
    let note = place.app.join("dust-before.txt");
    let _ = place.note_version(fs::read_to_string(&note).unwrap_or_default().trim());
    let _ = fs::remove_file(note);
    let _ = patiently(|| fs::remove_file(&aside));
    Ok(())
}

/// Asks the program whether it can run here. It opens nothing for that.
fn works(program: &Path) -> bool {
    let Ok(mut child) = patiently(|| Command::new(program).arg("--self-check").current_dir(std::env::temp_dir()).spawn()) else { return false };
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    stop(&mut child);
    false
}

/// Only what was started here.
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn open(wish: &Wish, exe: &Path, tell: Option<&PathBuf>) -> std::io::Result<Child> {
    let mut program = Command::new(exe);
    // It lives longer than whoever started this, so it must not hold on to anything of theirs.
    program.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir(std::env::temp_dir()).arg("--restart");
    if !wish.as_usual {
        program.arg("--tabs-back");
    }
    if let Some(person) = &wish.reopen {
        program.arg("--profile").arg(person);
    }
    if let Some(dir) = &wish.data_dir {
        program.arg("--data-dir").arg(dir);
    }
    if let Some(tell) = tell {
        program.arg("--tell-when-started").arg(tell);
    }
    program.spawn()
}

/// Opens the new version, and waits until its window says that it is there.
fn opens(wish: &Wish, place: &Place) -> bool {
    let sign = std::env::temp_dir().join(format!("dust-started-{}", std::process::id()));
    let _ = fs::remove_file(&sign);
    let Ok(mut child) = open(wish, &place.exe(), Some(&sign)) else { return false };
    let end = Instant::now() + PATIENCE;
    while Instant::now() < end {
        if sign.exists() {
            let _ = fs::remove_file(&sign);
            return true;
        }
        if matches!(child.try_wait(), Ok(Some(_))) {
            return false;
        }
        sleep(Duration::from_millis(100));
    }
    stop(&mut child);
    false
}
