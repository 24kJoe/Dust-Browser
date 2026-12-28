//! Character references: `&amp;`, `&#233;`, `&#xe9;`.

/// Names that older pages also write without the semicolon.
const LEGACY: &[(&str, &str)] = &[
    ("AMP", "&"), ("amp", "&"), ("LT", "<"), ("lt", "<"), ("GT", ">"), ("gt", ">"), ("QUOT", "\""), ("quot", "\""),
    ("nbsp", "\u{a0}"), ("iexcl", "¡"), ("cent", "¢"), ("pound", "£"), ("curren", "¤"), ("yen", "¥"), ("brvbar", "¦"),
    ("sect", "§"), ("uml", "¨"), ("copy", "©"), ("COPY", "©"), ("ordf", "ª"), ("laquo", "«"), ("not", "¬"),
    ("shy", "\u{ad}"), ("reg", "®"), ("REG", "®"), ("macr", "¯"), ("deg", "°"), ("plusmn", "±"), ("sup1", "¹"),
    ("sup2", "²"), ("sup3", "³"), ("acute", "´"), ("micro", "µ"), ("para", "¶"), ("middot", "·"), ("cedil", "¸"),
    ("ordm", "º"), ("raquo", "»"), ("frac14", "¼"), ("frac12", "½"), ("frac34", "¾"), ("iquest", "¿"),
    ("Agrave", "À"), ("Aacute", "Á"), ("Acirc", "Â"), ("Atilde", "Ã"), ("Auml", "Ä"), ("Aring", "Å"), ("AElig", "Æ"),
    ("Ccedil", "Ç"), ("Egrave", "È"), ("Eacute", "É"), ("Ecirc", "Ê"), ("Euml", "Ë"), ("Igrave", "Ì"), ("Iacute", "Í"),
    ("Icirc", "Î"), ("Iuml", "Ï"), ("ETH", "Ð"), ("Ntilde", "Ñ"), ("Ograve", "Ò"), ("Oacute", "Ó"), ("Ocirc", "Ô"),
    ("Otilde", "Õ"), ("Ouml", "Ö"), ("times", "×"), ("Oslash", "Ø"), ("Ugrave", "Ù"), ("Uacute", "Ú"), ("Ucirc", "Û"),
    ("Uuml", "Ü"), ("Yacute", "Ý"), ("THORN", "Þ"), ("szlig", "ß"), ("agrave", "à"), ("aacute", "á"), ("acirc", "â"),
    ("atilde", "ã"), ("auml", "ä"), ("aring", "å"), ("aelig", "æ"), ("ccedil", "ç"), ("egrave", "è"), ("eacute", "é"),
    ("ecirc", "ê"), ("euml", "ë"), ("igrave", "ì"), ("iacute", "í"), ("icirc", "î"), ("iuml", "ï"), ("eth", "ð"),
    ("ntilde", "ñ"), ("ograve", "ò"), ("oacute", "ó"), ("ocirc", "ô"), ("otilde", "õ"), ("ouml", "ö"), ("divide", "÷"),
    ("oslash", "ø"), ("ugrave", "ù"), ("uacute", "ú"), ("ucirc", "û"), ("uuml", "ü"), ("yacute", "ý"), ("thorn", "þ"),
    ("yuml", "ÿ"),
];

