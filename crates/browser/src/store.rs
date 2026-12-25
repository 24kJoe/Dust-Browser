//! Fetches extensions from Chrome's store, and checks that each file is the one its maker signed.

use browser_core::extension::{Crx, is_id, letters};
use std::ffi::c_void;
use windows::Win32::{Networking::WinHttp::*, Security::Cryptography::*};
use windows::core::{HSTRING, Owned, PCSTR, PCWSTR, w};

const LARGEST: usize = 300_000_000;

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, String> {
        if handle.is_null() { Err(offline(windows::core::Error::from_thread())) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn offline(e: windows::core::Error) -> String {
    format!("Chrome's store couldn't be reached. Check your connection, then try again. ({})", e.message().trim())
}

/// Windows' own way of loading a file. It follows redirects, but never from https to http, and refuses bad certificates.
fn get(host: &str, port: u16, secure: bool, path: &str) -> Result<Vec<u8>, String> {
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("Dust"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000).map_err(offline)?;
        let connection = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let request = Handle::new(WinHttpOpenRequest(connection.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(offline)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(offline)?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut status).cast()), &mut size, std::ptr::null_mut()).map_err(offline)?;
        if status != 200 {
            return Err("Chrome's store has no file for this one. It may be a theme or an app, or need a newer engine.".into());
        }
        let (mut file, mut part) = (Vec::new(), vec![0u8; 256 * 1024]);
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read).map_err(offline)?;
            if read == 0 {
                return Ok(file);
            }
            file.extend_from_slice(&part[..read as usize]);
            if file.len() > LARGEST {
                return Err("This extension is too large.".into());
            }
        }
    }
}

pub fn is_store(page: &browser_core::Url) -> bool {
    page.scheme() == "https" && page.host_str() == Some("chromewebstore.google.com") || test_store().is_some_and(|own| own.origin() == page.origin())
}

/// Automated tests of debug builds have a store of their own on this computer.
pub fn test_store() -> Option<browser_core::Url> {
    if crate::window::in_background() { browser_core::Url::parse(&std::env::var("BROWSER_TEST_STORE").ok()?).ok() } else { None }
}

pub fn fetch(id: &str, engine_version: &str) -> Result<Vec<u8>, String> {
    if !is_id(id) {
        return Err("This isn't an extension.".into());
    }
    let version: String = engine_version.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let path = format!("/service/update2/crx?response=redirect&prodversion={version}&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc");
    match test_store() {
        Some(own) => get("127.0.0.1", own.port().unwrap_or(80), false, &path),
        None => get("clients2.google.com", 443, true, &path),
    }
}

/// The key that proves the file is this extension, unchanged since its maker or the store signed it.
pub fn check(file: &[u8], id: &str) -> Result<String, String> {
    const WRONG: &str = "The file from Chrome's store failed its security check, so it wasn't added.";
    let crx = Crx::read(file).ok_or(WRONG)?;
    if letters(&crx.id) != id {
        return Err(WRONG.into());
    }
    let hash = sha256(&crx.signed()).ok_or(WRONG)?;
    // An extension's number is the start of its key's hash, so no other key can speak for it.
    let key = crx.proofs.iter().find(|(key, signature)| sha256(key).is_some_and(|h| h[..16] == crx.id) && is_signed(key, &hash, signature)).ok_or(WRONG)?.0;
    use base64::{Engine, engine::general_purpose::STANDARD};
    Ok(STANDARD.encode(key))
}

fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).ok().ok()? };
    Some(hash)
}

fn is_signed(key: &[u8], hash: &[u8; 32], signature: &[u8]) -> bool {
    unsafe {
        let mut info: *mut CERT_PUBLIC_KEY_INFO = std::ptr::null_mut();
        let mut size = 0;
        if CryptDecodeObjectEx(X509_ASN_ENCODING, PCSTR(X509_PUBLIC_KEY_INFO.0), key, CRYPT_DECODE_ALLOC_FLAG, None, Some((&raw mut info).cast()), &mut size).is_err() {
            return false;
        }
        let _info = Owned::new(windows::Win32::Foundation::HLOCAL(info.cast()));
        let mut handle = BCRYPT_KEY_HANDLE::default();
        if CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, CRYPT_IMPORT_PUBLIC_KEY_FLAGS(0), None, &mut handle).is_err() {
            return false;
        }
        let handle = Owned::new(handle);
        let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
        BCryptVerifySignature(*handle, Some((&raw const padding).cast()), hash, signature, BCRYPT_PAD_PKCS1).is_ok()
    }
}
