//! The window of Windows in which someone chooses files.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use crate::page::Wish;

/// Asks for files, on a thread of its own, and hands over what was chosen. That is nothing if
/// someone closes the window.
pub fn choose(view: HWND, wish: Wish, done: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    let owner = unsafe { GetAncestor(view, GA_ROOT) }.0 as isize;
    std::thread::spawn(move || {
        let chosen = unsafe {
            let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let chosen = ask(HWND(owner as _), &wish);
            if ready {
                CoUninitialize();
            }
            chosen
        };
        done(chosen.unwrap_or_default());
    });
}

unsafe fn ask(owner: HWND, wish: &Wish) -> Result<Vec<PathBuf>> {
    unsafe {
        let window: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut options = window.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST;
        if wish.several {
            options |= FOS_ALLOWMULTISELECT;
        }
        window.SetOptions(options)?;
        let pattern = HSTRING::from(wish.endings.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
        if !wish.endings.is_empty() {
            let kinds = [
                COMDLG_FILTERSPEC { pszName: w!("Files for this page"), pszSpec: PCWSTR(pattern.as_ptr()) },
                COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
            ];
            window.SetFileTypes(&kinds)?;
        }
        window.Show(Some(owner))?;
        let all = window.GetResults()?;
        (0..all.GetCount()?).map(|i| Ok(PathBuf::from(take(all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?)))).collect()
    }
}

/// Text that Windows has made for us.
unsafe fn take(text: PWSTR) -> String {
    unsafe {
        let out = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as _));
        out
    }
}

/// The folder where the user of this computer has downloads.
pub fn downloads_folder() -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok().map(|p| take(p).into()) }
}
