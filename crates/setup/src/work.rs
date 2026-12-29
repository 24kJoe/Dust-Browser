//! What installing and removing really do. Everything is for this person only, so Windows never asks for an administrator.

use crate::pack;
use browser_core::{say, update::Version, words::tr};
use std::{fs, io, os::windows::fs::{MetadataExt, OpenOptionsExt}, path::{Path, PathBuf}, thread::sleep, time::Duration};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ, STGM_READWRITE},
            Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW},
            Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
        UI::{
            Shell::{FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderPath, ShellLink},
            WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
        },
    },
    core::{GUID, HSTRING, Interface, PWSTR, w},
};

const ICON: &[u8] = include_bytes!("../../browser/assets/dust.ico");
/// Windows remembers a shortcut's picture by its file name, so a new logo needs a new name.
const ICON_NAME: &str = "dust-ring.ico";
/// The names of the logos before. Shortcuts that a person pinned somewhere still point to them.
const ICONS_BEFORE: [&str; 2] = ["dust-planet.ico", "dust-waves.ico"];
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// All that an installer ever puts into the folder.
const OWN_FILES: [&str; 11] = ["dust-before.exe", "dust-before.txt", "dust.exe", "dust.new", "dust.old", ICON_NAME, ICONS_BEFORE[0], ICONS_BEFORE[1], "uninstall.exe", "unins000.exe", "unins000.dat"];
/// Dust itself, twice while it is being replaced.
const ROOM: u64 = 60_000_000;
/// What an earlier installer of Dust called itself.
const EARLIER: &str = "{6B0C6F0E-3B1B-4C39-9B0D-5C7E1C7B9A42}_is1";

/// Where everything goes.
pub struct Place {
    pub app: PathBuf,
    /// Where it is now, when that is somewhere else, and every other copy that was found.
    before: Vec<PathBuf>,
    menu: PathBuf,
    desktop: PathBuf,
    data: PathBuf,
    /// The key for this program in the registry, below the one with all programs.
    keys: String,
    /// Where Windows looks for what programs can do.
    software: String,
    old: Option<PathBuf>,
}

fn known(id: &GUID) -> Result<PathBuf, String> {
    unsafe {
        let found = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(|e| say!("Details: {0}", e))?;
        let path = found.to_string().unwrap_or_default();
        CoTaskMemFree(Some(found.0.cast()));
        Ok(path.into())
    }
}

impl Place {
    /// `trial` puts all of it into one folder instead, and leaves the real Dust alone.
    pub fn find(trial: Option<&Path>, own: Option<&Path>) -> Result<Self, String> {
        let mut place = Self::usual(trial)?;
        // An uninstaller belongs to the Dust beside it. An installer looks where the last one put it.
        if let Some(app) = own {
            if app.is_absolute() && app.join("dust.exe").exists() {
                place.app = app.to_path_buf();
            }
            return Ok(place);
        }
        let mut found = place.copies(trial).into_iter();
        if let Some(app) = found.next() {
            place.app = app;
        }
        place.before = found.collect();
        Ok(place)
    }

