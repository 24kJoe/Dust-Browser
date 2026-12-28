//! `String`, and addresses as text.

use super::{class, iterator, method, methods};
use crate::heap::*;
use crate::names::{Key, n};
use crate::regex::substitute;
use crate::scan::{is_line_end, is_space};
use crate::string::JsStr;
use crate::vm::{Args, Res, Vm};

fn this(vm: &mut Vm, a: &Args) -> Res<JsStr> {
    if a.this.is_nothing() {
        return Err(vm.type_error("String.prototype method called on null or undefined"));
    }
    vm.to_str(&a.this)
}

fn argument(vm: &mut Vm, a: &Args, i: usize) -> Res<JsStr> {
    vm.to_str(&a.get(vm, i))
}

fn is_blank(u: u16) -> bool {
    char::from_u32(u as u32).is_some_and(|c| is_space(c) || is_line_end(c))
}

fn trim(vm: &mut Vm, a: &Args, start: bool, end: bool) -> Res {
    let s = this(vm, a)?;
    let units = s.units();
    let from = if start { units.iter().position(|&u| !is_blank(u)).unwrap_or(units.len()) } else { 0 };
    let to = if end { units.iter().rposition(|&u| !is_blank(u)).map_or(from, |i| i + 1) } else { units.len() };
    Ok(s.slice(from, to.max(from)).into())
}

fn pad(vm: &mut Vm, a: &Args, before: bool) -> Res {
    let s = this(vm, a)?;
    let length = vm.to_length(&a.get(vm, 0))?;
    let with = a.get(vm, 1);
    let with = if with.is_undefined() { " ".into() } else { vm.to_str(&with)? };
    if length <= s.len() || with.is_empty() {
        return Ok(s.into());
    }
    if length > crate::string::MAX_LENGTH {
        return Err(vm.range_error("Invalid string length"));
    }
    let fill = JsStr::new(with.units().iter().copied().cycle().take(length - s.len()).collect());
    Ok(if before { vm.join(&fill, &s)? } else { vm.join(&s, &fill)? }.into())
}

fn change(vm: &mut Vm, a: &Args, f: impl Fn(&str) -> String) -> Res {
    let s = this(vm, a)?;
    let units = s.units();
    if units.iter().all(|&u| u < 128) {
        return Ok(f(&s.to_string()).into());
    }
    // Lone halves of pairs stay as they are.
    let mut out = Vec::with_capacity(units.len());
    let mut part = String::new();
    for c in char::decode_utf16(units.iter().copied()) {
        match c {
            Ok(c) => part.push(c),
            Err(e) => {
                out.extend(f(&part).encode_utf16());
                part.clear();
                out.push(e.unpaired_surrogate());
            }
        }
    }
    out.extend(f(&part).encode_utf16());
    Ok(JsStr::new(out).into())
}

fn code_point(units: &[u16], i: usize) -> Option<u32> {
    let first = *units.get(i)? as u32;
    if (0xd800..0xdc00).contains(&first) {
        if let Some(&second @ 0xdc00..=0xdfff) = units.get(i + 1) {
            return Some(0x10000 + ((first - 0xd800) << 10) + (second as u32 - 0xdc00));
        }
    }
    Some(first)
}

/// Whether an expression is given where only text will do.
fn no_regex(vm: &mut Vm, a: &Args) -> Res<JsStr> {
    if let Value::Obj(o) = a.get(vm, 0) {
        if matches!(vm.obj(o).kind, Kind::Regex(_)) {
            return Err(vm.type_error("First argument must not be a regular expression"));
        }
    }
    argument(vm, a, 0)
}

/// Lets an argument such as an expression do the work itself.
fn pass_on(vm: &mut Vm, a: &Args, key: Key) -> Res<Option<Value>> {
    if a.this.is_nothing() {
        return Err(vm.type_error("String.prototype method called on null or undefined"));
    }
    let v = a.get(vm, 0);
    if !matches!(v, Value::Obj(_)) {
        return Ok(None);
    }
    let f = vm.get(&v, key)?;
    if f.is_nothing() {
        return Ok(None);
    }
    vm.call(&f, &v, &[a.this.clone(), a.get(vm, 1)]).map(Some)
}

