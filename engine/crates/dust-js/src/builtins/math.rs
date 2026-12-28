//! `Number`, `Boolean`, `BigInt` and `Math`.

use std::rc::Rc;

use super::{class, methods, namespace};
use crate::big::Big;
use crate::heap::*;
use crate::number;
use crate::vm::{Args, Res, Vm};

fn this_number(vm: &mut Vm, a: &Args) -> Res<f64> {
    match &a.this {
        Value::Num(v) => return Ok(*v),
        Value::Obj(o) => {
            if let Kind::Boxed(Value::Num(v)) = vm.obj(*o).kind {
                return Ok(v);
            }
        }
        _ => {}
    }
    Err(vm.type_error("The receiver is not a number"))
}

fn this_big(vm: &mut Vm, a: &Args) -> Res<Rc<Big>> {
    match &a.this {
        Value::Big(v) => return Ok(v.clone()),
        Value::Obj(o) => {
            if let Kind::Boxed(Value::Big(v)) = &vm.obj(*o).kind {
                return Ok(v.clone());
            }
        }
        _ => {}
    }
    Err(vm.type_error("The receiver is not a BigInt"))
}

fn this_bool(vm: &mut Vm, a: &Args) -> Res<bool> {
    match &a.this {
        Value::Bool(v) => return Ok(*v),
        Value::Obj(o) => {
            if let Kind::Boxed(Value::Bool(v)) = vm.obj(*o).kind {
                return Ok(v);
            }
        }
        _ => {}
    }
    Err(vm.type_error("The receiver is not a boolean"))
}

/// Digits as asked for, or None if nothing was.
fn places(vm: &mut Vm, a: &Args, least: f64) -> Res<Option<usize>> {
    let v = a.get(vm, 0);
    if v.is_undefined() {
        return Ok(None);
    }
    let v = vm.to_integer(&v)?;
    if (least..=100.0).contains(&v) { Ok(Some(v as usize)) } else { Err(vm.range_error("The number of digits must be between 0 and 100")) }
}

fn radix(vm: &mut Vm, a: &Args) -> Res<u32> {
    let v = a.get(vm, 0);
    if v.is_undefined() {
        return Ok(10);
    }
    let v = vm.to_integer(&v)?;
    if (2.0..=36.0).contains(&v) { Ok(v as u32) } else { Err(vm.range_error("toString() radix must be between 2 and 36")) }
}

fn boxed(vm: &mut Vm, a: &Args, usual: Obj, v: Value) -> Res {
    match &a.new_target {
        None => Ok(v),
        Some(t) => {
            let proto = vm.proto_for(t, usual)?;
            Ok(vm.heap.alloc(Some(proto), Kind::Boxed(v)).into())
        }
    }
}

