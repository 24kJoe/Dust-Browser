//! `Date`, with its own calendar.

use super::{class, methods};
use crate::heap::*;
use crate::names::n;
use crate::vm::{Args, Res, Vm};

const DAY: f64 = 86_400_000.0;
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Days since 1970 of a day in the calendar; months may be out of range.
fn days(year: f64, month: f64, day: f64) -> f64 {
    let year = year + (month / 12.0).floor();
    let month = month.rem_euclid(12.0);
    // Years begin in March here, so that leap days come last.
    let y = if month < 2.0 { year - 1.0 } else { year };
    let era = (y / 400.0).floor();
    let of_era = y - era * 400.0;
    let of_year = ((153.0 * ((month + 10.0) % 12.0) + 2.0) / 5.0).floor();
    era * 146097.0 + of_era * 365.0 + (of_era / 4.0).floor() - (of_era / 100.0).floor() + of_year + day - 1.0 - 719468.0
}

/// Year, month, day, hours, minutes, seconds, milliseconds and the day of the week.
fn parts(time: f64) -> [f64; 8] {
    let day = (time / DAY).floor();
    let ms = time - day * DAY;
    let z = day + 719468.0;
    let era = (z / 146097.0).floor();
    let of_era = z - era * 146097.0;
    let y = ((of_era - (of_era / 1460.0).floor() + (of_era / 36524.0).floor() - (of_era / 146096.0).floor()) / 365.0).floor();
    let of_year = of_era - (365.0 * y + (y / 4.0).floor() - (y / 100.0).floor());
    let m = ((5.0 * of_year + 2.0) / 153.0).floor();
    let d = of_year - ((153.0 * m + 2.0) / 5.0).floor() + 1.0;
    let month = if m < 10.0 { m + 2.0 } else { m - 10.0 };
    let year = y + era * 400.0 + (month < 2.0) as u8 as f64;
    [year, month, d, (ms / 3_600_000.0).floor(), (ms / 60_000.0).floor() % 60.0, (ms / 1000.0).floor() % 60.0, ms % 1000.0, (day + 4.0).rem_euclid(7.0)]
}

fn time(p: &[f64; 8]) -> f64 {
    if p[..7].iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    days(p[0].trunc(), p[1].trunc(), 1.0) * DAY + (p[2].trunc() - 1.0) * DAY + p[3].trunc() * 3_600_000.0 + p[4].trunc() * 60_000.0 + p[5].trunc() * 1000.0 + p[6].trunc()
}

fn clip(t: f64) -> f64 {
    if t.abs() <= 8.64e15 { t.trunc() + 0.0 } else { f64::NAN }
}

fn to_local(vm: &Vm, t: f64) -> f64 {
    t + (vm.env.offset)(t) * 60_000.0
}

fn to_utc(vm: &Vm, t: f64) -> f64 {
    if !t.is_finite() {
        return f64::NAN;
    }
    let guess = t - (vm.env.offset)(t) * 60_000.0;
    t - (vm.env.offset)(guess) * 60_000.0
}

/// The form of the standard first, then more or less anything that people write.
fn read(vm: &Vm, text: &str) -> f64 {
    standard(vm, text).unwrap_or_else(|| free(vm, text).unwrap_or(f64::NAN))
}

