//! Notifications of Windows itself: they show over every program and wait in the notification centre.

use crate::events::{Distant, dispatcher, tell_from_afar};
use std::{cell::{Cell, RefCell}, collections::HashMap, path::Path};
use windows::{Data::Xml::Dom::XmlDocument, Foundation::TypedEventHandler, UI::Notifications::*, Win32::{Foundation::{CloseHandle, STILL_ACTIVE}, System::{Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW}, Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION}}}, core::{HSTRING, Interface, Result}};

/// The name under which Windows knows Dust. The installer takes it away again.
const APP: &str = "DustBrowser";
const PICTURE: &[u8] = include_bytes!("../assets/dust-192.png");

/// What became of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Open,
    /// Nothing more from this site.
    Off,
    /// Put away by the person.
    Away,
}

thread_local! {
    static SHOWN: RefCell<HashMap<usize, ToastNotification>> = RefCell::default();
    static KNOWN: Cell<bool> = const { Cell::new(false) };
}

/// Tests run on somebody's computer, whose notification centre is not theirs, unless one asks for it.
fn wanted() -> bool {
    !crate::window::in_background() || std::env::var_os("DUST_TEST_TOASTS").is_some()
}

fn group() -> HSTRING {
    HSTRING::from(std::process::id().to_string())
}

/// Tells Windows the name and the picture to show.
fn introduce(folder: &Path) {
    let picture = folder.join("notice.png");
    if std::fs::metadata(&picture).map_or(true, |m| m.len() != PICTURE.len() as u64) {
        let _ = std::fs::write(&picture, PICTURE);
    }
    let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{APP}"));
    for (name, text) in [("DisplayName", "Dust".to_owned()), ("IconUri", picture.display().to_string())] {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr().cast()), wide.len() as u32 * 2) };
    }
}

/// After a sudden end, some may be left that nobody answers any more.
fn sweep() -> Result<()> {
    let app = HSTRING::from(APP);
    let history = ToastNotificationManager::History()?;
    for old in history.GetHistoryWithId(&app)? {
        let whose = old.Group()?;
        let lives = whose.to_string().parse().is_ok_and(|id: u32| unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).is_ok_and(|p| {
                let mut code = 0;
                let lives = GetExitCodeProcess(p, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
                let _ = CloseHandle(p);
                lives
            })
        });
        if !lives {
            history.RemoveGroupWithId(&whose, &app)?;
        }
    }
    Ok(())
}

/// Sites choose these words, so nothing in them may be read as anything but text.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&apos;",
            '\n' | '\t' => out.push(' '),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn write(title: &str, body: &str, from: &str, off: Option<&str>, stay: bool) -> String {
    let button = off.map(|o| format!(r#"<actions><action content="{}" arguments="off"/></actions>"#, plain(o))).unwrap_or_default();
    let from = if from.is_empty() { String::new() } else { format!(r#"<text placement="attribution">{}</text>"#, plain(from)) };
    // Dust plays the sound that was chosen for the site, so Windows adds none.
    format!(r#"<toast launch="open"{}><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>{from}</binding></visual>{button}<audio silent="true"/></toast>"#,
        if stay { r#" duration="long""# } else { "" }, plain(title), plain(body))
}

pub struct Words<'a> {
    pub title: &'a str,
    pub body: &'a str,
    pub from: &'a str,
    /// What the button says that turns the site off.
    pub off: Option<&'a str>,
    pub stay: bool,
}

/// Shows one, or only puts it into the notification centre. Says whether Windows takes it: people can switch Dust off there.
pub fn show(id: usize, folder: &Path, words: &Words, only_keep: bool) -> bool {
    if !wanted() {
        return false;
    }
    if !KNOWN.replace(true) {
        introduce(folder);
        let _ = sweep();
    }
    try_show(id, words, only_keep || (crate::window::in_background() && std::env::var("DUST_TEST_TOASTS").as_deref() != Ok("popup"))).unwrap_or(false)
}

fn try_show(id: usize, words: &Words, only_keep: bool) -> Result<bool> {
    let page = XmlDocument::new()?;
    page.LoadXml(&HSTRING::from(write(words.title, words.body, words.from, words.off, words.stay)))?;
    let toast = ToastNotification::CreateToastNotification(&page)?;
    toast.SetTag(&HSTRING::from(id.to_string()))?;
    toast.SetGroup(&group())?;
    toast.SetSuppressPopup(only_keep)?;
    // Afterwards the tab it speaks of is gone.
    toast.SetExpiresOnReboot(true)?;
    let to = dispatcher().0 as isize;
    toast.Activated(&TypedEventHandler::new(move |_, about: windows::core::Ref<windows::core::IInspectable>| {
        let off = about.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()).and_then(|a| a.Arguments().ok()).is_some_and(|a| a == "off");
        tell_from_afar(to, Distant::Toast(id, if off { Done::Off } else { Done::Open }));
        Ok(())
    }))?;
    toast.Dismissed(&TypedEventHandler::new(move |_, about: windows::core::Ref<ToastDismissedEventArgs>| {
        if about.as_ref().is_some_and(|a| a.Reason() == Ok(ToastDismissalReason::UserCanceled)) {
            tell_from_afar(to, Distant::Toast(id, Done::Away));
        }
        Ok(())
    }))?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?;
    // Windows learns of a new program only with its first notification, and cannot say anything about it before.
    if notifier.Setting().is_ok_and(|s| s != NotificationSetting::Enabled) {
        return Ok(false);
    }
    notifier.Show(&toast)?;
    SHOWN.with_borrow_mut(|s| s.insert(id, toast));
    Ok(true)
}

/// Takes one back, also out of the notification centre.
pub fn hide(id: usize) {
    if SHOWN.with_borrow_mut(|s| s.remove(&id)).is_some() {
        let _ = ToastNotificationManager::History().and_then(|h| h.RemoveGroupedTagWithId(&HSTRING::from(id.to_string()), &group(), &HSTRING::from(APP)));
    }
}

/// When Dust ends, nobody is left to answer a click.
pub fn end() {
    if SHOWN.with_borrow_mut(|s| std::mem::take(s)).is_empty() {
        return;
    }
    let _ = ToastNotificationManager::History().and_then(|h| h.RemoveGroupWithId(&group(), &HSTRING::from(APP)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_a_site_stay_words() {
        let written = write("</text><action arguments=\"off\"/>", "a & b\u{1}\nc", "x.test", Some("Turn 'x' off"), false);
        assert_eq!(written.matches("<action ").count(), 1);
        assert!(written.contains("a &amp; b c") && written.contains("&lt;/text&gt;&lt;action arguments=&quot;off&quot;/&gt;"));
        let page = XmlDocument::new().unwrap();
        page.LoadXml(&HSTRING::from(written)).unwrap();
        assert_eq!(page.GetElementsByTagName(&HSTRING::from("text")).unwrap().Length().unwrap(), 3);
    }
}