fn number_class(vm: &mut Vm) {
    let p = vm.protos;
    let c = class(vm, "Number", 1, p.number, |vm, a| {
        let v = if a.count == 0 { Value::Num(0.0) } else { vm.to_numeric(&a.get(vm, 0))? };
        let v = if let Value::Big(b) = v { Value::Num(b.to_f64()) } else { v };
        boxed(vm, a, vm.protos.number, v)
    });
    for (name, v) in [
        ("MAX_SAFE_INTEGER", 9007199254740991.0),
        ("MIN_SAFE_INTEGER", -9007199254740991.0),
        ("MAX_VALUE", f64::MAX),
        ("MIN_VALUE", 5e-324),
        ("EPSILON", f64::EPSILON),
        ("POSITIVE_INFINITY", f64::INFINITY),
        ("NEGATIVE_INFINITY", f64::NEG_INFINITY),
        ("NaN", f64::NAN),
    ] {
        let key = vm.key(name);
        vm.put(c, key, Value::Num(v), 0);
    }
    methods(vm, c, &[
        ("isInteger", 1, |vm, a| Ok(Value::Bool(matches!(a.get(vm, 0), Value::Num(v) if v.is_finite() && v.fract() == 0.0)))),
        ("isSafeInteger", 1, |vm, a| Ok(Value::Bool(matches!(a.get(vm, 0), Value::Num(v) if v.fract() == 0.0 && v.abs() <= 9007199254740991.0)))),
        ("isFinite", 1, |vm, a| Ok(Value::Bool(matches!(a.get(vm, 0), Value::Num(v) if v.is_finite())))),
        ("isNaN", 1, |vm, a| Ok(Value::Bool(matches!(a.get(vm, 0), Value::Num(v) if v.is_nan())))),
    ]);
    let global = vm.global;
    for name in ["parseFloat", "parseInt"] {
        let key = vm.key(name);
        if let Some(f) = vm.obj(global).props.get(key).map(|(v, _)| v.clone()) {
            vm.put(c, key, f, HIDDEN);
        }
    }
    methods(vm, p.number, &[
        ("toString", 1, |vm, a| {
            let v = this_number(vm, a)?;
            Ok(match radix(vm, a)? {
                10 => number::to_text(v),
                r => number::to_radix(v, r),
            }
            .into())
        }),
        ("valueOf", 0, |vm, a| this_number(vm, a).map(Value::Num)),
        ("toFixed", 1, |vm, a| {
            let v = this_number(vm, a)?;
            let places = places(vm, a, 0.0)?.unwrap_or(0);
            Ok(if v.is_finite() && v.abs() < 1e21 { number::to_fixed(v, places) } else { number::to_text(v) }.into())
        }),
        ("toExponential", 1, |vm, a| {
            let v = this_number(vm, a)?;
            let places = places(vm, a, 0.0)?;
            Ok(if v.is_finite() { number::to_exponential(v, places) } else { number::to_text(v) }.into())
        }),
        ("toPrecision", 1, |vm, a| {
            let v = this_number(vm, a)?;
            Ok(match places(vm, a, 1.0)? {
                Some(count) if v.is_finite() => number::to_precision(v, count),
                _ => number::to_text(v),
            }
            .into())
        }),
    ]);

    class(vm, "Boolean", 1, p.boolean, |vm, a| {
        let v = vm.truthy(&a.get(vm, 0));
        boxed(vm, a, vm.protos.boolean, Value::Bool(v))
    });
    methods(vm, p.boolean, &[
        ("toString", 0, |vm, a| Ok(this_bool(vm, a)?.to_string().into())),
        ("valueOf", 0, |vm, a| this_bool(vm, a).map(Value::Bool)),
    ]);

    let c = class(vm, "BigInt", 1, p.bigint, |vm, a| {
        if a.new_target.is_some() {
            return Err(vm.type_error("BigInt is not a constructor"));
        }
        let v = vm.to_primitive(&a.get(vm, 0), "number")?;
        if let Value::Num(x) = v {
            return match Big::from_f64(x) {
                Some(b) => Ok(Value::Big(Rc::new(b))),
                None => Err(vm.range_error(&format!("The number {} cannot be converted to a BigInt because it is not an integer", number::to_text(x)))),
            };
        }
        vm.to_big(&v).map(Value::Big)
    });
    fn wrap(vm: &mut Vm, a: &Args, signed: bool) -> Res {
        let bits = vm.to_length(&a.get(vm, 0))?;
        let v = vm.to_big(&a.get(vm, 1))?;
        Ok(Value::Big(Rc::new(v.wrap(bits, signed))))
    }
    methods(vm, c, &[("asIntN", 2, |vm, a| wrap(vm, a, true)), ("asUintN", 2, |vm, a| wrap(vm, a, false))]);
    methods(vm, p.bigint, &[
        ("toString", 0, |vm, a| {
            let v = this_big(vm, a)?;
            Ok(v.to_text(radix(vm, a)?).into())
        }),
        ("valueOf", 0, |vm, a| this_big(vm, a).map(Value::Big)),
    ]);
}

