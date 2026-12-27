//! The Microsoft Edge WebView2 Runtime, which draws Dust and every page. Windows 11 brings it along; where it was taken out, Microsoft's own small installer gets it.

use std::path::Path;
use windows::Win32::{
    Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE},
    Security::{Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW}, WinTrust::*},
    System::Com::Urlmon::URLDownloadToFileW,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Microsoft's address for the installer that always fetches the newest runtime.
const FROM: PCWSTR = w!("https://go.microsoft.com/fwlink/p/?LinkId=2124703");

/// Loads it, checks that Microsoft signed it, and lets it work in its own window, which shows how far it is.
pub fn get(folder: &Path) -> Result<(), String> {
    let wrong = |e: &dyn std::fmt::Display| e.to_string();
    std::fs::create_dir_all(folder).map_err(|e| wrong(&e))?;
    let file = folder.join("MicrosoftEdgeWebview2Setup.exe");
    unsafe { URLDownloadToFileW(None, FROM, &HSTRING::from(file.as_path()), 0, None) }.map_err(|e| wrong(&e))?;
    if !is_by_microsoft(&file) {
        let _ = std::fs::remove_file(&file);
        return Err("0x800B0100".into());
    }
    let ended = std::process::Command::new(&file).arg("/install").status().map_err(|e| wrong(&e))?;
    if ended.success() { Ok(()) } else { Err(format!("{:#x}", ended.code().unwrap_or_default())) }
}

/// Whether the file is whole and carries a good signature of Microsoft, and of nobody else.
fn is_by_microsoft(file: &Path) -> bool {
    let name = HSTRING::from(file);
    let mut what = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(name.as_ptr()), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32, dwUIChoice: WTD_UI_NONE, fdwRevocationChecks: WTD_REVOKE_NONE, dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut what }, dwStateAction: WTD_STATEACTION_VERIFY, ..Default::default()
    };
    let (nobody, mut how) = (HWND(INVALID_HANDLE_VALUE.0), WINTRUST_ACTION_GENERIC_VERIFY_V2);
    unsafe {
        let good = WinVerifyTrust(nobody, &mut how, (&raw mut data).cast()) == 0;
        let signer = signer(data.hWVTStateData);
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(nobody, &mut how, (&raw mut data).cast());
        good && signer.as_deref() == Some("Microsoft Corporation")
    }
}

unsafe fn signer(state: HANDLE) -> Option<String> {
    unsafe {
        let data = WTHelperProvDataFromStateData(state);
        if data.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(data, 0, false, 0).as_ref()?;
        let certificate = WTHelperGetProvCertFromChain(std::ptr::from_ref(signer).cast_mut(), 0).as_ref()?;
        let mut name = [0u16; 200];
        let length = CertGetNameStringW(certificate.pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut name)) as usize;
        Some(String::from_utf16_lossy(&name[..length.checked_sub(1)?]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_file_of_microsoft_counts() {
        // Edge comes with every Windows 11, and is signed inside the file itself.
        let edge = Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
        assert!(!is_by_microsoft(&std::env::current_exe().unwrap()), "nobody signed this one");
        assert!(!is_by_microsoft(Path::new(r"C:\nothing-here.exe")));
        if edge.exists() {
            assert!(is_by_microsoft(edge));
            let changed = std::env::temp_dir().join(format!("dust-signed-{}.exe", std::process::id()));
            let mut bytes = std::fs::read(edge).unwrap();
            let middle = bytes.len() / 2;
            bytes[middle] ^= 1;
            std::fs::write(&changed, bytes).unwrap();
            let good = is_by_microsoft(&changed);
            std::fs::remove_file(&changed).unwrap();
            assert!(!good, "one changed byte");
        }
    }
}
