//! A release counts only with a signature made with the key whose other half is built in.

use browser_core::update::Part;
use windows::{Win32::Security::Cryptography::*, core::Owned};

/// The public half, as `node shipping/new-key.mjs` made it. Empty until then, and nothing is trusted.
pub const KEY: &str = include_str!("../../browser/update-key.txt");

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash).ok().ok()? };
    Some(hash)
}

/// ECDSA with P-256 over the SHA-256 of the file: 32 bytes and 32 bytes.
pub fn is_signed(key: &[u8], file: &[u8], signature: &[u8]) -> bool {
    let Some(hash) = sha256(file).filter(|_| key.len() == 64 && signature.len() == 64) else { return false };
    let blob = [&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()[..], &32u32.to_le_bytes(), key].concat();
    unsafe {
        let mut handle = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut handle, &blob, 0).is_err() {
            return false;
        }
        let handle = Owned::new(handle);
        BCryptVerifySignature(*handle, None, &hash, signature, BCRYPT_FLAGS(0)).is_ok()
    }
}

pub fn is_whole(part: &Part, file: &[u8]) -> bool {
    let hex = || sha256(file).map(|h| h.iter().map(|b| format!("{b:02x}")).collect::<String>());
    file.len() as u64 == part.size && hex().is_some_and(|h| h.eq_ignore_ascii_case(&part.sha256))
}