fn replace(vm: &mut Vm, a: &Args, all: bool) -> Res {
    if all {
        if let Some(Kind::Regex(r)) = a.get(vm, 0).as_obj().map(|o| &vm.obj(o).kind) {
            if !r.program.global {
                return Err(vm.type_error("replaceAll must be called with a global RegExp"));
            }
        }
    }
    if let Some(v) = pass_on(vm, a, n::sym_replace)? {
        return Ok(v);
    }
    let (s, what, with) = (this(vm, a)?, argument(vm, a, 0)?, a.get(vm, 1));
    let calls = vm.is_callable(&with);
    let template = if calls { "".into() } else { vm.to_str(&with)? };
    let mut out = Vec::new();
    let (mut end, mut from) = (0, 0);
    while let Some(at) = s.find(what.units(), from) {
        out.extend_from_slice(&s.units()[end..at]);
        let to = at + what.len();
        if calls {
            let part = vm.call(&with, &Value::Undefined, &[what.clone().into(), Value::Num(at as f64), s.clone().into()])?;
            out.extend_from_slice(vm.to_str(&part)?.units());
        } else {
            substitute(&mut out, template.units(), &s, &[at, to], &[]);
        }
        if out.len() > crate::string::MAX_LENGTH {
            return Err(vm.range_error("Invalid string length"));
        }
        end = to;
        from = to.max(at + 1);
        if !all {
            break;
        }
    }
    if end == 0 && out.is_empty() {
        return Ok(s.into());
    }
    out.extend_from_slice(&s.units()[end..]);
    Ok(JsStr::new(out).into())
}

fn with_regex(vm: &mut Vm, a: &Args, key: Key, flags: &str) -> Res {
    if let Some(v) = pass_on(vm, a, key)? {
        return Ok(v);
    }
    let s = this(vm, a)?;
    let v = a.get(vm, 0);
    let source = if v.is_undefined() { "".into() } else { vm.to_str(&v)? };
    let r = crate::regex::create(vm, &source, &flags.into(), None)?;
    vm.call_method(&r, key, &[s.into()])
}

/// Keeps some characters and writes the bytes of the others as `%XX`.
fn escape(vm: &mut Vm, a: &Args, keep: &str) -> Res {
    let s = argument(vm, a, 0)?;
    let mut out = String::new();
    for c in char::decode_utf16(s.units().iter().copied()) {
        let Ok(c) = c else { return Err(vm.error(vm.protos.uri_error, "URI malformed")) };
        if c.is_ascii_alphanumeric() || keep.contains(c) {
            out.push(c);
        } else {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| out += &format!("%{b:02X}"));
        }
    }
    Ok(out.into())
}

fn unescape(vm: &mut Vm, a: &Args, leave: &str) -> Res {
    let s = argument(vm, a, 0)?;
    let units = s.units();
    let byte = |i: usize| {
        let digit = |i: usize| units.get(i).and_then(|&u| char::from_u32(u as u32)).and_then(|c| c.to_digit(16));
        (units.get(i) == Some(&37)).then(|| Some((digit(i + 1)? * 16 + digit(i + 2)?) as u8)).flatten()
    };
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        if units[i] != 37 {
            out.push(units[i]);
            i += 1;
            continue;
        }
        let start = i;
        let decoded = byte(i).and_then(|first| {
            let count = match first {
                0..0x80 => 1,
                0xc0..0xe0 => 2,
                0xe0..0xf0 => 3,
                0xf0..0xf8 => 4,
                _ => return None,
            };
            let bytes: Option<Vec<u8>> = (0..count).map(|k| byte(i + k * 3)).collect();
            i += count * 3;
            String::from_utf8(bytes?).ok()
        });
        match decoded {
            Some(text) if leave.contains(&text) => out.extend_from_slice(&units[start..i]),
            Some(text) => out.extend(text.encode_utf16()),
            None => return Err(vm.error(vm.protos.uri_error, "URI malformed")),
        }
    }
    Ok(JsStr::new(out).into())
}

