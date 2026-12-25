//! Finds the engine with Microsoft's small loader. Built with Microsoft's linker, the loader is a part of the program.
//! The GNU linker cannot do that, and its programs would only start where some other program happens to have left a
//! `WebView2Loader.dll`. So there the file (from the `webview2-com-sys` crate) travels inside, and is loaded from a folder of ours.

use std::path::Path;
use webview2_com::{Microsoft::Web::WebView2::Win32::{ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, ICoreWebView2EnvironmentOptions}, take_pwstr};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result};

#[cfg(not(target_env = "gnu"))]
mod within {
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32::{CreateCoreWebView2EnvironmentWithOptions, GetAvailableCoreWebView2BrowserVersionString};

    pub fn version(_: &Path, found: &mut PWSTR) -> Result<()> {
        unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), found) }
    }

    pub fn create(_: &Path, data: PCWSTR, options: &ICoreWebView2EnvironmentOptions, done: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Result<()> {
        unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), data, options, done) }
    }

    pub fn let_go() {}
}

#[cfg(target_env = "gnu")]
mod within {
    use super::*;
    use std::{ffi::c_void, sync::Mutex};
    use windows::{
        Win32::{Foundation::{E_NOINTERFACE, FreeLibrary, HMODULE}, System::LibraryLoader::{GetProcAddress, LoadLibraryW}},
        core::{HRESULT, Interface, PCSTR, s},
    };

    #[cfg(not(target_arch = "x86_64"))]
    compile_error!("only the loader for x86-64 is here");
    const FILE: &[u8] = include_bytes!("../WebView2Loader.dll");
    static LOADED: Mutex<Option<usize>> = Mutex::new(None);

    fn find(folder: &Path, name: PCSTR) -> Result<unsafe extern "system" fn() -> isize> {
        let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        let library = match *loaded {
            Some(library) => library,
            None => {
                let path = folder.join("WebView2Loader.dll");
                // Never what somebody else put there.
                if std::fs::read(&path).ok().as_deref() != Some(FILE) {
                    std::fs::create_dir_all(folder)?;
                    std::fs::write(&path, FILE)?;
                }
                let library = unsafe { LoadLibraryW(&HSTRING::from(path.as_os_str()))? }.0 as usize;
                *loaded = Some(library);
                library
            }
        };
        unsafe { GetProcAddress(HMODULE(library as _), name) }.ok_or_else(|| E_NOINTERFACE.into())
    }

    pub fn version(folder: &Path, found: &mut PWSTR) -> Result<()> {
        type Ask = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;
        unsafe { std::mem::transmute::<_, Ask>(find(folder, s!("GetAvailableCoreWebView2BrowserVersionString"))?)(PCWSTR::null(), found).ok() }
    }

    pub fn create(folder: &Path, data: PCWSTR, options: &ICoreWebView2EnvironmentOptions, done: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Result<()> {
        type Make = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
        unsafe { std::mem::transmute::<_, Make>(find(folder, s!("CreateCoreWebView2EnvironmentWithOptions"))?)(PCWSTR::null(), data, options.as_raw(), done.as_raw()).ok() }
    }

    pub fn let_go() {
        if let Some(library) = LOADED.lock().unwrap_or_else(|e| e.into_inner()).take() {
            unsafe {
                let _ = FreeLibrary(HMODULE(library as _));
            }
        }
    }
}

/// The engine's version, if this computer has one. `folder` is where the loader may be kept.
pub fn version(folder: &Path) -> Option<String> {
    let mut found = PWSTR::null();
    within::version(folder, &mut found).ok()?;
    Some(take_pwstr(found)).filter(|v| !v.is_empty())
}

pub fn create(folder: &Path, data: &Path, options: &ICoreWebView2EnvironmentOptions, done: &ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler) -> Result<()> {
    within::create(folder, PCWSTR(HSTRING::from(data.as_os_str()).as_ptr()), options, done)
}

/// Afterwards the folder can be deleted.
pub fn let_go() {
    within::let_go();
}
