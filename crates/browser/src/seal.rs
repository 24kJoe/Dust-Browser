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

/// An even random number below this one, from Windows.
pub fn random(below: usize) -> usize {
    let most = u64::MAX - u64::MAX % below as u64;
    loop {
        let mut bytes = [0u8; 8];
        fill(&mut bytes);
        let found = u64::from_ne_bytes(bytes);
        if found < most {
            return (found % below as u64) as usize;
        }
    }
}

fn fill(bytes: &mut [u8]) {
    // Going on with bytes that are not random would be worse than stopping.
    unsafe { BCryptGenRandom(None, bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().expect("Windows gave no random numbers") }
}

/// The fingerprint that lists of leaked passwords use.
pub fn fingerprint(secret: &str) -> Option<String> {
    let mut out = [0u8; 20];
    unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, secret.as_bytes(), &mut out).ok().ok()? };
    Some(out.iter().map(|b| format!("{b:02X}")).collect())
}

const ROUNDS: u64 = 600_000;

/// A file that only opens with its password, on any computer.
#[derive(serde::Serialize, serde::Deserialize)]
struct Locked {
    dust: String,
    rounds: u64,
    salt: String,
    nonce: String,
    tag: String,
    sealed: String,
}

/// Turns the text into something only this password opens, or back.
fn cipher(password: &str, rounds: u64, salt: &[u8], nonce: &mut [u8], tag: &mut [u8], input: &[u8], locks: bool) -> Option<Vec<u8>> {
    let (mut key, mut handle, mut out, mut size) = ([0u8; 32], BCRYPT_KEY_HANDLE::default(), vec![0u8; input.len()], 0);
    unsafe {
        BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(password.as_bytes()), Some(salt), rounds, &mut key, 0).ok().ok()?;
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut handle, None, &key, 0).ok().ok()?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO { cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32, dwInfoVersion: 1, pbNonce: nonce.as_mut_ptr(), cbNonce: nonce.len() as u32, pbTag: tag.as_mut_ptr(), cbTag: tag.len() as u32, ..Default::default() };
        let info = Some((&raw const info).cast());
        let done = if locks { BCryptEncrypt(handle, Some(input), info, None, Some(&mut out), &mut size, BCRYPT_FLAGS(0)) } else { BCryptDecrypt(handle, Some(input), info, None, Some(&mut out), &mut size, BCRYPT_FLAGS(0)) };
        let _ = BCryptDestroyKey(handle);
        key.fill(0);
        done.ok().ok()?;
    }
    Some(out)
}

pub fn lock(text: &str, password: &str) -> Option<String> {
    let (mut salt, mut nonce, mut tag) = ([0u8; 16], [0u8; 12], [0u8; 16]);
    fill(&mut salt);
    fill(&mut nonce);
    let sealed = cipher(password, ROUNDS, &salt, &mut nonce, &mut tag, text.as_bytes(), true)?;
    serde_json::to_string(&Locked { dust: "passwords".into(), rounds: ROUNDS, salt: STANDARD.encode(salt), nonce: STANDARD.encode(nonce), tag: STANDARD.encode(tag), sealed: STANDARD.encode(sealed) }).ok()
}

pub fn is_locked(file: &str) -> bool {
    serde_json::from_str::<Locked>(file).is_ok_and(|l| l.dust == "passwords")
}

pub fn unlock(file: &str, password: &str) -> Option<String> {
    let l: Locked = serde_json::from_str(file).ok()?;
    let part = |text: &str| STANDARD.decode(text).ok();
    let (salt, mut nonce, mut tag) = (part(&l.salt)?, part(&l.nonce)?, part(&l.tag)?);
    // A file from elsewhere must not make Dust count forever.
    if !(1..=5_000_000).contains(&l.rounds) || nonce.len() != 12 || tag.len() != 16 {
        return None;
    }
    String::from_utf8(cipher(password, l.rounds, &salt, &mut nonce, &mut tag, &part(&l.sealed)?, false)?).ok()
}

/// Windows asks for the face, finger or PIN. None when this computer has no such thing. This waits, so it runs beside the program.
pub fn is_owner(window: isize) -> Option<bool> {
    use windows::Security::Credentials::UI::*;
    let ask = || -> Result<Option<bool>> {
        if UserConsentVerifier::CheckAvailabilityAsync()?.join()? != UserConsentVerifierAvailability::Available {
            return Ok(None);
        }
        let verifier = windows::core::factory::<UserConsentVerifier, windows::Win32::System::WinRT::IUserConsentVerifierInterop>()?;
        let message = HSTRING::from(browser_core::words::tr("Dust wants to make sure it's you before it shows a saved password."));
        let answer: windows_future::IAsyncOperation<UserConsentVerificationResult> = unsafe { verifier.RequestVerificationForWindowAsync(HWND(window as _), &message)? };
        Ok(Some(answer.join()? == UserConsentVerificationResult::Verified))
    };
    ask().unwrap_or(Some(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_file_opens_only_with_its_password() {
        let file = lock("[[\"https://a.example\",\"ann\",\"s3cret-word\"]]", "right one").unwrap();
        assert!(is_locked(&file) && !file.contains("s3cret") && !file.contains("a.example"));
        assert_eq!(unlock(&file, "right one").as_deref(), Some("[[\"https://a.example\",\"ann\",\"s3cret-word\"]]"));
        assert_eq!(unlock(&file, "wrong one"), None);
        assert!(!is_locked("name,url"));
        assert_ne!(lock("x", "y"), lock("x", "y"));
    }

    #[test]
    fn a_fingerprint_is_the_known_one() {
        assert_eq!(fingerprint("password").as_deref(), Some("5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8"));
        assert!((0..2000).map(|_| random(3)).fold([0; 3], |mut n, r| { n[r] += 1; n }).iter().all(|n| *n > 400));
    }

    #[test]
    fn a_sealed_password_opens_again_and_hides_its_text() {
        let sealed = seal("pässword \"1\"").unwrap();
        assert!(!STANDARD.decode(&sealed).unwrap().windows(5).any(|w| w == b"sswor"));
        assert_eq!(open(&sealed).as_deref(), Some("pässword \"1\""));
        assert_eq!(open("bm90IHNlYWxlZA=="), None);
        assert_eq!(open("%"), None);
    }
}