fn standard(vm: &Vm, text: &str) -> Option<f64> {
    let b = text.as_bytes();
    let mut at = 0;
    let digits = |at: &mut usize, count: usize| -> Option<f64> {
        let part = b.get(*at..*at + count)?;
        *at += count;
        part.iter().all(u8::is_ascii_digit).then(|| part.iter().fold(0.0, |n, d| n * 10.0 + (d - 48) as f64))
    };
    let mut p = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    p[0] = match b.first()? {
        b'+' => {
            at = 1;
            digits(&mut at, 6)?
        }
        b'-' => {
            at = 1;
            -digits(&mut at, 6)?
        }
        _ => digits(&mut at, 4)?,
    };
    for part in &mut p[1..3] {
        if b.get(at) == Some(&b'-') {
            at += 1;
            *part = digits(&mut at, 2)?;
        } else {
            break;
        }
    }
    if at >= 7 {
        p[1] -= 1.0;
    }
    if !(0.0..12.0).contains(&p[1]) || !(1.0..32.0).contains(&p[2]) {
        return None;
    }
    if at == b.len() {
        return Some(time(&p));
    }
    if !matches!(b[at], b'T' | b't' | b' ') {
        return None;
    }
    at += 1;
    p[3] = digits(&mut at, 2)?;
    if b.get(at) != Some(&b':') {
        return None;
    }
    at += 1;
    p[4] = digits(&mut at, 2)?;
    if b.get(at) == Some(&b':') {
        at += 1;
        p[5] = digits(&mut at, 2)?;
        if matches!(b.get(at), Some(b'.' | b',')) {
            at += 1;
            let start = at;
            while b.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            p[6] = (format!("0.{}", &text[start..at]).parse::<f64>().ok()? * 1000.0 + 1e-6).floor();
        }
    }
    if p[3] > 24.0 || p[4] > 59.0 || p[5] > 59.0 {
        return None;
    }
    let t = time(&p);
    match b.get(at) {
        None => Some(to_utc(vm, t)),
        Some(b'Z' | b'z') if at + 1 == b.len() => Some(t),
        Some(sign @ (b'+' | b'-')) => {
            at += 1;
            let hours = digits(&mut at, 2)?;
            at += (b.get(at) == Some(&b':')) as usize;
            let minutes = digits(&mut at, 2)?;
            let ahead = (hours * 60.0 + minutes) * 60_000.0;
            (at == b.len()).then_some(if *sign == b'+' { t - ahead } else { t + ahead })
        }
        _ => None,
    }
}

fn free(vm: &Vm, text: &str) -> Option<f64> {
    let mut p = [f64::NAN, f64::NAN, f64::NAN, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut zone = None;
    let mut afternoon = None;
    let mut numbers = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '(' {
            rest = rest.split_once(')').map_or("", |r| r.1);
        } else if c.is_ascii_digit() {
            let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            let n: f64 = rest[..end].parse().ok()?;
            rest = &rest[end..];
            if let Some(more) = rest.strip_prefix(':') {
                p[3] = n;
                rest = more;
                for part in 4..6 {
                    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                    p[part] = rest[..end].parse().ok()?;
                    rest = &rest[end..];
                    match rest.strip_prefix(':') {
                        Some(more) if part == 4 => rest = more,
                        _ => break,
                    }
                }
                if let Some(more) = rest.strip_prefix('.') {
                    rest = more.trim_start_matches(|c: char| c.is_ascii_digit());
                }
            } else {
                numbers.push((n, end));
            }
        } else if c.is_alphabetic() {
            let end = rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len());
            let word = rest[..end].to_ascii_lowercase();
            rest = &rest[end..];
            match word.as_str() {
                "am" => afternoon = Some(false),
                "pm" => afternoon = Some(true),
                "z" | "gmt" | "utc" | "ut" => zone = Some(0.0),
                "est" => zone = Some(-300.0),
                "edt" | "ast" => zone = Some(-240.0),
                "cst" | "mdt" => zone = Some(-360.0),
                "cdt" => zone = Some(-300.0),
                "mst" | "pdt" => zone = Some(-420.0),
                "pst" => zone = Some(-480.0),
                "t" | "at" | "of" | "th" | "st" | "nd" | "rd" => {}
                _ => {
                    let start = word.get(..3)?;
                    if let Some(m) = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(start)) {
                        p[1] = m as f64;
                    } else if !DAYS.iter().any(|d| d.eq_ignore_ascii_case(start)) {
                        return None;
                    }
                }
            }
        } else if (c == '+' || c == '-') && (zone.is_some() || p[3] + p[4] > 0.0 || numbers.len() >= 3) {
            let digits: String = rest[1..].chars().take_while(|c| c.is_ascii_digit() || *c == ':').collect();
            rest = &rest[1 + digits.len()..];
            let digits = digits.replace(':', "");
            let n: f64 = digits.parse().ok()?;
            let minutes = if digits.len() <= 2 { n * 60.0 } else { (n / 100.0).floor() * 60.0 + n % 100.0 };
            zone = Some(if c == '+' { minutes } else { -minutes });
        } else {
            rest = &rest[c.len_utf8()..];
        }
    }
    let mut numbers = numbers.into_iter();
    if p[1].is_nan() {
        let (first, len) = numbers.next()?;
        if len >= 3 {
            p[0] = first;
            p[1] = numbers.next()?.0 - 1.0;
        } else {
            p[1] = first - 1.0;
        }
        p[2] = numbers.next().map_or(1.0, |n| n.0);
    }
    for (n, len) in numbers {
        if len < 3 && p[2].is_nan() {
            p[2] = n;
        } else if p[0].is_nan() {
            p[0] = if len > 2 { n } else if n < 50.0 { n + 2000.0 } else { n + 1900.0 };
        }
    }
    if p[2].is_nan() {
        p[2] = 1.0;
    }
    if p[0].is_nan() {
        p[0] = 2001.0;
    }
    match afternoon {
        Some(true) if p[3] < 12.0 => p[3] += 12.0,
        Some(false) if p[3] == 12.0 => p[3] = 0.0,
        _ => {}
    }
    if !(0.0..12.0).contains(&p[1]) || !(1.0..32.0).contains(&p[2]) || p[3] > 24.0 || p[4] > 59.0 {
        return None;
    }
    let t = time(&p);
    Some(match zone {
        Some(minutes) => t - minutes * 60_000.0,
        None => to_utc(vm, t),
    })
}

