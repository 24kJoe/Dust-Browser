//! `JSON`

use super::{array::is_array, methods, namespace};
use crate::heap::*;
use crate::names::{Key, n};
use crate::string::JsStr;
use crate::vm::{Res, Vm};

struct Reader<'a> {
    text: &'a [u16],
    at: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while matches!(self.text.get(self.at), Some(9 | 10 | 13 | 32)) {
            self.at += 1;
        }
    }

    fn peek(&self) -> u16 {
        self.text.get(self.at).copied().unwrap_or(0)
    }

    fn fail<T>(&self, vm: &mut Vm) -> Res<T> {
        let message = match self.text.get(self.at) {
            None => "Unexpected end of JSON input".to_string(),
            Some(&u) => format!("Unexpected token '{}' at position {} is not valid JSON", String::from_utf16_lossy(&[u]), self.at),
        };
        Err(vm.error(vm.protos.syntax_error, &message))
    }

    fn word(&mut self, vm: &mut Vm, word: &str, v: Value) -> Res {
        for b in word.bytes() {
            if self.peek() != b as u16 {
                return self.fail(vm);
            }
            self.at += 1;
        }
        Ok(v)
    }

    fn digits(&mut self) -> bool {
        let start = self.at;
        while (48..58).contains(&self.peek()) {
            self.at += 1;
        }
        self.at > start
    }

    fn value(&mut self, vm: &mut Vm) -> Res {
        vm.check_depth()?;
        vm.check_room(0)?;
        self.space();
        let v = match self.peek() as u8 as char {
            _ if self.peek() > 127 => return self.fail(vm),
            '{' => {
                self.at += 1;
                let o = vm.object();
                self.space();
                if self.peek() == 125 {
                    self.at += 1;
                    return Ok(o.into());
                }
                loop {
                    self.space();
                    if self.peek() != 34 {
                        return self.fail(vm);
                    }
                    let key = self.string(vm)?;
                    let key = vm.names.key(&key);
                    self.space();
                    if self.peek() != 58 {
                        return self.fail(vm);
                    }
                    self.at += 1;
                    let v = self.value(vm)?;
                    vm.put(o, key, v, ALL);
                    self.space();
                    self.at += 1;
                    match self.text.get(self.at - 1) {
                        Some(44) => {}
                        Some(125) => return Ok(o.into()),
                        _ => {
                            self.at -= 1;
                            return self.fail(vm);
                        }
                    }
                }
            }
            '[' => {
                self.at += 1;
                let mut list = Vec::new();
                self.space();
                if self.peek() == 93 {
                    self.at += 1;
                    return Ok(vm.array(list).into());
                }
                loop {
                    list.push(self.value(vm)?);
                    self.space();
                    self.at += 1;
                    match self.text.get(self.at - 1) {
                        Some(44) => {}
                        Some(93) => {
                            vm.heap.bytes += list.len() * 16;
                            return Ok(vm.array(list).into());
                        }
                        _ => {
                            self.at -= 1;
                            return self.fail(vm);
                        }
                    }
                }
            }
            '"' => self.string(vm)?.into(),
            't' => self.word(vm, "true", Value::Bool(true))?,
            'f' => self.word(vm, "false", Value::Bool(false))?,
            'n' => self.word(vm, "null", Value::Null)?,
            '-' | '0'..='9' => {
                let start = self.at;
                self.at += (self.peek() == 45) as usize;
                if self.peek() == 48 {
                    self.at += 1;
                } else if !self.digits() {
                    return self.fail(vm);
                }
                if self.peek() == 46 {
                    self.at += 1;
                    if !self.digits() {
                        return self.fail(vm);
                    }
                }
                if matches!(self.peek(), 69 | 101) {
                    self.at += 1;
                    self.at += matches!(self.peek(), 43 | 45) as usize;
                    if !self.digits() {
                        return self.fail(vm);
                    }
                }
                let text: String = self.text[start..self.at].iter().map(|&u| u as u8 as char).collect();
                Value::Num(text.parse().unwrap_or(f64::NAN))
            }
            _ => return self.fail(vm),
        };
        Ok(v)
    }

    fn string(&mut self, vm: &mut Vm) -> Res<JsStr> {
        self.at += 1;
        let start = self.at;
        // Most have nothing to replace.
        while !matches!(self.text.get(self.at), None | Some(0..32 | 34 | 92)) {
            self.at += 1;
        }
        let mut out = self.text[start..self.at].to_vec();
        loop {
            let Some(&u) = self.text.get(self.at) else { return self.fail(vm) };
            match u {
                34 => {
                    self.at += 1;
                    return Ok(JsStr::new(out));
                }
                0..32 => return self.fail(vm),
                92 => {
                    self.at += 1;
                    out.push(match self.peek() as u8 as char {
                        'n' => 10,
                        't' => 9,
                        'r' => 13,
                        'b' => 8,
                        'f' => 12,
                        '"' | '\\' | '/' => self.peek(),
                        'u' => {
                            let mut c = 0;
                            for _ in 0..4 {
                                self.at += 1;
                                match char::from_u32(self.peek() as u32).and_then(|c| c.to_digit(16)) {
                                    Some(d) => c = c * 16 + d as u16,
                                    None => return self.fail(vm),
                                }
                            }
                            c
                        }
                        _ => return self.fail(vm),
                    });
                }
                _ => out.push(u),
            }
            self.at += 1;
        }
    }
}

