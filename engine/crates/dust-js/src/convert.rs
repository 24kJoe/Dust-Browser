//! Turning values into others, and the operators.

use std::cmp::Ordering;
use std::rc::Rc;

use crate::ast::Binary;
use crate::big::Big;
use crate::heap::*;
use crate::names::{Key, n};
use crate::number;
use crate::string::JsStr;
use crate::vm::{Res, Vm};

impl Vm {
    pub fn truthy(&self, v: &Value) -> bool {
        match v {
            Value::Bool(b) => *b,
            Value::Num(v) => !(*v == 0.0 || v.is_nan()),
            Value::Str(s) => !s.is_empty(),
            Value::Big(b) => !b.is_zero(),
            Value::Undefined | Value::Null | Value::Empty => false,
            _ => true,
        }
    }

    pub fn type_of(&self, v: &Value) -> Key {
        match v {
            Value::Null => n::object,
            Value::Bool(_) => n::boolean,
            Value::Num(_) => n::number,
            Value::Str(_) => n::string,
            Value::Sym(_) => n::symbol,
            Value::Big(_) => n::bigint,
            Value::Obj(_) if self.is_callable(v) => n::function,
            Value::Obj(_) => n::object,
            _ => n::undefined,
        }
    }

    /// For messages. Never runs any code.
    pub fn show(&self, v: &Value) -> String {
        match v {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Num(v) => number::to_text(*v),
            Value::Str(s) if s.len() > 100 => format!("{}…", s.slice(0, 100)),
            Value::Str(s) => s.to_string(),
            Value::Sym(k) => format!("Symbol({})", self.names.text(*k)),
            Value::Big(b) => b.to_text(10),
            Value::Obj(o) => match &self.obj(*o).kind {
                Kind::Array(_) => "[object Array]".into(),
                Kind::Func(c) => format!("function {}", self.names.text(c.name)),
                Kind::Native(_) | Kind::Bound(_) => "function".into(),
                _ => {
                    let mut at = Some(*o);
                    while let Some(o) = at {
                        if let Some((Value::Obj(c), _)) = self.obj(o).props.get(n::constructor) {
                            let name = match &self.obj(*c).kind {
                                Kind::Func(c) => self.names.text(c.name).to_string(),
                                _ => self.obj(*c).props.get(n::name).map_or(String::new(), |(v, _)| self.show(v)),
                            };
                            return format!("#<{name}>");
                        }
                        at = self.obj(o).proto;
                    }
                    "#<Object>".into()
                }
            },
            _ => "undefined".into(),
        }
    }

    pub fn to_primitive(&mut self, v: &Value, hint: &str) -> Res {
        let Value::Obj(o) = v else { return Ok(v.clone()) };
        let special = self.get_obj(*o, n::sym_to_primitive)?;
        if !special.is_nothing() {
            let result = self.call(&special, v, &[hint.into()])?;
            return if let Value::Obj(_) = result { Err(self.type_error("Cannot convert object to primitive value")) } else { Ok(result) };
        }
        let order = if hint == "string" { [n::to_string, n::value_of] } else { [n::value_of, n::to_string] };
        for key in order {
            let f = self.get_obj(*o, key)?;
            if self.is_callable(&f) {
                let result = self.call(&f, v, &[])?;
                if !matches!(result, Value::Obj(_)) {
                    return Ok(result);
                }
            }
        }
        Err(self.type_error("Cannot convert object to primitive value"))
    }

    pub fn to_number(&mut self, v: &Value) -> Res<f64> {
        Ok(match v {
            Value::Num(v) => *v,
            Value::Null => 0.0,
            Value::Bool(b) => *b as u8 as f64,
            Value::Str(s) => number::from_text(&s.to_string()),
            Value::Sym(_) => return Err(self.type_error("Cannot convert a Symbol value to a number")),
            Value::Big(_) => return Err(self.type_error("Cannot convert a BigInt value to a number")),
            Value::Obj(_) => {
                let v = self.to_primitive(v, "number")?;
                self.to_number(&v)?
            }
            _ => f64::NAN,
        })
    }

    pub fn to_numeric(&mut self, v: &Value) -> Res {
        match v {
            Value::Num(_) | Value::Big(_) => Ok(v.clone()),
            Value::Obj(_) => {
                let v = self.to_primitive(v, "number")?;
                if let Value::Big(_) = v { Ok(v) } else { self.to_number(&v).map(Value::Num) }
            }
            _ => self.to_number(v).map(Value::Num),
        }
    }