fn year_text(year: f64) -> String {
    if year < 0.0 { format!("-{:06}", -year) } else { format!("{year:04}") }
}

fn iso(t: f64) -> String {
    let p = parts(t);
    let year = if (0.0..10000.0).contains(&p[0]) { format!("{:04}", p[0]) } else { format!("{}{:06}", if p[0] < 0.0 { '-' } else { '+' }, p[0].abs()) };
    format!("{year}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", p[1] + 1.0, p[2], p[3], p[4], p[5], p[6])
}

fn day_text(p: &[f64; 8]) -> String {
    format!("{} {} {:02} {}", DAYS[p[7] as usize], MONTHS[p[1] as usize], p[2], year_text(p[0]))
}

fn time_text(vm: &Vm, t: f64, p: &[f64; 8]) -> String {
    let offset = (vm.env.offset)(t);
    let (sign, o) = (if offset < 0.0 { '-' } else { '+' }, offset.abs());
    format!("{:02}:{:02}:{:02} GMT{sign}{:02}{:02} ({})", p[3], p[4], p[5], (o / 60.0).floor(), o % 60.0, vm.env.time_zone)
}

fn full_text(vm: &Vm, t: f64) -> String {
    if t.is_nan() {
        return "Invalid Date".into();
    }
    let p = parts(to_local(vm, t));
    format!("{} {}", day_text(&p), time_text(vm, t, &p))
}

fn this(vm: &mut Vm, a: &Args) -> Res<f64> {
    match a.this.as_obj().map(|o| &vm.obj(o).kind) {
        Some(Kind::Date(t)) => Ok(*t),
        _ => Err(vm.type_error("this is not a Date object.")),
    }
}

fn get(vm: &mut Vm, a: &Args, part: usize, utc: bool) -> Res {
    let t = this(vm, a)?;
    if t.is_nan() {
        return Ok(Value::Num(t));
    }
    Ok(Value::Num(parts(if utc { t } else { to_local(vm, t) })[part]))
}