    /// Every Dust that an installer put on this computer, the one Windows knows first. Windows may have forgotten some, or never have heard of them.
    fn copies(&self, trial: Option<&Path>) -> Vec<PathBuf> {
        let listed = ["Dust", EARLIER].into_iter().filter_map(|n| read(&format!(r"{}\{n}", self.keys), "InstallLocation")).map(PathBuf::from);
        let linked = [&self.menu, &self.desktop].into_iter().flat_map(fs::read_dir).flatten().flatten().map(|f| f.path())
            .filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) && f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Dust")))
            .filter_map(|f| target(&f)).filter(|t| t.file_name().is_some_and(|n| n.eq_ignore_ascii_case("dust.exe"))).filter_map(|t| t.parent().map(Path::to_path_buf));
        let roots = trial.map_or_else(drives, |t| vec![t.join("drive")]);
        let usual = roots.iter().flat_map(|r| ["", "Program Files", "Program Files (x86)", "Programs", "Apps"].map(|f| r.join(f).join("Dust")));
        let mut found: Vec<PathBuf> = Vec::new();
        for folder in listed.chain([self.app.clone()]).chain(linked).chain(usual) {
            // The picture or the uninstaller beside it says that an installer made this folder, and not a person.
            let ours = folder.is_absolute() && folder.join("dust.exe").exists() && [ICON_NAME, ICONS_BEFORE[0], ICONS_BEFORE[1], "uninstall.exe", "unins000.exe"].iter().any(|n| folder.join(n).exists());
            if ours && !found.iter().any(|f| same_place(f, &folder)) {
                found.push(folder);
            }
        }
        found
    }

    /// The copies that go once this one is in place.
    pub fn others(&self) -> &[PathBuf] {
        &self.before
    }

    /// Where it goes when nobody chose anything.
    fn usual(trial: Option<&Path>) -> Result<Self, String> {
        Ok(match trial {
            Some(dir) => Self { app: dir.join("Programs").join("Dust"), before: Vec::new(), menu: dir.join("menu"), desktop: dir.join("desktop"), data: dir.join("Dust"), keys: r"Software\DustTrial".into(), software: r"Software\DustTrial\Software".into(), old: None },
            None => {
                let local = known(&FOLDERID_LocalAppData)?;
                let programs = local.join("Programs");
                Self { app: programs.join("Dust"), before: Vec::new(), menu: known(&FOLDERID_Programs)?, desktop: known(&FOLDERID_Desktop)?, data: local.join("Dust"), keys: UNINSTALL.into(), software: "Software".into(), old: Some(programs.join("Browser")) }
            }
        })
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn exe(&self) -> PathBuf {
        self.app.join("dust.exe")
    }

    /// The same, in a folder of its own inside `folder`. Says why when that cannot be.
    pub fn moved(&self, folder: &Path) -> Result<Self, String> {
        let usual = folder.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Dust"));
        let app = if usual { folder.to_path_buf() } else { folder.join("Dust") };
        let inside = |a: &Path, b: &Path| Path::new(&a.to_string_lossy().to_lowercase()).starts_with(b.to_string_lossy().to_lowercase());
        if !app.is_absolute() || inside(&app, &self.data) || inside(&self.data, &app) {
            return Err(tr("Dust keeps your data there, so the program needs another place."));
        }
        if std::env::var_os("SystemRoot").is_some_and(|w| inside(&app, Path::new(&w))) {
            return Err(tr("Windows keeps this folder for administrators. Choose another one."));
        }
        // Trying is the only sure way to know. The nearest folder that is there already has to take a file.
        let there = app.ancestors().find(|a| a.is_dir()).ok_or_else(|| tr("This folder can't be opened."))?;
        let trial = there.join(format!("dust-{}.tmp", std::process::id()));
        fs::OpenOptions::new().write(true).create_new(true).open(&trial).map_err(|_| tr("Windows keeps this folder for administrators. Choose another one."))?;
        let _ = fs::remove_file(&trial);
        if room(there).is_some_and(|(free, _)| free < ROOM) {
            return Err(tr("There is not enough space here."));
        }
        Ok(self.at(app))
    }

    /// Exactly this folder, which was looked at already.
    pub fn at(&self, app: PathBuf) -> Self {
        let before = [&self.app].into_iter().chain(&self.before).filter(|f| f.join("dust.exe").exists() && !same_place(f, &app)).cloned().collect();
        Self { app, before, menu: self.menu.clone(), desktop: self.desktop.clone(), data: self.data.clone(), keys: self.keys.clone(), software: self.software.clone(), old: self.old.clone() }
    }

    pub fn note_version(&self, version: &str) -> io::Result<()> {
        write_text(&format!(r"{}\Dust", self.keys), "DisplayVersion", version)
    }

    fn programs(&self) -> impl Iterator<Item = PathBuf> {
        [&self.app].into_iter().chain(&self.before).map(|b| b.join("dust.exe"))
    }

    fn uninstaller(&self) -> PathBuf {
        self.app.join("uninstall.exe")
    }

    /// The version that is here already.
    pub fn version(&self) -> Option<String> {
        self.programs().any(|p| p.exists()).then(|| read(&format!(r"{}\Dust", self.keys), "DisplayVersion").or_else(|| read(&format!(r"{}\{EARLIER}", self.keys), "DisplayVersion")).unwrap_or_default())
    }

    /// Whether the Dust that is here is newer than this version.
    pub fn is_ahead(&self, version: &str) -> bool {
        self.version().and_then(|v| Version::read(&v)).is_some_and(|here| Version::read(version).is_some_and(|v| here > v))
    }

    pub fn on_desktop(&self) -> bool {
        self.desktop.join("Dust.lnk").exists()
    }

    /// Windows lets nobody write to a program while it runs.
    pub fn is_running(&self) -> bool {
        self.programs().any(|exe| exe.exists() && fs::OpenOptions::new().write(true).share_mode(0).open(exe).is_err_and(|e| e.raw_os_error() == Some(32)))
    }

    /// Asks all windows of Dust to close, the way a person would, so that it can put its tabs away.
    pub fn close_running(&self) -> bool {
        for turn in 0..150 {
            if !self.is_running() {
                return true;
            }
            if turn % 25 == 0 {
                self.programs().flat_map(|p| windows_of(&p)).for_each(|w| unsafe {
                    let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
                });
            }
            sleep(Duration::from_millis(100));
        }
        false
    }
}