    /// A whole number, or an infinite one.
    pub fn to_integer(&mut self, v: &Value) -> Res<f64> {
        let v = self.to_number(v)?;
        Ok(if v.abs() < 9e15 {
            v as i64 as f64
        } else if v.is_nan() {
            0.0
        } else {
            v
        })
    }

    pub fn to_length(&mut self, v: &Value) -> Res<usize> {
        Ok(self.to_integer(v)?.clamp(0.0, 9007199254740991.0) as usize)
    }

    /// Where in something so long an argument points; negative ones count from the end.
    pub fn to_position(&mut self, v: &Value, len: usize, usual: usize) -> Res<usize> {
        if v.is_undefined() {
            return Ok(usual);
        }
        let v = self.to_integer(v)?;
        Ok(if v < 0.0 { (len as f64 + v).max(0.0) as usize } else { v.min(len as f64) as usize })
    }

    pub fn to_str(&mut self, v: &Value) -> Res<JsStr> {
        Ok(match v {
            Value::Str(s) => s.clone(),
            Value::Num(v) => number::to_text(*v).into(),
            Value::Bool(b) => if *b { "true" } else { "false" }.into(),
            Value::Null => "null".into(),
            Value::Big(b) => b.to_text(10).into(),
            Value::Sym(_) => return Err(self.type_error("Cannot convert a Symbol value to a string")),
            Value::Obj(_) => {
                let v = self.to_primitive(v, "string")?;
                self.to_str(&v)?
            }
            _ => "undefined".into(),
        })
    }

    /// As text of Rust, in which lone halves of pairs are replaced.
    pub fn to_text(&mut self, v: &Value) -> Res<String> {
        Ok(self.to_str(v)?.to_string())
    }

    #[inline(never)]
    pub fn to_key(&mut self, v: &Value) -> Res<Key> {
        match v {
            Value::Str(s) => Ok(self.names.key(s)),
            Value::Sym(k) => Ok(*k),
            Value::Num(v) if *v >= 0.0 && v.fract() == 0.0 && *v < (1 << 30) as f64 => Ok(Key::index(*v as u32).unwrap()),
            Value::Obj(_) => {
                let v = self.to_primitive(v, "string")?;
                self.to_key(&v)
            }
            _ => {
                let s = self.to_str(v)?;
                Ok(self.names.key(&s))
            }
        }
    }

    pub fn key_value(&self, key: Key) -> Value {
        if key.is_symbol() { Value::Sym(key) } else { Value::Str(self.names.text(key)) }
    }

    pub fn to_object(&mut self, v: &Value) -> Res<Obj> {
        match v {
            Value::Obj(o) => Ok(*o),
            _ => match self.proto_of_value(v) {
                Some(proto) => Ok(self.heap.alloc(Some(proto), Kind::Boxed(v.clone()))),
                None => Err(self.type_error("Cannot convert undefined or null to object")),
            },
        }
    }

    pub fn to_big(&mut self, v: &Value) -> Res<Rc<Big>> {
        let v = self.to_primitive(v, "number")?;
        match &v {
            Value::Big(b) => Ok(b.clone()),
            Value::Bool(b) => Ok(Rc::new(Big::from_u64(*b as u64))),
            Value::Str(s) => match Big::parse(&s.to_string()) {
                Some(b) => Ok(Rc::new(b)),
                None => Err(self.error(self.protos.syntax_error, &format!("Cannot convert {s} to a BigInt"))),
            },
            other => {
                let what = self.show(other);
                Err(self.type_error(format!("Cannot convert {what} to a BigInt")))
            }
        }
    }

    pub(crate) fn join(&mut self, a: &JsStr, b: &JsStr) -> Res<JsStr> {
        match JsStr::join(a, b) {
            Some(s) => Ok(s),
            None => Err(self.range_error("Invalid string length")),
        }
    }