/// Sets some parts one after the other; more arguments are for the smaller ones.
fn set(vm: &mut Vm, a: &Args, part: usize, last: usize, utc: bool) -> Res {
    let mut t = this(vm, a)?;
    let mut values = Vec::new();
    for i in 0..a.count.clamp(1, last - part + 1) {
        values.push(vm.to_number(&a.get(vm, i))?);
    }
    if t.is_nan() {
        // Only a year can make it valid again.
        if part != 0 {
            return Ok(Value::Num(t));
        }
        t = 0.0;
    } else if !utc {
        t = to_local(vm, t);
    }
    let mut p = parts(t);
    for (i, v) in values.into_iter().enumerate() {
        p[part + i] = v;
    }
    let t = time(&p);
    let t = clip(if utc { t } else { to_utc(vm, t) });
    if let Value::Obj(o) = a.this {
        vm.obj_mut(o).kind = Kind::Date(t);
    }
    Ok(Value::Num(t))
}

fn from_parts(vm: &mut Vm, a: &Args) -> Res<f64> {
    let mut p = [f64::NAN, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    for (i, part) in p.iter_mut().enumerate().take(a.count.min(7)) {
        *part = vm.to_number(&a.get(vm, i))?;
    }
    if (0.0..100.0).contains(&p[0].trunc()) {
        p[0] = p[0].trunc() + 1900.0;
    }
    Ok(time(&p))
}

pub fn install(vm: &mut Vm) {
    let proto = vm.protos.date;
    let c = class(vm, "Date", 7, proto, |vm, a| {
        let now = (vm.env.now)().floor();
        let Some(new_target) = a.new_target.clone() else { return Ok(full_text(vm, now).into()) };
        let t = match a.count {
            0 => now,
            1 => {
                let v = a.get(vm, 0);
                if let Some(Kind::Date(t)) = v.as_obj().map(|o| &vm.obj(o).kind) {
                    *t
                } else {
                    match vm.to_primitive(&v, "default")? {
                        Value::Str(s) => clip(read(vm, s.to_string().trim())),
                        v => clip(vm.to_number(&v)?),
                    }
                }
            }
            _ => {
                let t = from_parts(vm, a)?;
                clip(to_utc(vm, t))
            }
        };
        let proto = vm.proto_for(&new_target, vm.protos.date)?;
        Ok(vm.heap.alloc(Some(proto), Kind::Date(t)).into())
    });
    methods(vm, c, &[
        ("now", 0, |vm, _| Ok(Value::Num((vm.env.now)().floor()))),
        ("parse", 1, |vm, a| {
            let text = vm.to_text(&a.get(vm, 0))?;
            Ok(Value::Num(clip(read(vm, text.trim()))))
        }),
        ("UTC", 7, |vm, a| Ok(Value::Num(clip(from_parts(vm, a)?)))),
    ]);
    macro_rules! parts {
        ($($name:literal $utc:literal $set:literal $set_utc:literal $part:literal $last:literal),*) => {
            methods(vm, proto, &[$(
                ($name, 0, |vm, a| get(vm, a, $part, false)),
                ($utc, 0, |vm, a| get(vm, a, $part, true)),
                ($set, $last - $part + 1, |vm, a| set(vm, a, $part, $last, false)),
                ($set_utc, $last - $part + 1, |vm, a| set(vm, a, $part, $last, true)),
            )*]);
        };
    }
    parts!(
        "getFullYear" "getUTCFullYear" "setFullYear" "setUTCFullYear" 0 2,
        "getMonth" "getUTCMonth" "setMonth" "setUTCMonth" 1 2,
        "getDate" "getUTCDate" "setDate" "setUTCDate" 2 2,
        "getHours" "getUTCHours" "setHours" "setUTCHours" 3 6,
        "getMinutes" "getUTCMinutes" "setMinutes" "setUTCMinutes" 4 6,
        "getSeconds" "getUTCSeconds" "setSeconds" "setUTCSeconds" 5 6,
        "getMilliseconds" "getUTCMilliseconds" "setMilliseconds" "setUTCMilliseconds" 6 6
    );
    methods(vm, proto, &[
        ("getDay", 0, |vm, a| get(vm, a, 7, false)),
        ("getUTCDay", 0, |vm, a| get(vm, a, 7, true)),
        ("getYear", 0, |vm, a| get(vm, a, 0, false).map(|v| if let Value::Num(y) = v { Value::Num(y - 1900.0) } else { v })),
        ("getTime", 0, |vm, a| this(vm, a).map(Value::Num)),
        ("valueOf", 0, |vm, a| this(vm, a).map(Value::Num)),
        ("setTime", 1, |vm, a| {
            this(vm, a)?;
            let t = clip(vm.to_number(&a.get(vm, 0))?);
            if let Value::Obj(o) = a.this {
                vm.obj_mut(o).kind = Kind::Date(t);
            }
            Ok(Value::Num(t))
        }),
        ("getTimezoneOffset", 0, |vm, a| {
            let t = this(vm, a)?;
            Ok(Value::Num(if t.is_nan() { t } else { 0.0 - (vm.env.offset)(t) }))
        }),
        ("toISOString", 0, |vm, a| {
            let t = this(vm, a)?;
            if t.is_nan() { Err(vm.range_error("Invalid time value")) } else { Ok(iso(t).into()) }
        }),
        ("toJSON", 1, |vm, a| {
            if let Value::Num(v) = vm.to_primitive(&a.this, "number")? {
                if !v.is_finite() {
                    return Ok(Value::Null);
                }
            }
            let key = vm.key("toISOString");
            vm.call_method(&a.this, key, &[])
        }),
        ("toString", 0, |vm, a| {
            let t = this(vm, a)?;
            Ok(full_text(vm, t).into())
        }),
        ("toDateString", 0, |vm, a| {
            let t = this(vm, a)?;
            Ok(if t.is_nan() { "Invalid Date".into() } else { day_text(&parts(to_local(vm, t))).into() })
        }),
        ("toTimeString", 0, |vm, a| {
            let t = this(vm, a)?;
            Ok(if t.is_nan() { "Invalid Date".into() } else { time_text(vm, t, &parts(to_local(vm, t))).into() })
        }),
        ("toUTCString", 0, |vm, a| {
            let t = this(vm, a)?;
            if t.is_nan() {
                return Ok("Invalid Date".into());
            }
            let p = parts(t);
            Ok(format!("{}, {:02} {} {} {:02}:{:02}:{:02} GMT", DAYS[p[7] as usize], p[2], MONTHS[p[1] as usize], year_text(p[0]), p[3], p[4], p[5]).into())
        }),
    ]);
    let (old, new) = (vm.key("toGMTString"), vm.key("toUTCString"));
    let f = vm.obj(proto).props.get(new).map(|(v, _)| v.clone()).unwrap();
    vm.put(proto, old, f, HIDDEN);
    let f = vm.native(n::sym_to_primitive, 1, |vm, a| {
        let Value::Obj(o) = a.this else { return Err(vm.type_error("this is not an object")) };
        let number = matches!(a.get(vm, 0), Value::Str(s) if s.to_string() == "number");
        for key in if number { [n::value_of, n::to_string] } else { [n::to_string, n::value_of] } {
            let f = vm.get_obj(o, key)?;
            if vm.is_callable(&f) {
                let v = vm.call(&f, &a.this, &[])?;
                if !matches!(v, Value::Obj(_)) {
                    return Ok(v);
                }
            }
        }
        Err(vm.type_error("Cannot convert object to primitive value"))
    });
    vm.put(proto, n::sym_to_primitive, f.into(), CHANGEABLE);
}
