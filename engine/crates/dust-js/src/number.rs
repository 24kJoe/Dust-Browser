//! Numbers as text and back, exactly as the language wants them.

/// The shortest digits that mean this number, and where the point is: 0.digits × 10^point.
fn digits(value: f64) -> (String, i32) {
    let text = format!("{value:e}");
    let (digits, exponent) = text.split_once('e').unwrap();
    (digits.replace('.', ""), exponent.parse::<i32>().unwrap() + 1)
}

pub fn to_text(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return (value as i64).to_string();
    }
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let (digits, point) = digits(value.abs());
    let len = digits.len() as i32;
    let body = if len <= point && point <= 21 {
        format!("{digits}{}", "0".repeat((point - len) as usize))
    } else if 0 < point && point <= 21 {
        format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
    } else if -6 < point && point <= 0 {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else {
        scientific(&digits, point - 1)
    };
    format!("{sign}{body}")
}

fn scientific(digits: &str, exponent: i32) -> String {
    let (first, rest) = digits.split_at(1);
    let dot = if rest.is_empty() { "" } else { "." };
    format!("{first}{dot}{rest}e{}{}", if exponent < 0 { '-' } else { '+' }, exponent.abs())
}

/// Rounds half up, unlike Rust, which rounds half to even.
fn rounded(value: f64, places: usize) -> String {
    let exact = format!("{value:.*}", places + 1100);
    let cut = exact.len() - 1100;
    let up = exact.as_bytes()[cut] >= b'5';
    let mut kept: Vec<u8> = exact.as_bytes()[..cut].to_vec();
    if kept.last() == Some(&b'.') {
        kept.pop();
    }
    if up {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            match kept[i] {
                b'.' => {}
                b'9' => kept[i] = b'0',
                _ => {
                    kept[i] += 1;
                    break;
                }
            }
        }
    }
    String::from_utf8(kept).unwrap()
}

pub fn to_fixed(value: f64, places: usize) -> String {
    if !value.is_finite() || value.abs() >= 1e21 {
        return to_text(value);
    }
    let text = rounded(value.abs(), places);
    let zero = text.bytes().all(|b| matches!(b, b'0' | b'.'));
    if value < 0.0 && !(zero && value == 0.0) { format!("-{text}") } else { text }
}

