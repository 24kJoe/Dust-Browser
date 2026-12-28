//! Finds out how the text of a page or stylesheet is written, and reads it.

use windows::Win32::Globalization::{MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

/// The Windows code page for the name of an encoding.
fn code_page(name: &str) -> Option<u32> {
    let name = name.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
    Some(match name.as_str() {
        "utf-8" | "utf8" => 65001,
        // Browsers read these three alike, as what most such pages are really written in.
        "iso-8859-1" | "latin1" | "us-ascii" | "ascii" | "windows-1252" | "cp1252" => 1252,
        "iso-8859-2" => 28592,
        "iso-8859-5" => 28595,
        "iso-8859-6" => 28596,
        "iso-8859-7" => 28597,
        "iso-8859-8" => 28598,
        "iso-8859-9" | "windows-1254" => 1254,
        "iso-8859-15" => 28605,
        "windows-1250" => 1250,
        "windows-1251" | "cp1251" => 1251,
        "windows-1253" => 1253,
        "windows-1255" => 1255,
        "windows-1256" | "cp1256" => 1256,
        "windows-1257" => 1257,
        "windows-1258" => 1258,
        "koi8-r" => 20866,
        "koi8-u" => 21866,
        "shift_jis" | "shift-jis" | "sjis" | "x-sjis" | "windows-31j" => 932,
        "euc-jp" => 20932,
        "gb2312" | "gbk" | "x-gbk" => 936,
        "gb18030" => 54936,
        "big5" | "big5-hkscs" => 950,
        "euc-kr" | "ks_c_5601-1987" => 949,
        "windows-874" | "tis-620" => 874,
        _ => return None,
    })
}

/// The value after `charset=` in a content type or a `<meta>` tag.
fn charset(text: &str) -> Option<&str> {
    let at = text.to_ascii_lowercase().find("charset")?;
    let rest = text[at + 7..].trim_start().strip_prefix('=')?.trim_start().trim_start_matches(['"', '\'']);
    let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '>' | '/')).unwrap_or(rest.len());
    Some(&rest[..end])
}

/// Turns the bytes of a response into text. A mark at the start decides, then the content
/// type, then what the page says about itself, and then whether it is valid UTF-8.
pub fn decode_text(bytes: &[u8], content_type: &str) -> String {
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => return String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => return utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => return utf16(rest, u16::from_be_bytes),
        _ => {}
    }
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let page = charset(content_type).and_then(code_page).or_else(|| charset(&start).and_then(code_page));
    match page {
        Some(65001) => String::from_utf8_lossy(bytes).into_owned(),
        Some(page) => read(bytes, page),
        None => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            Err(_) => read(bytes, 1252),
        },
    }
}

fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> String {
    String::from_utf16_lossy(&bytes.chunks_exact(2).map(|c| read([c[0], c[1]])).collect::<Vec<_>>())
}

fn read(bytes: &[u8], page: u32) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let count = unsafe { MultiByteToWideChar(page, flags, bytes, None) };
    if count <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wide = vec![0u16; count as usize];
    unsafe { MultiByteToWideChar(page, flags, bytes, Some(&mut wide)) };
    String::from_utf16_lossy(&wide)
}
