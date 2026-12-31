//! Extensions straight from Chrome's store, and a toolbar that is arranged by hand.

use browser_core::{Url, extension::{Crx, Manifest, letters, prepare, store_id}, look::Look};
use std::fs;

const ID: &str = "ddkjiahejlhfcafbddmgiahcphecmpfh";

#[test]
fn an_extension_is_only_offered_on_its_own_page_in_the_store() {
    let id = |address: &str| store_id(&Url::parse(address).unwrap());
    for good in [
        format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{ID}"), format!("https://chromewebstore.google.com/detail/{ID}?hl=en"),
        format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{ID}/reviews"), format!("https://chrome.google.com/webstore/detail/x/{ID}"),
    ] {
        assert_eq!(id(&good).as_deref(), Some(ID), "{good}");
    }
    for bad in [
        format!("http://chromewebstore.google.com/detail/x/{ID}"), format!("https://chromewebstore.google.com.evil.test/detail/x/{ID}"),
        format!("https://evil.test/detail/x/{ID}"), "https://chromewebstore.google.com/".into(), "https://chromewebstore.google.com/detail/x/abc".into(),
        format!("https://chromewebstore.google.com/search/{ID}"), format!("https://chromewebstore.google.com/detail/x/{}", ID.replace('d', "z")),
        format!("https://chromewebstore.google.com:444/detail/x/{ID}"),
    ] {
        assert_eq!(id(&bad), None, "{bad}");
    }
}

fn field(number: u64, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for mut n in [number << 3 | 2, data.len() as u64] {
        while n >= 0x80 {
            out.push(n as u8 | 0x80);
            n >>= 7;
        }
        out.push(n as u8);
    }
    out.extend_from_slice(data);
    out
}

fn crx(header: &[u8], archive: &[u8]) -> Vec<u8> {
    [&b"Cr24\x03\0\0\0"[..], &(header.len() as u32).to_le_bytes(), header, archive].concat()
}

#[test]
fn a_store_file_says_who_signed_what() {
    let signed_data = field(1, &[0x33; 16]);
    let proof = [field(1, &[7; 300]), field(2, b"signature")].concat();
    let header = [field(2, &proof), field(3, b"another kind"), field(10000, &signed_data)].concat();
    let file = crx(&header, b"PK\x03\x04rest");
    let found = Crx::read(&file).unwrap();
    assert_eq!(found.id, [0x33; 16]);
    assert_eq!(found.proofs, [(&[7u8; 300][..], &b"signature"[..])]);
    assert_eq!(found.archive, b"PK\x03\x04rest");
    let mut signed = b"CRX3 SignedData\0".to_vec();
    signed.extend_from_slice(&(signed_data.len() as u32).to_le_bytes());
    signed.extend_from_slice(&signed_data);
    signed.extend_from_slice(b"PK\x03\x04rest");
    assert_eq!(found.signed(), signed);
}

#[test]
fn a_damaged_store_file_is_refused() {
    let header = field(10000, &field(1, &[1; 16]));
    let good = crx(&header, b"PK\x03\x04");
    assert!(Crx::read(&good).is_some());
    for end in 0..good.len() - 4 {
        assert!(Crx::read(&good[..end]).is_none(), "cut at {end}");
    }
    assert!(Crx::read(b"PK\x03\x04").is_none());
    assert!(Crx::read(&crx(&field(10000, &field(1, &[1; 15])), b"PK\x03\x04")).is_none(), "a number of the wrong length");
    assert!(Crx::read(&crx(&[0xff; 40], b"PK\x03\x04")).is_none());
}

#[test]
fn a_number_is_written_the_way_the_store_does() {
    assert_eq!(letters(&[0x33, 0xa9, 0x80, 0x74, 0x9b, 0x75, 0x20, 0x51, 0x33, 0xc6, 0x80, 0x72, 0xf7, 0x42, 0xcf, 0x57]), ID);
}

#[test]
fn a_store_extension_keeps_its_number_and_can_be_loaded() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("manifest.json"), "\u{feff}{\"manifest_version\":3,\"name\":\"A\",\"version\":\"1\",\"icons\":{\"16\":\"s.png\",\"48\":\"/i/m.png\",\"128\":\"b.png\"}}").unwrap();
    fs::create_dir(dir.path().join("_metadata")).unwrap();
    fs::write(dir.path().join("_metadata/verified_contents.json"), "[]").unwrap();
    prepare(dir.path(), "QUJD").unwrap();
    // The engine refuses folders with this name.
    assert!(!dir.path().join("_metadata").exists());
    let now: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.path().join("manifest.json")).unwrap()).unwrap();
    assert_eq!(now["key"], "QUJD");
    let manifest = Manifest::read(dir.path()).unwrap();
    assert_eq!(manifest.name, "A");
    assert_eq!(manifest.icon.as_deref(), Some("i/m.png"));
}

#[test]
fn buttons_and_extensions_can_be_pinned_moved_and_unpinned() {
    let mut look = Look { buttons: vec!["history".into(), "downloads".into()], ..Look::default() };
    let own = format!("ext:{ID}");
    look.pin(&own, true);
    look.pin("print", true);
    look.pin("print", true);
    look.pin("ext:../evil", true);
    look.pin("nonsense", true);
    assert_eq!(look.buttons, ["history", "downloads", own.as_str(), "print"]);
    look.place("print", 0);
    assert_eq!(look.buttons, ["print", "history", "downloads", own.as_str()]);
    look.place("print", 99);
    assert_eq!(look.buttons, ["history", "downloads", own.as_str(), "print"]);
    look.pin("downloads", false);
    look.clean();
    assert_eq!(look.buttons, ["history", own.as_str(), "print"]);
}

#[test]
fn homepage_shortcuts_keep_old_defaults_and_validate_new_choices() {
    let old: Look = serde_json::from_str("{}").unwrap();
    assert!(old.home_shortcuts);
    assert_eq!((old.shortcuts_layout.as_str(), old.shortcuts_position.as_str()), ("tiles", "under_search"));
    let mut look = old;
    look.home_shortcuts = false;
    look.shortcuts_layout = "menu".into();
    look.shortcuts_position = "bottom_right".into();
    let dir = tempfile::tempdir().unwrap();
    look.save(dir.path()).unwrap();
    let loaded = Look::load(dir.path()).unwrap();
    assert!(!loaded.home_shortcuts);
    assert_eq!((loaded.shortcuts_layout.as_str(), loaded.shortcuts_position.as_str()), ("menu", "bottom_right"));
    look.shortcuts_layout = "untrusted".into();
    look.shortcuts_position = "outside-screen".into();
    look.clean();
    assert_eq!((look.shortcuts_layout.as_str(), look.shortcuts_position.as_str()), ("tiles", "under_search"));
}