/// As many digits as asked for, and the exponent.
fn with_digits(value: f64, count: usize) -> (String, i32) {
    if value == 0.0 {
        return ("0".repeat(count), 0);
    }
    let mut exponent = digits(value).1 - 1;
    // All digits there are, cut off by hand.
    let exact = format!("{value:.1100}").replace('.', "");
    let exact = exact.trim_start_matches('0');
    let mut kept: Vec<u8> = exact.bytes().chain(std::iter::repeat(b'0')).take(count).collect();
    if exact.as_bytes().get(count).is_some_and(|&b| b >= b'5') {
        let mut i = count;
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                kept.pop();
                exponent += 1;
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    (String::from_utf8(kept).unwrap(), exponent)
}

pub fn to_exponential(value: f64, places: Option<usize>) -> String {
    let sign = if value < 0.0 { "-" } else { "" };
    let (digits, exponent) = match places {
        Some(places) => with_digits(value.abs(), places + 1),
        None if value == 0.0 => ("0".into(), 0),
        None => {
            let (d, point) = digits(value.abs());
            (d, point - 1)
        }
    };
    format!("{sign}{}", scientific(&digits, exponent))
}

pub fn to_precision(value: f64, count: usize) -> String {
    let sign = if value < 0.0 { "-" } else { "" };
    let (digits, exponent) = with_digits(value.abs(), count);
    let body = if exponent < -6 || exponent >= count as i32 {
        scientific(&digits, exponent)
    } else if exponent < 0 {
        format!("0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    } else if exponent as usize + 1 == count {
        digits
    } else {
        format!("{}.{}", &digits[..exponent as usize + 1], &digits[exponent as usize + 1..])
    };
    format!("{sign}{body}")
}

pub fn to_radix(value: f64, radix: u32) -> String {
    if radix == 10 || !value.is_finite() {
        return to_text(value);
    }
    let digit = |d: u32| char::from_digit(d, radix).unwrap();
    let mut whole = value.abs().trunc();
    let mut part = value.abs() - whole;
    let mut out = Vec::new();
    while whole >= 1.0 {
        out.push(digit((whole % radix as f64) as u32));
        whole = (whole / radix as f64).trunc();
    }
    if out.is_empty() {
        out.push('0');
    }
    if value < 0.0 {
        out.push('-');
    }
    let mut out: String = out.into_iter().rev().collect();
    if part > 0.0 {
        out.push('.');
        // As many as it takes to tell it from its neighbours.
        let mut delta = (0.5 * (f64::from_bits(value.abs().to_bits() + 1) - value.abs())).max(f64::MIN_POSITIVE);
        loop {
            part *= radix as f64;
            delta *= radix as f64;
            let d = part.trunc();
            part -= d;
            if part > 0.5 && part + delta > 1.0 && d as u32 + 1 < radix {
                out.push(digit(d as u32 + 1));
                break;
            }
            out.push(digit(d as u32));
            if part < delta {
                break;
            }
        }
    }
    out
}

/// What `Number("…")` makes of a text.
pub fn from_text(text: &str) -> f64 {
    let text = text.trim_matches(crate::scan::is_space);
    if text.is_empty() {
        return 0.0;
    }
    if let Some((prefix, rest)) = text.split_at_checked(2) {
        let radix = match prefix {
            "0x" | "0X" => 16,
            "0o" | "0O" => 8,
            "0b" | "0B" => 2,
            _ => 10,
        };
        if radix != 10 {
            let fine = !rest.is_empty() && rest.chars().all(|c| c.is_digit(radix));
            return if fine { crate::scan::from_digits(rest, radix) } else { f64::NAN };
        }
    }
    let end = decimal_end(text);
    if end == text.len() { parse(text) } else { f64::NAN }
}

fn parse(text: &str) -> f64 {
    match text.trim_start_matches(['+', '-']) {
        "Infinity" => if text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY },
        _ => text.parse().unwrap_or(f64::NAN),
    }
}

/// How much of a text is a decimal number.
fn decimal_end(text: &str) -> usize {
    let b = text.as_bytes();
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let start = matches!(b.first(), Some(b'+' | b'-')) as usize;
    if text[start..].starts_with("Infinity") {
        return start + 8;
    }
    let mut end = digits(start);
    let mut any = end > start;
    if b.get(end) == Some(&b'.') {
        let after = digits(end + 1);
        any |= after > end + 1;
        if any {
            end = after;
        }
    }
    if !any {
        return 0;
    }
    if matches!(b.get(end), Some(b'e' | b'E')) {
        let from = end + 1 + matches!(b.get(end + 1), Some(b'+' | b'-')) as usize;
        let after = digits(from);
        if after > from {
            end = after;
        }
    }
    end
}

/// `parseFloat`
pub fn parse_float(text: &str) -> f64 {
    let text = text.trim_start_matches(crate::scan::is_space);
    match decimal_end(text) {
        0 => f64::NAN,
        end => parse(&text[..end]),
    }
}

/// `parseInt`
pub fn parse_int(text: &str, radix: i32) -> f64 {
    let text = text.trim_start_matches(crate::scan::is_space);
    let (negative, mut text) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let mut radix = radix;
    if (radix == 0 || radix == 16) && (text.starts_with("0x") || text.starts_with("0X")) {
        text = &text[2..];
        radix = 16;
    }
    if radix == 0 {
        radix = 10;
    }
    if !(2..=36).contains(&radix) {
        return f64::NAN;
    }
    let end = text.find(|c: char| !c.is_digit(radix as u32)).unwrap_or(text.len());
    if end == 0 {
        return f64::NAN;
    }
    let value = if radix == 10 { text[..end].parse().unwrap_or(f64::NAN) } else { crate::scan::from_digits(&text[..end], radix as u32) };
    if negative { -value } else { value }
}

pub fn to_int32(value: f64) -> i32 {
    to_uint32(value) as i32
}

pub fn to_uint32(value: f64) -> u32 {
    if value.abs() < 9e15 {
        return value as i64 as u32;
    }
    if !value.is_finite() {
        return 0;
    }
    value.trunc().rem_euclid(4294967296.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_text() {
        for (value, expected) in [
            (0.0, "0"), (-0.0, "0"), (1.5, "1.5"), (0.1 + 0.2, "0.30000000000000004"), (1e21, "1e+21"), (123456789012345680000.0, "123456789012345680000"),
            (1e-7, "1e-7"), (0.000001, "0.000001"), (-1.5e300, "-1.5e+300"), (f64::MAX, "1.7976931348623157e+308"), (5e-324, "5e-324"), (4294967296.0, "4294967296"),
        ] {
            assert_eq!(to_text(value), expected);
        }
    }

    #[test]
    fn rounding() {
        assert_eq!((to_fixed(0.5, 0), to_fixed(2.5, 0), to_fixed(1.005, 2), to_fixed(-1.45, 1), to_fixed(999.99, 1)), ("1".into(), "3".into(), "1.00".into(), "-1.4".into(), "1000.0".into()));
        assert_eq!((to_precision(123.456, 4), to_precision(0.00001, 1), to_precision(1e21, 3), to_precision(99.99, 3)), ("123.5".into(), "0.00001".into(), "1.00e+21".into(), "100".into()));
        assert_eq!((to_exponential(12345.0, Some(2)), to_exponential(0.0, None)), ("1.23e+4".into(), "0e+0".into()));
        assert_eq!((to_radix(255.0, 16), to_radix(-0.5, 2), to_radix(0.1, 3).len() > 10), ("ff".into(), "-0.1".into(), true));
    }

    #[test]
    fn from_texts() {
        for (text, expected) in [("", 0.0), (" 12 ", 12.0), ("0x1F", 31.0), (".5", 0.5), ("5.", 5.0), ("-Infinity", f64::NEG_INFINITY), ("1e3", 1000.0)] {
            assert_eq!(from_text(text), expected, "{text}");
        }
        assert!(["1x", ".", "inf", "nan", "1e", "0x", "--1"].iter().all(|t| from_text(t).is_nan()));
        assert_eq!((parse_float("3.14abc"), parse_int("12px", 10), parse_int("0x1f", 0), parse_int("-101", 2)), (3.14, 12.0, 31.0, -5.0));
        assert_eq!((to_int32(4294967295.0), to_int32(-1.9), to_uint32(1e20)), (-1, -1, 1661992960));
    }
}