pub fn install(vm: &mut Vm) {
    let p = vm.protos;
    let c = class(vm, "String", 1, p.string, |vm, a| {
        let v = a.get(vm, 0);
        let s = match (&v, &a.new_target) {
            _ if a.count == 0 => "".into(),
            (Value::Sym(_), None) => vm.show(&v).into(),
            _ => vm.to_str(&v)?,
        };
        match &a.new_target {
            None => Ok(s.into()),
            Some(t) => {
                let proto = vm.proto_for(t, vm.protos.string)?;
                Ok(vm.heap.alloc(Some(proto), Kind::Boxed(s.into())).into())
            }
        }
    });
    methods(vm, c, &[
        ("fromCharCode", 1, |vm, a| {
            let mut out = Vec::with_capacity(a.count);
            for i in 0..a.count {
                out.push(crate::number::to_uint32(vm.to_number(&a.get(vm, i))?) as u16);
            }
            Ok(JsStr::new(out).into())
        }),
        ("fromCodePoint", 1, |vm, a| {
            let mut out = Vec::with_capacity(a.count);
            for i in 0..a.count {
                let v = vm.to_number(&a.get(vm, i))?;
                if v.fract() != 0.0 || !(0.0..=1114111.0).contains(&v) {
                    return Err(vm.range_error(&format!("Invalid code point {}", crate::number::to_text(v))));
                }
                crate::scan::push_code(&mut out, v as u32);
            }
            Ok(JsStr::new(out).into())
        }),
        ("raw", 1, |vm, a| {
            let v = a.get(vm, 0);
            let raw = vm.get(&v, n::raw)?;
            let parts = vm.list_from(&raw)?;
            let mut out = JsStr::from("");
            for (i, part) in parts.iter().enumerate() {
                let part = vm.to_str(part)?;
                out = vm.join(&out, &part)?;
                if i + 1 < parts.len() && i + 1 < a.count {
                    let v = argument(vm, a, i + 1)?;
                    out = vm.join(&out, &v)?;
                }
            }
            Ok(out.into())
        }),
    ]);
    fn value(vm: &mut Vm, a: &Args) -> Res {
        match &a.this {
            Value::Str(_) => return Ok(a.this.clone()),
            Value::Obj(o) => {
                if let Kind::Boxed(v @ Value::Str(_)) = &vm.obj(*o).kind {
                    return Ok(v.clone());
                }
            }
            _ => {}
        }
        Err(vm.type_error("The receiver is not a string"))
    }
    methods(vm, p.string, &[
        ("toString", 0, value),
        ("valueOf", 0, value),
        ("charAt", 1, |vm, a| {
            let s = this(vm, a)?;
            let i = vm.to_integer(&a.get(vm, 0))?;
            Ok(if i >= 0.0 && i < s.len() as f64 { s.slice(i as usize, i as usize + 1) } else { "".into() }.into())
        }),
        ("charCodeAt", 1, |vm, a| {
            let s = this(vm, a)?;
            let i = vm.to_integer(&a.get(vm, 0))?;
            Ok(Value::Num(if i >= 0.0 { s.units().get(i as usize).map_or(f64::NAN, |&u| u as f64) } else { f64::NAN }))
        }),
        ("codePointAt", 1, |vm, a| {
            let s = this(vm, a)?;
            let i = vm.to_integer(&a.get(vm, 0))?;
            let c = if i >= 0.0 { code_point(s.units(), i as usize) } else { None };
            Ok(c.map_or(Value::Undefined, |c| Value::Num(c as f64)))
        }),
        ("at", 1, |vm, a| {
            let s = this(vm, a)?;
            let i = vm.to_integer(&a.get(vm, 0))?;
            let i = if i < 0.0 { i + s.len() as f64 } else { i };
            Ok(if i >= 0.0 && i < s.len() as f64 { s.slice(i as usize, i as usize + 1).into() } else { Value::Undefined })
        }),
        ("indexOf", 1, |vm, a| {
            let (s, what) = (this(vm, a)?, argument(vm, a, 0)?);
            let from = vm.to_integer(&a.get(vm, 1))?.clamp(0.0, s.len() as f64) as usize;
            Ok(Value::Num(s.find(what.units(), from).map_or(-1.0, |i| i as f64)))
        }),
        ("lastIndexOf", 1, |vm, a| {
            let (s, what) = (this(vm, a)?, argument(vm, a, 0)?);
            let from = vm.to_number(&a.get(vm, 1))?;
            let from = if from.is_nan() { usize::MAX } else { from.max(0.0) as usize };
            Ok(Value::Num(s.rfind(what.units(), from).map_or(-1.0, |i| i as f64)))
        }),
        ("includes", 1, |vm, a| {
            let (s, what) = (this(vm, a)?, no_regex(vm, a)?);
            let from = vm.to_integer(&a.get(vm, 1))?.clamp(0.0, s.len() as f64) as usize;
            Ok(Value::Bool(s.find(what.units(), from).is_some()))
        }),
        ("startsWith", 1, |vm, a| {
            let (s, what) = (this(vm, a)?, no_regex(vm, a)?);
            let from = vm.to_integer(&a.get(vm, 1))?.clamp(0.0, s.len() as f64) as usize;
            Ok(Value::Bool(s.units()[from..].starts_with(what.units())))
        }),
        ("endsWith", 1, |vm, a| {
            let (s, what) = (this(vm, a)?, no_regex(vm, a)?);
            let to = a.get(vm, 1);
            let to = if to.is_undefined() { s.len() } else { vm.to_integer(&to)?.clamp(0.0, s.len() as f64) as usize };
            Ok(Value::Bool(s.units()[..to].ends_with(what.units())))
        }),
        ("slice", 2, |vm, a| {
            let s = this(vm, a)?;
            let from = vm.to_position(&a.get(vm, 0), s.len(), 0)?;
            let to = vm.to_position(&a.get(vm, 1), s.len(), s.len())?;
            Ok(s.slice(from, to.max(from)).into())
        }),
        ("substring", 2, |vm, a| {
            let s = this(vm, a)?;
            let len = s.len() as f64;
            let from = vm.to_integer(&a.get(vm, 0))?.clamp(0.0, len) as usize;
            let to = a.get(vm, 1);
            let to = if to.is_undefined() { s.len() } else { vm.to_integer(&to)?.clamp(0.0, len) as usize };
            Ok(s.slice(from.min(to), from.max(to)).into())
        }),
        ("substr", 2, |vm, a| {
            let s = this(vm, a)?;
            let from = vm.to_position(&a.get(vm, 0), s.len(), 0)?;
            let count = a.get(vm, 1);
            let left = s.len() - from;
            let count = if count.is_undefined() { left } else { vm.to_integer(&count)?.clamp(0.0, left as f64) as usize };
            Ok(s.slice(from, from + count).into())
        }),
        ("toUpperCase", 0, |vm, a| change(vm, a, str::to_uppercase)),
        ("toLowerCase", 0, |vm, a| change(vm, a, str::to_lowercase)),
        ("toLocaleUpperCase", 0, |vm, a| change(vm, a, str::to_uppercase)),
        ("toLocaleLowerCase", 0, |vm, a| change(vm, a, str::to_lowercase)),
        ("trim", 0, |vm, a| trim(vm, a, true, true)),
        ("trimStart", 0, |vm, a| trim(vm, a, true, false)),
        ("trimEnd", 0, |vm, a| trim(vm, a, false, true)),
        ("padStart", 2, |vm, a| pad(vm, a, true)),
        ("padEnd", 2, |vm, a| pad(vm, a, false)),
        ("repeat", 1, |vm, a| {
            let s = this(vm, a)?;
            let count = vm.to_integer(&a.get(vm, 0))?;
            if count < 0.0 || count.is_infinite() {
                return Err(vm.range_error("Invalid count value"));
            }
            if count * s.len() as f64 > crate::string::MAX_LENGTH as f64 {
                return Err(vm.range_error("Invalid string length"));
            }
            Ok(JsStr::new(s.units().repeat(if s.is_empty() { 0 } else { count as usize })).into())
        }),
        ("concat", 1, |vm, a| {
            let mut s = this(vm, a)?;
            for i in 0..a.count {
                let more = argument(vm, a, i)?;
                s = vm.join(&s, &more)?;
            }
            Ok(s.into())
        }),
        ("split", 2, |vm, a| {
            if let Some(v) = pass_on(vm, a, n::sym_split)? {
                return Ok(v);
            }
            let s = this(vm, a)?;
            let limit = a.get(vm, 1);
            let limit = if limit.is_undefined() { usize::MAX } else { crate::number::to_uint32(vm.to_number(&limit)?) as usize };
            let v = a.get(vm, 0);
            let list = if v.is_undefined() {
                vec![s.into()]
            } else {
                let by = vm.to_str(&v)?;
                let mut out: Vec<Value> = Vec::new();
                if by.is_empty() {
                    vm.check_room(s.len().min(limit) * 100)?;
                    out.extend(s.units().iter().take(limit).map(|&u| Value::Str(JsStr::of(&[u]))));
                } else {
                    let mut from = 0;
                    while let Some(at) = s.find(by.units(), from).filter(|_| out.len() < limit) {
                        vm.check_room(out.len() * 16)?;
                        out.push(s.slice(from, at).into());
                        from = at + by.len();
                    }
                    out.push(s.slice(from, s.len()).into());
                }
                out
            };
            let mut list = list;
            list.truncate(limit);
            vm.heap.bytes += list.len() * 16;
            Ok(vm.array(list).into())
        }),
        ("replace", 2, |vm, a| replace(vm, a, false)),
        ("replaceAll", 2, |vm, a| replace(vm, a, true)),
        ("match", 1, |vm, a| with_regex(vm, a, n::sym_match, "")),
        ("matchAll", 1, |vm, a| {
            if let Some(Kind::Regex(r)) = a.get(vm, 0).as_obj().map(|o| &vm.obj(o).kind) {
                if !r.program.global {
                    return Err(vm.type_error("String.prototype.matchAll called with a non-global RegExp argument"));
                }
            }
            with_regex(vm, a, n::sym_match_all, "g")
        }),
        ("search", 1, |vm, a| with_regex(vm, a, n::sym_search, "")),
        ("localeCompare", 1, |vm, a| {
            let (s, other) = (this(vm, a)?.to_string(), argument(vm, a, 0)?.to_string());
            Ok(Value::Num(compare(&s, &other) as i8 as f64))
        }),
        // Without the tables of Unicode, only what is in one piece already.
        ("normalize", 0, |vm, a| Ok(normalize(&this(vm, a)?, &a.get(vm, 0), vm)?.into())),
        ("isWellFormed", 0, |vm, a| {
            let s = this(vm, a)?;
            Ok(Value::Bool(char::decode_utf16(s.units().iter().copied()).all(|c| c.is_ok())))
        }),
        ("toWellFormed", 0, |vm, a| Ok(this(vm, a)?.to_string().into())),
    ]);
    for (old, new) in [("trimLeft", "trimStart"), ("trimRight", "trimEnd")] {
        let (old, new) = (vm.key(old), vm.key(new));
        let f = vm.obj(p.string).props.get(new).map(|(v, _)| v.clone()).unwrap();
        vm.put(p.string, old, f, HIDDEN);
    }
    method(vm, p.string, n::sym_iterator, 0, |vm, a| {
        let text = this(vm, a)?;
        Ok(iterator(vm, Iter::Text { text, at: 0 }))
    });
    let global = vm.global;
    methods(vm, global, &[
        ("encodeURIComponent", 1, |vm, a| escape(vm, a, "-_.!~*'()")),
        ("encodeURI", 1, |vm, a| escape(vm, a, "-_.!~*'();/?:@&=+$,#")),
        ("decodeURIComponent", 1, |vm, a| unescape(vm, a, "")),
        ("decodeURI", 1, |vm, a| unescape(vm, a, ";/?:@&=+$,#")),
        ("escape", 1, |vm, a| {
            let s = argument(vm, a, 0)?;
            let mut out = String::new();
            for &u in s.units() {
                match char::from_u32(u as u32) {
                    Some(c) if c.is_ascii_alphanumeric() || "@*_+-./".contains(c) => out.push(c),
                    _ if u < 256 => out += &format!("%{u:02X}"),
                    _ => out += &format!("%u{u:04X}"),
                }
            }
            Ok(out.into())
        }),
        ("unescape", 1, |vm, a| {
            let s = argument(vm, a, 0)?;
            let units = s.units();
            let hex = |from: usize, count: usize| units.get(from..from + count).and_then(|u| u16::from_str_radix(&String::from_utf16_lossy(u), 16).ok());
            let (mut out, mut i) = (Vec::new(), 0);
            while i < units.len() {
                let long = if units[i] == 37 && units.get(i + 1) == Some(&117) { hex(i + 2, 4) } else { None };
                match (long, if units[i] == 37 { hex(i + 1, 2) } else { None }) {
                    (Some(u), _) => {
                        out.push(u);
                        i += 6;
                    }
                    (None, Some(u)) => {
                        out.push(u);
                        i += 3;
                    }
                    _ => {
                        out.push(units[i]);
                        i += 1;
                    }
                }
            }
            Ok(JsStr::new(out).into())
        }),
    ]);
}