/// Names that need their semicolon. The usual ones, not all of the standard's 2,231.
const STRICT: &[(&str, &str)] = &[
    ("apos", "'"), ("OElig", "Œ"), ("oelig", "œ"), ("Scaron", "Š"), ("scaron", "š"), ("Yuml", "Ÿ"), ("fnof", "ƒ"),
    ("circ", "ˆ"), ("tilde", "˜"), ("Alpha", "Α"), ("Beta", "Β"), ("Gamma", "Γ"), ("Delta", "Δ"), ("Epsilon", "Ε"),
    ("Zeta", "Ζ"), ("Eta", "Η"), ("Theta", "Θ"), ("Iota", "Ι"), ("Kappa", "Κ"), ("Lambda", "Λ"), ("Mu", "Μ"),
    ("Nu", "Ν"), ("Xi", "Ξ"), ("Omicron", "Ο"), ("Pi", "Π"), ("Rho", "Ρ"), ("Sigma", "Σ"), ("Tau", "Τ"),
    ("Upsilon", "Υ"), ("Phi", "Φ"), ("Chi", "Χ"), ("Psi", "Ψ"), ("Omega", "Ω"), ("alpha", "α"), ("beta", "β"),
    ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("zeta", "ζ"), ("eta", "η"), ("theta", "θ"), ("iota", "ι"),
    ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"), ("omicron", "ο"), ("pi", "π"), ("rho", "ρ"),
    ("sigmaf", "ς"), ("sigma", "σ"), ("tau", "τ"), ("upsilon", "υ"), ("phi", "φ"), ("chi", "χ"), ("psi", "ψ"),
    ("omega", "ω"), ("ensp", "\u{2002}"), ("emsp", "\u{2003}"), ("thinsp", "\u{2009}"), ("hairsp", "\u{200a}"),
    ("zwnj", "\u{200c}"), ("zwj", "\u{200d}"), ("lrm", "\u{200e}"), ("rlm", "\u{200f}"), ("ndash", "–"), ("mdash", "—"),
    ("horbar", "―"), ("lsquo", "‘"), ("rsquo", "’"), ("sbquo", "‚"), ("ldquo", "“"), ("rdquo", "”"), ("bdquo", "„"),
    ("dagger", "†"), ("Dagger", "‡"), ("bull", "•"), ("hellip", "…"), ("permil", "‰"), ("prime", "′"), ("Prime", "″"),
    ("lsaquo", "‹"), ("rsaquo", "›"), ("oline", "‾"), ("frasl", "⁄"), ("euro", "€"), ("image", "ℑ"), ("weierp", "℘"),
    ("real", "ℜ"), ("trade", "™"), ("alefsym", "ℵ"), ("larr", "←"), ("uarr", "↑"), ("rarr", "→"), ("darr", "↓"),
    ("harr", "↔"), ("crarr", "↵"), ("lArr", "⇐"), ("uArr", "⇑"), ("rArr", "⇒"), ("dArr", "⇓"), ("hArr", "⇔"),
    ("forall", "∀"), ("part", "∂"), ("exist", "∃"), ("empty", "∅"), ("nabla", "∇"), ("isin", "∈"), ("notin", "∉"),
    ("ni", "∋"), ("prod", "∏"), ("sum", "∑"), ("minus", "−"), ("lowast", "∗"), ("radic", "√"), ("prop", "∝"),
    ("infin", "∞"), ("ang", "∠"), ("and", "∧"), ("or", "∨"), ("cap", "∩"), ("cup", "∪"), ("int", "∫"), ("there4", "∴"),
    ("sim", "∼"), ("cong", "≅"), ("asymp", "≈"), ("ne", "≠"), ("equiv", "≡"), ("le", "≤"), ("ge", "≥"), ("sub", "⊂"),
    ("sup", "⊃"), ("nsub", "⊄"), ("sube", "⊆"), ("supe", "⊇"), ("oplus", "⊕"), ("otimes", "⊗"), ("perp", "⊥"),
    ("sdot", "⋅"), ("lceil", "⌈"), ("rceil", "⌉"), ("lfloor", "⌊"), ("rfloor", "⌋"), ("lang", "⟨"), ("rang", "⟩"),
    ("loz", "◊"), ("spades", "♠"), ("clubs", "♣"), ("hearts", "♥"), ("diams", "♦"), ("check", "✓"), ("cross", "✗"),
    ("star", "☆"), ("starf", "★"), ("phone", "☎"), ("lbrace", "{"), ("rbrace", "}"), ("lbrack", "["), ("lsqb", "["),
    ("rbrack", "]"), ("rsqb", "]"), ("lpar", "("), ("rpar", ")"), ("colon", ":"), ("semi", ";"), ("comma", ","),
    ("period", "."), ("excl", "!"), ("quest", "?"), ("num", "#"), ("dollar", "$"), ("percnt", "%"), ("ast", "*"),
    ("plus", "+"), ("equals", "="), ("sol", "/"), ("bsol", "\\"), ("lowbar", "_"), ("grave", "`"), ("verbar", "|"),
    ("vert", "|"), ("commat", "@"), ("Tab", "\t"), ("NewLine", "\n"), ("nbhy", "\u{2011}"), ("caron", "ˇ"),
];

/// What bytes 0x80..0x9F mean on the pages that write them as `&#150;`: Windows-1252.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“',
    '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// Replaces the character references in `text`. In an attribute, `&copy=1` stays as it is:
/// that is part of an address and not a sign.
pub fn decode(text: &str, in_attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match reference(rest, in_attribute) {
            Some((value, used)) => {
                out.push_str(&value);
                rest = &rest[used..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The reference at the start of `text`, and how many bytes it takes up.
fn reference(text: &str, in_attribute: bool) -> Option<(String, usize)> {
    let body = &text[1..];
    if let Some(number) = body.strip_prefix('#') {
        let (digits, radix, skipped) = match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16, 3),
            None => (number, 10, 2),
        };
        let count = digits.bytes().take_while(|b| (*b as char).is_digit(radix)).count();
        if count == 0 {
            return None;
        }
        let semicolon = digits[count..].starts_with(';') as usize;
        let c = match u32::from_str_radix(&digits[..count], radix) {
            Ok(n @ 0x80..=0x9f) => WINDOWS_1252[n as usize - 0x80],
            Ok(0) | Err(_) => '\u{fffd}',
            Ok(n) => char::from_u32(n).unwrap_or('\u{fffd}'),
        };
        return Some((c.to_string(), skipped + count + semicolon));
    }
    let count = body.bytes().take(32).take_while(u8::is_ascii_alphanumeric).count();
    let name = &body[..count];
    if body[count..].starts_with(';') {
        let found = LEGACY.iter().chain(STRICT).find(|(n, _)| *n == name);
        if let Some((_, value)) = found {
            return Some((value.to_string(), count + 2));
        }
    }
    // The longest name this begins with, so that "&notit" gives "¬it".
    let (known, value) = LEGACY.iter().filter(|(n, _)| name.starts_with(n)).max_by_key(|(n, _)| n.len())?;
    let next = body[known.len()..].bytes().next();
    if in_attribute && next.is_some_and(|b| b == b'=' || b.is_ascii_alphanumeric()) {
        return None;
    }
    Some((value.to_string(), known.len() + 1))
}