fn revive(vm: &mut Vm, holder: Obj, key: Key, f: &Value) -> Res {
    vm.check_depth()?;
    let v = vm.get_obj(holder, key)?;
    if let Value::Obj(o) = v {
        for k in vm.listed_keys(o)? {
            match revive(vm, o, k, f)? {
                Value::Undefined => drop(vm.delete(o, k)?),
                new => vm.create(o, k, new)?,
            }
        }
    }
    vm.call(f, &holder.into(), &[vm.key_value(key), v])
}

struct Writer {
    out: Vec<u16>,
    indent: Vec<u16>,
    replace: Value,
    only: Option<Vec<Key>>,
    above: Vec<Obj>,
}

fn quote(out: &mut Vec<u16>, units: &[u16]) {
    out.push(34);
    for (i, &u) in units.iter().enumerate() {
        let short = match u {
            34 | 92 => u,
            8 => b'b' as u16,
            9 => b't' as u16,
            10 => b'n' as u16,
            12 => b'f' as u16,
            13 => b'r' as u16,
            _ => 0,
        };
        let lone = match u {
            0xd800..0xdc00 => !matches!(units.get(i + 1), Some(0xdc00..=0xdfff)),
            0xdc00..0xe000 => i == 0 || !matches!(units[i - 1], 0xd800..0xdc00),
            _ => false,
        };
        if short != 0 {
            out.extend([92, short]);
        } else if u < 32 || lone {
            out.extend(format!("\\u{u:04x}").encode_utf16());
        } else {
            out.push(u);
        }
    }
    out.push(34);
}

impl Writer {
    fn line(&mut self) {
        if !self.indent.is_empty() {
            self.out.push(10);
            for _ in 0..self.above.len() {
                self.out.extend_from_slice(&self.indent);
            }
        }
    }