/// Letters in the order of a dictionary: first without looking at accents and case.
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let plain = |s: &str| -> Vec<(u8, char)> {
        let class = |c: char| if c.is_whitespace() { 0 } else if !c.is_alphanumeric() { 1 } else if c.is_numeric() { 2 } else { 3 };
        s.chars().flat_map(|c| base(c).to_lowercase()).map(|c| (class(c), c)).collect()
    };
    let small_first = |s: &str| s.chars().map(|c| c.is_uppercase()).collect::<Vec<_>>();
    plain(a).cmp(&plain(b)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())).then_with(|| small_first(a).cmp(&small_first(b)))
}

const ACCENTS: &[(char, &str)] = &[
    ('\u{300}', "AÀEÈIÌOÒUÙaàeèiìoòuùNǸnǹ"),
    ('\u{301}', "AÁEÉIÍOÓUÚYÝaáeéiíoóuúyýCĆcćNŃnńSŚsśZŹzźLĹlĺRŔrŕ"),
    ('\u{302}', "AÂEÊIÎOÔUÛaâeêiîoôuûCĈcĉGĜgĝHĤhĥJĴjĵSŜsŝWŴwŵYŶyŷ"),
    ('\u{303}', "AÃOÕNÑaãoõnñIĨiĩUŨuũ"),
    ('\u{308}', "AÄEËIÏOÖUÜYŸaäeëiïoöuüyÿ"),
    ('\u{30a}', "AÅaåUŮuů"),
    ('\u{327}', "CÇcçSŞsşTŢtţGĢKĶkķLĻlļNŅnņRŖrŗ"),
    ('\u{30c}', "CČcčDĎdďEĚeěNŇnňRŘrřSŠsšTŤtťZŽzžGǦgǧ"),
    ('\u{304}', "AĀaāEĒeēIĪiīOŌoōUŪuū"),
    ('\u{306}', "AĂaăEĔeĕGĞgğIĬiĭOŎoŏUŬuŭ"),
    ('\u{328}', "AĄaąEĘeęIĮiįUŲuų"),
    ('\u{307}', "CĊcċEĖeėGĠgġIİZŻzż"),
    ('\u{30b}', "OŐoőUŰuű"),
];