fn same_place(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    plain(a) == plain(b)
}

pub fn windows_of(exe: &Path) -> Vec<HWND> {
    let (mut found, mut last) = (Vec::new(), None);
    while let Ok(next) = unsafe { FindWindowExW(None, last, w!("BrowserWindow"), None) } {
        if program_of(next).is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(exe)) {
            found.push(next);
        }
        last = Some(next);
    }
    found
}

fn program_of(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let (mut process, mut name, mut size) = (0, [0u16; 1024], 1024);
        GetWindowThreadProcessId(hwnd, Some(&mut process));
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut size);
        let _ = CloseHandle(handle);
        read.ok()?;
        Some(String::from_utf16_lossy(&name[..size as usize]).into())
    }
}

// The registry

fn read(key: &str, name: &str) -> Option<String> {
    let (mut text, mut size) = ([0u16; 512], 1024);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)).ok().ok()? };
    Some(String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
}

fn write(key: &str, name: &str, kind: REG_VALUE_TYPE, bytes: &[u8]) -> io::Result<()> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), kind.0, Some(bytes.as_ptr().cast()), bytes.len() as u32).ok().map_err(io::Error::other) }
}

fn write_text(key: &str, name: &str, text: &str) -> io::Result<()> {
    write(key, name, REG_SZ, &text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>())
}

fn forget(key: &str) {
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key));
    }
}

// Shortcuts

fn link(at: &Path, exe: &Path, icon: &Path) -> io::Result<()> {
    if let Some(folder) = at.parent() {
        fs::create_dir_all(folder)?;
    }
    let make = || -> windows::core::Result<()> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0)?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(at.as_os_str()), true)
        }
    };
    make().map_err(io::Error::other)
}

fn target(at: &Path) -> Option<PathBuf> {
    let find = || -> windows::core::Result<String> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.cast::<IPersistFile>()?.Load(&HSTRING::from(at.as_os_str()), STGM_READ)?;
            let mut path = [0u16; 1024];
            link.GetPath(&mut path, std::ptr::null_mut(), 0)?;
            Ok(String::from_utf16_lossy(&path[..path.iter().position(|c| *c == 0).unwrap_or(0)]))
        }
    };
    find().ok().filter(|p| !p.is_empty()).map(PathBuf::from)
}

fn leads_to(at: &Path, exe: &Path) -> bool {
    target(at).is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(exe))
}

/// Lets the shortcuts that led to the earlier place lead to this one, with everything else in them as it is.
fn lead_on(folder: &Path, from: &Path, to: &Path, icon: &Path) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) && leads_to(f, from)) {
        let change = || -> windows::core::Result<()> {
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let store = link.cast::<IPersistFile>()?;
                store.Load(&HSTRING::from(file.as_os_str()), STGM_READWRITE)?;
                link.SetPath(&HSTRING::from(to.as_os_str()))?;
                link.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0)?;
                store.Save(&HSTRING::from(file.as_os_str()), true)
            }
        };
        let _ = change();
    }
}

/// How many bytes are free on this drive, and how many there are.
pub fn room(folder: &Path) -> Option<(u64, u64)> {
    let (mut free, mut all) = (0, 0);
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder.as_os_str()), Some(&mut free), Some(&mut all), None).ok()? };
    Some((free, all))
}

/// The drives that stay in the computer.
pub fn drives() -> Vec<PathBuf> {
    let there = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| there >> i & 1 == 1).map(|i| PathBuf::from(format!("{}:\\", (b'A' + i) as char)))
        .filter(|d| unsafe { GetDriveTypeW(&HSTRING::from(d.as_os_str())) } == 3 && room(d).is_some()).collect()
}

/// The folders in a folder that a person would expect to see.
pub fn folders(folder: &Path) -> Option<Vec<String>> {
    const HIDDEN_OR_SYSTEM: u32 = 2 | 4;
    let mut names: Vec<String> = fs::read_dir(folder).ok()?.flatten().filter(|f| f.metadata().is_ok_and(|m| m.is_dir() && m.file_attributes() & HIDDEN_OR_SYSTEM == 0))
        .map(|f| f.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with(['.', '$'])).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.truncate(400);
    Some(names)
}

