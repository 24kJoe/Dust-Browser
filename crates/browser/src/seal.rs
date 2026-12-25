//! Seals passwords so that only this person's Windows account can read them, and asks Windows to make sure who is there.

use base64::{Engine, engine::general_purpose::STANDARD};
use windows::Win32::{Foundation::{HLOCAL, HWND, LocalFree}, Security::Cryptography::*};
use windows::core::{HSTRING, Result};

/// A sealed secret is of no use to a program that does not know this, even one of the same person that finds the file.
const SALT: &[u8] = b"Dust saved passwords 1";

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
}

fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        bytes
    }
}

pub fn seal(secret: &str) -> Option<String> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptProtectData(&blob(secret.as_bytes()), None, Some(&blob(SALT)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()? };
    Some(STANDARD.encode(take(out)))
}

pub fn open(sealed: &str) -> Option<String> {
    let bytes = STANDARD.decode(sealed).ok()?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptUnprotectData(&blob(&bytes), None, Some(&blob(SALT)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()? };
    String::from_utf8(take(out)).ok()
}

/// Windows asks for the face, finger or PIN. None when this computer has no such thing. This waits, so it runs beside the program.
pub fn is_owner(window: isize) -> Option<bool> {
    use windows::Security::Credentials::UI::*;
    let ask = || -> Result<Option<bool>> {
        if UserConsentVerifier::CheckAvailabilityAsync()?.join()? != UserConsentVerifierAvailability::Available {
            return Ok(None);
        }
        let verifier = windows::core::factory::<UserConsentVerifier, windows::Win32::System::WinRT::IUserConsentVerifierInterop>()?;
        let message = HSTRING::from("Dust wants to make sure it's you before it shows a saved password.");
        let answer: windows_future::IAsyncOperation<UserConsentVerificationResult> = unsafe { verifier.RequestVerificationForWindowAsync(HWND(window as _), &message)? };
        Ok(Some(answer.join()? == UserConsentVerificationResult::Verified))
    };
    ask().unwrap_or(Some(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_password_opens_again_and_hides_its_text() {
        let sealed = seal("pässword \"1\"").unwrap();
        assert!(!STANDARD.decode(&sealed).unwrap().windows(5).any(|w| w == b"sswor"));
        assert_eq!(open(&sealed).as_deref(), Some("pässword \"1\""));
        assert_eq!(open("bm90IHNlYWxlZA=="), None);
        assert_eq!(open("%"), None);
    }
}