    /// False if the value has no place in JSON.
    fn value(&mut self, vm: &mut Vm, holder: &Value, key: Key, mut v: Value) -> Res<bool> {
        if let Value::Obj(_) | Value::Big(_) = v {
            let f = vm.get(&v, n::to_json)?;
            if vm.is_callable(&f) {
                v = vm.call(&f, &v, &[vm.key_value(key)])?;
            }
        }
        if !self.replace.is_undefined() {
            let holder = match holder {
                Value::Undefined => {
                    let o = vm.object();
                    vm.put(o, key, v.clone(), ALL);
                    o.into()
                }
                h => h.clone(),
            };
            let f = self.replace.clone();
            v = vm.call(&f, &holder, &[vm.key_value(key), v])?;
        }
        if let Value::Obj(o) = v {
            if let Kind::Boxed(inner) = &vm.obj(o).kind {
                v = match inner {
                    Value::Num(_) => Value::Num(vm.to_number(&v)?),
                    Value::Str(_) => vm.to_str(&v)?.into(),
                    other => other.clone(),
                };
            }
        }
        let text = match &v {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Num(x) if x.is_finite() => crate::number::to_text(*x),
            Value::Num(_) => "null".into(),
            Value::Str(s) => {
                quote(&mut self.out, s.units());
                return Ok(true);
            }
            Value::Big(_) => return Err(vm.type_error("Do not know how to serialize a BigInt")),
            Value::Obj(o) if !vm.is_callable(&v) => {
                self.object(vm, *o)?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.out.extend(text.encode_utf16());
        Ok(true)
    }

    fn object(&mut self, vm: &mut Vm, o: Obj) -> Res<()> {
        vm.check_depth()?;
        if self.above.contains(&o) {
            return Err(vm.type_error("Converting circular structure to JSON"));
        }
        if self.out.len() > crate::string::MAX_LENGTH {
            return Err(vm.range_error("Invalid string length"));
        }
        self.above.push(o);
        let mut any = false;
        let list = is_array(vm, &o.into());
        self.out.push(if list { 91 } else { 123 });
        if list {
            let length = vm.get_obj(o, n::length)?;
            for i in 0..vm.to_length(&length)? {
                if std::mem::replace(&mut any, true) {
                    self.out.push(44);
                }
                self.line();
                let Some(key) = Key::index(i as u32) else { break };
                let v = vm.get_obj(o, key)?;
                if !self.value(vm, &o.into(), key, v)? {
                    self.out.extend("null".encode_utf16());
                }
            }
        } else {
            let keys = match &self.only {
                Some(keys) => keys.clone(),
                None => vm.listed_keys(o)?,
            };
            for key in keys {
                let start = self.out.len();
                let v = vm.get_obj(o, key)?;
                if any {
                    self.out.push(44);
                }
                self.line();
                quote(&mut self.out, vm.names.text(key).units());
                self.out.push(58);
                if !self.indent.is_empty() {
                    self.out.push(32);
                }
                if self.value(vm, &o.into(), key, v)? {
                    any = true;
                } else {
                    self.out.truncate(start);
                }
            }
        }
        self.above.pop();
        if any {
            self.line();
        }
        self.out.push(if list { 93 } else { 125 });
        Ok(())
    }
}

impl Vm {
    pub fn parse_json(&mut self, text: &JsStr) -> Res {
        let mut r = Reader { text: text.units(), at: 0 };
        let v = r.value(self)?;
        r.space();
        if r.at < r.text.len() { r.fail(self) } else { Ok(v) }
    }

    /// None if the value has no place in JSON.
    pub fn to_json(&mut self, v: &Value) -> Res<Option<JsStr>> {
        self.write_json(v, Writer { out: Vec::new(), indent: Vec::new(), replace: Value::Undefined, only: None, above: Vec::new() })
    }

    fn write_json(&mut self, v: &Value, mut w: Writer) -> Res<Option<JsStr>> {
        Ok(w.value(self, &Value::Undefined, n::empty, v.clone())?.then(|| JsStr::new(w.out)))
    }
}

pub fn install(vm: &mut Vm) {
    let json = namespace(vm, "JSON");
    methods(vm, json, &[
        ("parse", 2, |vm, a| {
            let text = vm.to_str(&a.get(vm, 0))?;
            let v = vm.parse_json(&text)?;
            let f = a.get(vm, 1);
            if !vm.is_callable(&f) {
                return Ok(v);
            }
            let o = vm.object();
            vm.put(o, n::empty, v, ALL);
            revive(vm, o, n::empty, &f)
        }),
        ("stringify", 3, |vm, a| {
            let (replace, space) = (a.get(vm, 1), a.get(vm, 2));
            let mut only = None;
            if is_array(vm, &replace) {
                let mut keys = Vec::new();
                for v in vm.list_from(&replace)? {
                    if matches!(v, Value::Str(_) | Value::Num(_)) || matches!(v.as_obj().map(|o| &vm.obj(o).kind), Some(Kind::Boxed(_))) {
                        let key = vm.to_key(&v)?;
                        if !keys.contains(&key) {
                            keys.push(key);
                        }
                    }
                }
                only = Some(keys);
            }
            let space = if let Some(Kind::Boxed(v)) = space.as_obj().map(|o| &vm.obj(o).kind) { v.clone() } else { space };
            let indent = match &space {
                Value::Num(x) => vec![32; x.clamp(0.0, 10.0) as usize],
                Value::Str(s) => s.units()[..s.len().min(10)].to_vec(),
                _ => Vec::new(),
            };
            let replace = if vm.is_callable(&replace) { replace } else { Value::Undefined };
            let v = a.get(vm, 0);
            Ok(vm.write_json(&v, Writer { out: Vec::new(), indent, replace, only, above: Vec::new() })?.map_or(Value::Undefined, Value::Str))
        }),
    ]);
}