/// Also those that Dust made for its profiles, but nobody else's.
fn remove_links(folder: &Path, exe: &Path) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()) {
        let ours = file.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Dust")) && file.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if ours && leads_to(&file, exe) {
            let _ = fs::remove_file(&file);
        }
    }
}

fn icons_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

fn wrong(e: io::Error) -> String {
    format!("{} {}", tr("Dust couldn't be installed, and nothing was changed."), say!("Details: {0}", e))
}

/// A virus scanner may hold a new file for a moment.
pub fn patiently<T>(mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..20 {
        match act() {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32)) => sleep(Duration::from_millis(150)),
            done => return done,
        }
    }
    act()
}

/// Tells Windows that this program can open links, so that it is offered as the usual browser. Only the person can choose it.
fn offer_as_browser(place: &Place, exe: &Path, icon: &Path) -> io::Result<()> {
    let (class, client) = (format!(r"{}\Classes\DustURL", place.software), format!(r"{}\Clients\StartMenuInternet\Dust", place.software));
    let (picture, open) = (format!("{},0", icon.display()), format!("\"{}\" --open \"%1\"", exe.display()));
    let can = format!(r"{client}\Capabilities");
    for (key, name, text) in [
        (class.clone(), "", "Dust"), (class.clone(), "URL Protocol", ""), (format!(r"{class}\DefaultIcon"), "", &picture), (format!(r"{class}\shell\open\command"), "", &open),
        (client.clone(), "", "Dust"), (format!(r"{client}\DefaultIcon"), "", &picture), (format!(r"{client}\shell\open\command"), "", &format!("\"{}\"", exe.display())),
        (can.clone(), "ApplicationName", "Dust"), (can.clone(), "ApplicationDescription", "Dust"), (can.clone(), "ApplicationIcon", &picture),
        (format!(r"{can}\StartMenu"), "StartMenuInternet", "Dust"), (format!(r"{can}\URLAssociations"), "http", "DustURL"), (format!(r"{can}\URLAssociations"), "https", "DustURL"),
        (format!(r"{}\RegisteredApplications", place.software), "Dust", &can)] {
        write_text(&key, name, text)?;
    }
    Ok(())
}

fn offer_no_more(place: &Place) {
    forget(&format!(r"{}\Classes\DustURL", place.software));
    // The name under which Dust shows notifications.
    forget(&format!(r"{}\Classes\AppUserModelId\DustBrowser", place.software));
    forget(&format!(r"{}\Clients\StartMenuInternet\Dust", place.software));
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{}\RegisteredApplications", place.software)), w!("Dust"));
        // It may have been told to start with Windows.
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{}\Microsoft\Windows\CurrentVersion\Run", place.software)), w!("Dust"));
    }
}

/// Puts Dust on the computer, or a newer one in place of an older one. `told` hears how far it is, up to 1.
pub fn install(place: &Place, on_desktop: bool, told: impl Fn(f64)) -> Result<(), String> {
    put(place, on_desktop, false, told)
}