pub fn install(vm: &mut Vm) {
    number_class(vm);
    let math = namespace(vm, "Math");
    use std::f64::consts as c;
    for (name, v) in [("PI", c::PI), ("E", c::E), ("LN2", c::LN_2), ("LN10", c::LN_10), ("LOG2E", c::LOG2_E), ("LOG10E", c::LOG10_E), ("SQRT2", c::SQRT_2), ("SQRT1_2", c::FRAC_1_SQRT_2)] {
        let key = vm.key(name);
        vm.put(math, key, Value::Num(v), 0);
    }
    macro_rules! simple {
        ($($name:literal $f:expr),* $(,)?) => {
            methods(vm, math, &[$(($name, 1, |vm, a| {
                let f: fn(f64) -> f64 = $f;
                Ok(Value::Num(f(vm.to_number(&a.get(vm, 0))?)))
            })),*]);
        };
    }
    simple!(
        "abs" f64::abs, "floor" f64::floor, "ceil" f64::ceil, "trunc" f64::trunc, "sqrt" f64::sqrt, "cbrt" f64::cbrt, "exp" f64::exp, "expm1" f64::exp_m1,
        "log" f64::ln, "log1p" f64::ln_1p, "log2" f64::log2, "log10" f64::log10, "sin" f64::sin, "cos" f64::cos, "tan" f64::tan, "asin" f64::asin,
        "acos" f64::acos, "atan" f64::atan, "sinh" f64::sinh, "cosh" f64::cosh, "tanh" f64::tanh, "asinh" f64::asinh, "acosh" f64::acosh,
        "atanh" f64::atanh,
        "sign" |v| if v == 0.0 || v.is_nan() { v } else { v.signum() },
        "fround" |v| v as f32 as f64,
        "clz32" |v| number::to_uint32(v).leading_zeros() as f64,
        // Halves go up, also below zero.
        "round" |v| {
            if v.fract() == 0.0 || !v.is_finite() { return v }
            let down = v.floor();
            (if v - down >= 0.5 { down + 1.0 } else { down }).copysign(v)
        },
    );
    fn extreme(vm: &mut Vm, a: &Args, start: f64, better: fn(f64, f64) -> bool) -> Res {
        let mut best = start;
        for i in 0..a.count {
            let v = vm.to_number(&a.get(vm, i))?;
            if v.is_nan() || better(v, best) {
                best = if best.is_nan() { best } else { v };
            }
        }
        Ok(Value::Num(best))
    }
    methods(vm, math, &[
        ("max", 2, |vm, a| extreme(vm, a, f64::NEG_INFINITY, |v, b| v > b || v == 0.0 && b == 0.0 && !v.is_sign_negative())),
        ("min", 2, |vm, a| extreme(vm, a, f64::INFINITY, |v, b| v < b || v == 0.0 && b == 0.0 && v.is_sign_negative())),
        ("pow", 2, |vm, a| Ok(Value::Num(crate::convert::power(vm.to_number(&a.get(vm, 0))?, vm.to_number(&a.get(vm, 1))?)))),
        ("atan2", 2, |vm, a| Ok(Value::Num(vm.to_number(&a.get(vm, 0))?.atan2(vm.to_number(&a.get(vm, 1))?)))),
        ("imul", 2, |vm, a| {
            let (x, y) = (vm.to_number(&a.get(vm, 0))?, vm.to_number(&a.get(vm, 1))?);
            Ok(Value::Num(number::to_int32(x).wrapping_mul(number::to_int32(y)) as f64))
        }),
        ("hypot", 2, |vm, a| {
            let mut sum = 0.0f64;
            for v in a.all(vm) {
                sum = sum.hypot(vm.to_number(&v)?);
            }
            Ok(Value::Num(sum))
        }),
        ("random", 0, |vm, _| Ok(Value::Num((vm.next_random() >> 11) as f64 / (1u64 << 53) as f64))),
    ]);
}

impl Vm {
    /// Not to be used for secrets.
    pub fn next_random(&mut self) -> u64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}