fn split(c: char) -> Option<(char, char)> {
    if c < 'À' {
        return None;
    }
    ACCENTS.iter().find_map(|(accent, pairs)| {
        let all: Vec<char> = pairs.chars().collect();
        all.chunks(2).find(|p| p[1] == c).map(|p| (p[0], *accent))
    })
}

fn base(c: char) -> char {
    split(c).map_or(c, |s| s.0)
}

fn normalize(s: &JsStr, form: &Value, vm: &mut Vm) -> Res<JsStr> {
    let form = if form.is_undefined() { "NFC".into() } else { vm.to_text(form)? };
    let apart = match form.as_str() {
        "NFC" | "NFKC" => false,
        "NFD" | "NFKD" => true,
        _ => return Err(vm.range_error("The normalization form should be one of NFC, NFD, NFKC, NFKD.")),
    };
    if s.units().iter().all(|&u| u < 0xc0) {
        return Ok(s.clone());
    }
    let mut out = String::new();
    for c in s.to_string().chars() {
        if apart {
            match split(c) {
                Some((base, accent)) => out.extend([base, accent]),
                None => out.push(c),
            }
            continue;
        }
        let joined = ACCENTS.iter().find(|a| a.0 == c).and_then(|(_, pairs)| {
            let last = out.chars().last()?;
            let all: Vec<char> = pairs.chars().collect();
            all.chunks(2).find(|p| p[0] == last).map(|p| p[1])
        });
        match joined {
            Some(j) => {
                out.pop();
                out.push(j);
            }
            None => out.push(c),
        }
    }
    Ok(out.into())
}