/// With `keep` the program that was there stays beside the new one as "dust-before.exe".
pub fn put(place: &Place, on_desktop: bool, keep: bool, told: impl Fn(f64)) -> Result<(), String> {
    told(0.05);
    let (own, program) = pack::open().map_err(|e| e.to_string())?;
    told(0.45);
    let (exe, new, before) = (place.exe(), place.app.join("dust.new"), place.app.join("dust.old"));
    fs::create_dir_all(&place.app).map_err(wrong)?;
    let _ = fs::remove_file(&before);
    // Whole before it takes its place, so there is never half a program.
    fs::write(&new, &program).map_err(|e| { let _ = fs::remove_file(&new); wrong(e) })?;
    told(0.65);
    let had = exe.exists();
    if had {
        patiently(|| fs::rename(&exe, &before)).map_err(|e| { let _ = fs::remove_file(&new); wrong(e) })?;
    }
    if let Err(e) = patiently(|| fs::rename(&new, &exe)) {
        if had {
            let _ = fs::rename(&before, &exe);
        }
        return Err(wrong(e));
    }
    let kept = [place.app.join("dust-before.exe"), place.app.join("dust-before.txt")];
    if keep && had {
        let _ = fs::write(&kept[1], place.version().unwrap_or_default());
        let _ = fs::rename(&before, &kept[0]);
    } else {
        // It belonged to a version that is not here any more.
        kept.iter().for_each(|f| drop(fs::remove_file(f)));
        let _ = fs::remove_file(&before);
    }
    let (icon, uninstaller) = (place.app.join(ICON_NAME), place.uninstaller());
    let rest = || -> io::Result<()> {
        fs::write(&icon, ICON)?;
        // What is pinned to the taskbar would lose its picture without this file, so it gets the new one.
        for earlier in ICONS_BEFORE.map(|name| place.app.join(name)).iter().filter(|f| f.exists()) {
            fs::write(earlier, ICON)?;
        }
        patiently(|| fs::write(&uninstaller, &own))?;
        told(0.8);
        for before in &place.before {
            [&place.menu, &place.desktop].into_iter().for_each(|folder| lead_on(folder, &before.join("dust.exe"), &exe, &icon));
        }
        link(&place.menu.join("Dust.lnk"), &exe, &icon)?;
        let desktop = place.desktop.join("Dust.lnk");
        if on_desktop {
            link(&desktop, &exe, &icon)?;
        } else if leads_to(&desktop, &exe) {
            fs::remove_file(&desktop)?;
        }
        let key = format!(r"{}\Dust", place.keys);
        for (name, text) in [("DisplayName", "Dust".to_owned()), ("DisplayVersion", env!("CARGO_PKG_VERSION").into()), ("Publisher", "Dust".into()), ("DisplayIcon", icon.display().to_string()), ("InstallLocation", place.app.display().to_string()),
            ("UninstallString", format!("\"{}\" --remove", uninstaller.display())), ("QuietUninstallString", format!("\"{}\" --remove --quiet", uninstaller.display()))] {
            write_text(&key, name, &text)?;
        }
        for (name, number) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", ((program.len() + own.len() + ICON.len()) / 1024) as u32)] {
            write(&key, name, REG_DWORD, &number.to_le_bytes())?;
        }
        offer_as_browser(place, &exe, &icon)
    };
    rest().map_err(|e| format!("{} {}", tr("Dust is installed, but not everything around it could be set up."), say!("Details: {0}", e)))?;
    for before in &place.before {
        // Nothing of an earlier copy stays. The person's data is somewhere else, and other files in the folder are not touched. A file that is still held goes with the next installation.
        for name in OWN_FILES {
            let file = before.join(name);
            if file.exists() {
                let _ = patiently(|| fs::remove_file(&file));
            }
        }
        let _ = fs::remove_dir(before);
    }
    // What earlier installers left, now that this one has taken over.
    forget(&format!(r"{}\{EARLIER}", place.keys));
    for name in ["unins000.exe", "unins000.dat"] {
        let _ = fs::remove_file(place.app.join(name));
    }
    if let Some(old) = &place.old {
        // Dust was first called "Browser". Only the files that version installed are removed.
        for file in [old.join("browser.exe"), old.join("unins000.exe"), old.join("unins000.dat"), place.menu.join("Browser.lnk"), place.desktop.join("Browser.lnk")] {
            let known = file.extension().is_none_or(|e| e != "lnk") || leads_to(&file, &old.join("browser.exe"));
            if known {
                let _ = fs::remove_file(file);
            }
        }
        let _ = fs::remove_dir(old);
    }
    icons_changed();
    told(1.0);
    Ok(())
}

/// Takes Dust off the computer. What the person has in it stays, unless they say otherwise.
pub fn remove(place: &Place, data_too: bool, told: impl Fn(f64)) -> Result<(), String> {
    told(0.1);
    let exe = place.exe();
    remove_links(&place.menu, &exe);
    remove_links(&place.desktop, &exe);
    told(0.3);
    // Only what the installer put there. Anything else in the folder is somebody's.
    for name in OWN_FILES {
        let file = place.app.join(name);
        if file.exists() {
            patiently(|| fs::remove_file(&file)).map_err(|e| format!("{} {}", tr("A part of Dust is still in use. Close all of its windows, then try again."), say!("Details: {0}", e)))?;
        }
    }
    let _ = fs::remove_dir(&place.app);
    told(0.6);
    if data_too && place.data.exists() {
        // The engine lets go of its files a little after its last window.
        patiently(|| fs::remove_dir_all(&place.data)).map_err(|e| format!("{} {}", tr("Dust is gone, but a part of your data couldn't be deleted."), say!("Details: {0}", e)))?;
    }
    for name in ["Dust", EARLIER] {
        forget(&format!(r"{}\{name}", place.keys));
    }
    offer_no_more(place);
    icons_changed();
    told(1.0);
    Ok(())
}