    #[inline(never)]
    pub fn strict_equals(&self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Sym(a), Value::Sym(b)) => a == b,
            (Value::Big(a), Value::Big(b)) => a == b,
            (Value::Obj(a), Value::Obj(b)) => a == b,
            _ => false,
        }
    }

    /// `Object.is`
    pub fn is_same(&self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Num(a), Value::Num(b)) => a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
            _ => self.strict_equals(a, b),
        }
    }

    /// Like `is_same`, but the two zeros are equal.
    pub fn is_same_zero(&self, a: &Value, b: &Value) -> bool {
        self.strict_equals(a, b) || matches!((a, b), (Value::Num(a), Value::Num(b)) if a.is_nan() && b.is_nan())
    }

    fn loose_equals(&mut self, a: &Value, b: &Value) -> Res<bool> {
        Ok(match (a, b) {
            (Value::Undefined | Value::Null, _) => b.is_nothing(),
            (_, Value::Undefined | Value::Null) => false,
            (Value::Bool(x), _) if !matches!(b, Value::Bool(_)) => return self.loose_equals(&Value::Num(*x as u8 as f64), b),
            (_, Value::Bool(y)) if !matches!(a, Value::Bool(_)) => return self.loose_equals(a, &Value::Num(*y as u8 as f64)),
            (Value::Num(x), Value::Str(_)) => *x == self.to_number(b)?,
            (Value::Str(_), Value::Num(y)) => self.to_number(a)? == *y,
            (Value::Big(x), Value::Str(y)) | (Value::Str(y), Value::Big(x)) => Big::parse(&y.to_string()).is_some_and(|y| **x == y),
            (Value::Big(x), Value::Num(y)) | (Value::Num(y), Value::Big(x)) => x.compare_f64(*y) == Some(Ordering::Equal),
            (Value::Obj(_), Value::Obj(_)) => self.strict_equals(a, b),
            (Value::Obj(_), _) => {
                let a = self.to_primitive(a, "default")?;
                return self.loose_equals(&a, b);
            }
            (_, Value::Obj(_)) => {
                let b = self.to_primitive(b, "default")?;
                return self.loose_equals(a, &b);
            }
            _ => self.strict_equals(a, b),
        })
    }

    pub(crate) fn compare(&mut self, a: &Value, b: &Value) -> Res<Option<Ordering>> {
        let a = self.to_primitive(a, "number")?;
        let b = self.to_primitive(b, "number")?;
        if let (Value::Str(a), Value::Str(b)) = (&a, &b) {
            return Ok(Some(a.cmp(b)));
        }
        let with_text = |big: &Big, s: &JsStr| Big::parse(&s.to_string()).map(|b| big.cmp(&b));
        match (&a, &b) {
            (Value::Big(a), Value::Str(b)) => return Ok(with_text(a, b)),
            (Value::Str(a), Value::Big(b)) => return Ok(with_text(b, a).map(Ordering::reverse)),
            _ => {}
        }
        Ok(match (self.to_numeric(&a)?, self.to_numeric(&b)?) {
            (Value::Big(a), Value::Big(b)) => Some(a.cmp(&b)),
            (Value::Big(a), Value::Num(b)) => a.compare_f64(b),
            (Value::Num(a), Value::Big(b)) => b.compare_f64(a).map(Ordering::reverse),
            (Value::Num(a), Value::Num(b)) => a.partial_cmp(&b),
            _ => None,
        })
    }

    #[inline(never)]
    pub(crate) fn binary(&mut self, op: Binary, a: &Value, b: &Value) -> Res {
        use Binary::*;
        Ok(match op {
            StrictEq => Value::Bool(self.strict_equals(a, b)),
            StrictNe => Value::Bool(!self.strict_equals(a, b)),
            Eq => Value::Bool(self.loose_equals(a, b)?),
            Ne => Value::Bool(!self.loose_equals(a, b)?),
            Lt => Value::Bool(self.compare(a, b)? == Some(Ordering::Less)),
            Gt => Value::Bool(self.compare(a, b)? == Some(Ordering::Greater)),
            Le => Value::Bool(self.compare(a, b)?.is_some_and(Ordering::is_le)),
            Ge => Value::Bool(self.compare(a, b)?.is_some_and(Ordering::is_ge)),
            In => {
                let Value::Obj(o) = b else {
                    let (a, b) = (self.show(a), self.show(b));
                    return Err(self.type_error(format!("Cannot use 'in' operator to search for '{a}' in {b}")));
                };
                if let (Value::Num(i), Kind::Array(list)) = (a, &self.obj(*o).kind) {
                    if list.get(*i as usize).is_some_and(|v| *i as usize as f64 == *i && !v.is_empty()) {
                        return Ok(Value::Bool(true));
                    }
                }
                let key = self.to_key(a)?;
                Value::Bool(self.has(*o, key)?)
            }
            InstanceOf => Value::Bool(self.instance_of(a, b)?),
            Add => {
                if let (Value::Str(a), Value::Str(b)) = (a, b) {
                    return Ok(self.join(a, b)?.into());
                }
                let a = self.to_primitive(a, "default")?;
                let b = self.to_primitive(b, "default")?;
                if matches!(a, Value::Str(_)) || matches!(b, Value::Str(_)) {
                    let (a, b) = (self.to_str(&a)?, self.to_str(&b)?);
                    return Ok(self.join(&a, &b)?.into());
                }
                self.arithmetic(op, &a, &b)?
            }
            _ => self.arithmetic(op, a, b)?,
        })
    }

    fn arithmetic(&mut self, op: Binary, a: &Value, b: &Value) -> Res {
        use Binary::*;
        let (a, b) = match (self.to_numeric(a)?, self.to_numeric(b)?) {
            (Value::Big(a), Value::Big(b)) => return self.big_arithmetic(op, &a, &b),
            (Value::Num(a), Value::Num(b)) => (a, b),
            _ => return Err(self.type_error("Cannot mix BigInt and other types, use explicit conversions")),
        };
        let (x, y) = (number::to_int32(a), number::to_uint32(b));
        Ok(Value::Num(match op {
            Add => a + b,
            Sub => a - b,
            Mul => a * b,
            Div => a / b,
            Rem => a % b,
            Pow => power(a, b),
            Shl => (x << (y & 31)) as f64,
            Shr => (x >> (y & 31)) as f64,
            UShr => (x as u32 >> (y & 31)) as f64,
            And => (x & y as i32) as f64,
            Or => (x | y as i32) as f64,
            _ => (x ^ y as i32) as f64,
        }))
    }

    fn big_arithmetic(&mut self, op: Binary, a: &Big, b: &Big) -> Res {
        use Binary::*;
        let result = match op {
            Add => a.add(b),
            Sub => a.sub(b),
            Mul => a.mul(b),
            Div | Rem => match a.divide(b) {
                Some((q, r)) => Some(if op == Div { q } else { r }),
                None => return Err(self.range_error("Division by zero")),
            },
            Pow if *b < Big::default() => return Err(self.range_error("Exponent must be non-negative")),
            Pow => a.power(b),
            Shl => a.shift(b, true),
            Shr => a.shift(b, false),
            UShr => return Err(self.type_error("BigInts have no unsigned right shift, use >> instead")),
            And => Some(a.bitwise(b, |a, b| a & b)),
            Or => Some(a.bitwise(b, |a, b| a | b)),
            _ => Some(a.bitwise(b, |a, b| a ^ b)),
        };
        match result {
            Some(b) => Ok(Value::Big(Rc::new(b))),
            None => Err(self.range_error("Maximum BigInt size exceeded")),
        }
    }

    fn instance_of(&mut self, v: &Value, class: &Value) -> Res<bool> {
        let Value::Obj(c) = class else { return Err(self.type_error("Right-hand side of 'instanceof' is not an object")) };
        let special = self.get_obj(*c, n::sym_has_instance)?;
        let usual = special.as_obj().is_some_and(|o| matches!(&self.obj(o).kind, Kind::Native(f) if std::ptr::fn_addr_eq(f.run, crate::builtins::HAS_INSTANCE)));
        if !usual && !special.is_nothing() {
            let result = self.call(&special, class, std::slice::from_ref(v))?;
            return Ok(self.truthy(&result));
        }
        if !self.is_callable(class) {
            return Err(self.type_error("Right-hand side of 'instanceof' is not callable"));
        }
        self.ordinary_instance_of(v, *c)
    }

    pub(crate) fn ordinary_instance_of(&mut self, v: &Value, class: Obj) -> Res<bool> {
        if let Kind::Bound(b) = &self.obj(class).kind {
            let target = b.0.clone();
            return self.instance_of(v, &target);
        }
        let Value::Obj(o) = v else { return Ok(false) };
        if !self.is_callable(&class.into()) {
            return Ok(false);
        }
        let Value::Obj(proto) = self.get_obj(class, n::prototype)? else {
            return Err(self.type_error("Function has non-object prototype in instanceof check"));
        };
        let mut at = self.proto(*o)?;
        while let Some(o) = at {
            if o == proto {
                return Ok(true);
            }
            at = self.proto(o)?;
        }
        Ok(false)
    }
}

pub(crate) fn power(a: f64, b: f64) -> f64 {
    // Rust says that 1 to any power is 1.
    if b.is_nan() || a.abs() == 1.0 && b.is_infinite() { f64::NAN } else { a.powf(b) }
}
