//! What arrays can do as far as it is worth being fast; the rest is in the prelude.

use std::cmp::Ordering;

use super::{class, iterator, method, methods, species};
use crate::heap::*;
use crate::names::{Key, n};
use crate::string::JsStr;
use crate::vm::{Args, Res, Vm};

/// The elements of a real array, if there is nothing special about it.
fn plain<'a>(vm: &'a mut Vm, v: &Value) -> Option<&'a mut Vec<Value>> {
    let o = v.as_obj()?;
    let object = vm.obj_mut(o);
    match &mut object.kind {
        Kind::Array(list) if object.lock == 0 && object.extensible => Some(list),
        _ => None,
    }
}

fn length(vm: &mut Vm, o: Obj) -> Res<usize> {
    if let Kind::Array(list) = &vm.obj(o).kind {
        return Ok(list.len());
    }
    let v = vm.get_obj(o, n::length)?;
    vm.to_length(&v)
}

fn key(vm: &mut Vm, i: usize) -> Key {
    u32::try_from(i).ok().and_then(Key::index).unwrap_or_else(|| vm.key(&i.to_string()))
}

/// None for holes.
fn item(vm: &mut Vm, o: Obj, i: usize) -> Res<Option<Value>> {
    if let Kind::Array(list) = &vm.obj(o).kind {
        if let Some(v) = list.get(i).filter(|v| !v.is_empty()) {
            return Ok(Some(v.clone()));
        }
    }
    let key = key(vm, i);
    if vm.has(o, key)? { vm.get_obj(o, key).map(Some) } else { Ok(None) }
}

fn set_item(vm: &mut Vm, o: Obj, i: usize, v: Option<Value>) -> Res<()> {
    let key = key(vm, i);
    match v {
        Some(v) => vm.set_or_fail(&o.into(), key, v),
        None if vm.delete(o, key)? => Ok(()),
        None => Err(vm.type_error("Cannot delete an element of a sealed array")),
    }
}

fn set_length(vm: &mut Vm, o: Obj, len: usize) -> Res<()> {
    vm.set_or_fail(&o.into(), n::length, Value::Num(len as f64))
}

pub fn is_array(vm: &Vm, v: &Value) -> bool {
    match v.as_obj().map(|o| &vm.obj(o).kind) {
        Some(Kind::Array(_)) => true,
        Some(Kind::Proxy(Some((target, _)))) => is_array(vm, &Value::Obj(*target)),
        _ => false,
    }
}

/// An empty array of the class that this one has.
pub fn like(vm: &mut Vm, v: &Value, length: usize) -> Res<Obj> {
    let Value::Obj(o) = *v else { return Ok(vm.array(Vec::new())) };
    if !is_array(vm, v) || vm.obj(o).proto == Some(vm.protos.array) {
        return Ok(vm.array(Vec::new()));
    }
    let mut class = vm.get_obj(o, n::constructor)?;
    if let Value::Obj(c) = class {
        class = vm.get_obj(c, n::sym_species)?;
    }
    if class.is_nothing() || !vm.is_constructor(&class) {
        return Ok(vm.array(Vec::new()));
    }
    let made = vm.construct(&class, &[Value::Num(length as f64)], &class)?;
    vm.to_object(&made)
}

fn slice(vm: &mut Vm, a: &Args) -> Res {
    let o = vm.to_object(&a.this)?;
    let len = length(vm, o)?;
    let from = vm.to_position(&a.get(vm, 0), len, 0)?;
    let to = vm.to_position(&a.get(vm, 1), len, len)?.max(from);
    let out = like(vm, &o.into(), to - from)?;
    if let (Kind::Array(list), true) = (&vm.obj(o).kind, vm.obj(out).proto == Some(vm.protos.array)) {
        let part = list[from.min(list.len())..to.min(list.len())].to_vec();
        vm.heap.bytes += part.len() * 16;
        vm.obj_mut(out).kind = Kind::Array(part);
        return Ok(out.into());
    }
    for i in from..to {
        if let Some(v) = item(vm, o, i)? {
            let key = key(vm, i - from);
            vm.create(out, key, v)?;
        }
    }
    set_length(vm, out, to - from)?;
    Ok(out.into())
}

fn splice(vm: &mut Vm, a: &Args) -> Res {
    let o = vm.to_object(&a.this)?;
    let len = length(vm, o)?;
    let from = vm.to_position(&a.get(vm, 0), len, 0)?;
    let count = match a.count {
        0 => 0,
        1 => len - from,
        _ => vm.to_integer(&a.get(vm, 1))?.clamp(0.0, (len - from) as f64) as usize,
    };
    let new = a.from(vm, 2);
    let removed = like(vm, &o.into(), count)?;
    if plain(vm, &o.into()).is_some_and(|l| l.len() == len) && vm.obj(removed).proto == Some(vm.protos.array) {
        vm.heap.bytes += (new.len() + count) * 16;
        let part = plain(vm, &o.into()).unwrap().splice(from..from + count, new).collect();
        vm.obj_mut(removed).kind = Kind::Array(part);
        return Ok(removed.into());
    }
    for i in 0..count {
        if let Some(v) = item(vm, o, from + i)? {
            let key = key(vm, i);
            vm.create(removed, key, v)?;
        }
    }
    set_length(vm, removed, count)?;
    let tail = from + count..len;
    let end = len - count + new.len();
    if new.len() < count {
        for i in tail {
            let v = item(vm, o, i)?;
            set_item(vm, o, i - count + new.len(), v)?;
        }
        for i in (end..len).rev() {
            set_item(vm, o, i, None)?;
        }
    } else if new.len() > count {
        for i in tail.rev() {
            let v = item(vm, o, i)?;
            set_item(vm, o, i - count + new.len(), v)?;
        }
    }
    for (i, v) in new.into_iter().enumerate() {
        set_item(vm, o, from + i, Some(v))?;
    }
    set_length(vm, o, end)?;
    Ok(removed.into())
}

fn concat(vm: &mut Vm, a: &Args) -> Res {
    let first = vm.to_object(&a.this)?;
    let out = like(vm, &first.into(), 0)?;
    let mut end = 0;
    for v in std::iter::once(Value::Obj(first)).chain(a.all(vm)) {
        let spread = match v {
            Value::Obj(o) => match vm.get_obj(o, n::sym_concat)? {
                Value::Undefined => is_array(vm, &v),
                special => vm.truthy(&special),
            },
            _ => false,
        };
        let (Value::Obj(o), true) = (&v, spread) else {
            let key = key(vm, end);
            vm.create(out, key, v)?;
            end += 1;
            continue;
        };
        let len = length(vm, *o)?;
        if let Kind::Array(list) = &vm.obj(*o).kind {
            let list = list.clone();
            if let Some(to) = plain(vm, &out.into()).filter(|to| to.len() == end) {
                to.extend(list);
                end += len;
                vm.heap.bytes += len * 16;
                continue;
            }
        }
        for i in 0..len {
            if let Some(v) = item(vm, *o, i)? {
                let key = key(vm, end + i);
                vm.create(out, key, v)?;
            }
        }
        end += len;
    }
    set_length(vm, out, end)?;
    Ok(out.into())
}

fn join(vm: &mut Vm, o: Obj, separator: &JsStr, len: usize, seen: Obj) -> Res {
    // An array that contains itself would never end.
    let Kind::Array(active) = &mut vm.obj_mut(seen).kind else { return Ok("".into()) };
    if active.iter().any(|v| v.as_obj() == Some(o)) {
        return Ok("".into());
    }
    active.push(o.into());
    let result = (|| {
        let mut out: Vec<u16> = Vec::new();
        for i in 0..len {
            if i > 0 {
                out.extend_from_slice(separator.units());
            }
            let key = key(vm, i);
            let v = vm.get_obj(o, key)?;
            if !v.is_nothing() {
                out.extend_from_slice(vm.to_str(&v)?.units());
            }
            if out.len() > crate::string::MAX_LENGTH {
                return Err(vm.range_error("Invalid string length"));
            }
        }
        Ok(JsStr::new(out).into())
    })();
    if let Kind::Array(active) = &mut vm.obj_mut(seen).kind {
        active.pop();
    }
    result
}

/// Merges sorted runs, so that equal elements stay in order and few comparisons are needed.
fn sort(vm: &mut Vm, list: Vec<Value>, compare: &mut dyn FnMut(&mut Vm, &Value, &Value) -> Res<Ordering>) -> Res<Vec<Value>> {
    let len = list.len();
    let mut from = list;
    // Short runs by insertion.
    for start in (0..len).step_by(8) {
        for i in start + 1..(start + 8).min(len) {
            let mut j = i;
            while j > start && compare(vm, &from[j - 1], &from[j])? == Ordering::Greater {
                from.swap(j - 1, j);
                j -= 1;
            }
        }
    }
    let mut width = 8;
    while width < len {
        let mut to = Vec::with_capacity(len);
        for start in (0..len).step_by(width * 2) {
            let (middle, end) = ((start + width).min(len), (start + width * 2).min(len));
            let (mut a, mut b) = (start, middle);
            while a < middle && b < end {
                if compare(vm, &from[a], &from[b])? == Ordering::Greater {
                    to.push(from[b].clone());
                    b += 1;
                } else {
                    to.push(from[a].clone());
                    a += 1;
                }
            }
            to.extend_from_slice(&from[a..middle]);
            to.extend_from_slice(&from[b..end]);
        }
        from = to;
        width *= 2;
    }
    Ok(from)
}

/// Sorts values as `sort` does, with a function to compare or as text.
fn sorted(vm: &mut Vm, list: Vec<Value>, f: &Value) -> Res<Vec<Value>> {
    let place = {
        let all = vm.array(list.clone());
        vm.hold(all.into())
    };
    let result = if f.is_undefined() {
        if list.iter().all(|v| matches!(v, Value::Str(_))) {
            let mut list = list;
            list.sort_by(|a, b| if let (Value::Str(a), Value::Str(b)) = (a, b) { a.cmp(b) } else { Ordering::Equal });
            Ok(list)
        } else {
            let texts: Res<Vec<_>> = list.into_iter().map(|v| Ok((vm.to_str(&v)?, v))).collect();
            texts.map(|mut texts| {
                texts.sort_by(|a, b| a.0.cmp(&b.0));
                texts.into_iter().map(|t| t.1).collect()
            })
        }
    } else {
        sort(vm, list, &mut |vm, a, b| {
            let v = vm.call(f, &Value::Undefined, &[a.clone(), b.clone()])?;
            let v = vm.to_number(&v)?;
            Ok(v.partial_cmp(&0.0).unwrap_or(Ordering::Equal))
        })
    };
    vm.release(place);
    result
}

fn search(vm: &mut Vm, a: &Args, last: bool) -> Res {
    let o = vm.to_object(&a.this)?;
    let len = length(vm, o)?;
    let want = a.get(vm, 0);
    if len == 0 {
        return Ok(Value::Num(-1.0));
    }
    let order: Box<dyn Iterator<Item = usize>> = if last {
        let from = if a.count > 1 { vm.to_integer(&a.get(vm, 1))? } else { len as f64 - 1.0 };
        let from = if from < 0.0 { len as f64 + from } else { from.min(len as f64 - 1.0) };
        if from < 0.0 {
            return Ok(Value::Num(-1.0));
        }
        Box::new((0..=from as usize).rev())
    } else {
        Box::new(vm.to_position(&a.get(vm, 1), len, 0)?..len)
    };
    if let Kind::Array(list) = &vm.obj(o).kind {
        let mut order = order;
        let found = order.find(|&i| list.get(i).is_some_and(|v| vm.strict_equals(v, &want)));
        return Ok(Value::Num(found.map_or(-1.0, |i| i as f64)));
    }
    for i in order {
        if let Some(v) = item(vm, o, i)? {
            if vm.strict_equals(&v, &want) {
                return Ok(Value::Num(i as f64));
            }
        }
    }
    Ok(Value::Num(-1.0))
}

fn check_compare(vm: &mut Vm, f: &Value) -> Res<()> {
    if f.is_undefined() || vm.is_callable(f) { Ok(()) } else { Err(vm.type_error("The comparison function must be either a function or undefined")) }
}

pub fn install(vm: &mut Vm) {
    let p = vm.protos;
    let c = class(vm, "Array", 1, p.array, |vm, a| {
        let list = match (a.count, a.get(vm, 0)) {
            (1, Value::Num(len)) => {
                if len < 0.0 || len.fract() != 0.0 || len > 4294967295.0 {
                    return Err(vm.range_error("Invalid array length"));
                }
                let o = vm.array(Vec::new());
                vm.set_length(o, &Value::Num(len))?;
                match &mut vm.obj_mut(o).kind {
                    Kind::Array(list) => std::mem::take(list),
                    _ => Vec::new(),
                }
            }
            _ => a.all(vm),
        };
        let proto = match &a.new_target {
            Some(t) => vm.proto_for(t, vm.protos.array)?,
            None => vm.protos.array,
        };
        Ok(vm.heap.alloc(Some(proto), Kind::Array(list)).into())
    });
    species(vm, c);
    methods(vm, c, &[("isArray", 1, |vm, a| Ok(Value::Bool(is_array(vm, &a.get(vm, 0)))))]);
    methods(vm, p.array, &[
        ("push", 1, |vm, a| {
            let new = a.all(vm);
            vm.heap.bytes += new.len() * 16;
            if let Some(list) = plain(vm, &a.this) {
                list.extend(new);
                return Ok(Value::Num(list.len() as f64));
            }
            let o = vm.to_object(&a.this)?;
            let mut len = length(vm, o)?;
            for v in new {
                set_item(vm, o, len, Some(v))?;
                len += 1;
            }
            set_length(vm, o, len)?;
            Ok(Value::Num(len as f64))
        }),
        ("pop", 0, |vm, a| {
            if let Some(list) = plain(vm, &a.this) {
                return Ok(list.pop().unwrap_or(Value::Undefined).or_undefined());
            }
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            if len == 0 {
                set_length(vm, o, 0)?;
                return Ok(Value::Undefined);
            }
            let v = item(vm, o, len - 1)?;
            set_item(vm, o, len - 1, None)?;
            set_length(vm, o, len - 1)?;
            Ok(v.unwrap_or(Value::Undefined))
        }),
        ("shift", 0, |vm, a| {
            if let Some(list) = plain(vm, &a.this) {
                return Ok(if list.is_empty() { Value::Undefined } else { list.remove(0).or_undefined() });
            }
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            if len == 0 {
                set_length(vm, o, 0)?;
                return Ok(Value::Undefined);
            }
            let first = item(vm, o, 0)?;
            for i in 1..len {
                let v = item(vm, o, i)?;
                set_item(vm, o, i - 1, v)?;
            }
            set_item(vm, o, len - 1, None)?;
            set_length(vm, o, len - 1)?;
            Ok(first.unwrap_or(Value::Undefined))
        }),
        ("unshift", 1, |vm, a| {
            let new = a.all(vm);
            vm.heap.bytes += new.len() * 16;
            if let Some(list) = plain(vm, &a.this) {
                list.splice(0..0, new);
                return Ok(Value::Num(list.len() as f64));
            }
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            for i in (0..len).rev() {
                let v = item(vm, o, i)?;
                set_item(vm, o, i + new.len(), v)?;
            }
            let count = new.len();
            for (i, v) in new.into_iter().enumerate() {
                set_item(vm, o, i, Some(v))?;
            }
            set_length(vm, o, len + count)?;
            Ok(Value::Num((len + count) as f64))
        }),
        ("slice", 2, slice),
        ("splice", 2, splice),
        ("concat", 1, concat),
        ("join", 1, |vm, a| {
            let o = vm.to_object(&a.this)?;
            let v = a.get(vm, 0);
            let separator = if v.is_undefined() { ",".into() } else { vm.to_str(&v)? };
            let len = length(vm, o)?;
            let Value::Obj(seen) = a.data(vm) else { return Ok(Value::Undefined) };
            join(vm, o, &separator, len, seen)
        }),
        ("reverse", 0, |vm, a| {
            if let Some(list) = plain(vm, &a.this) {
                list.reverse();
                return Ok(a.this.clone());
            }
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            for i in 0..len / 2 {
                let (x, y) = (item(vm, o, i)?, item(vm, o, len - 1 - i)?);
                set_item(vm, o, i, y)?;
                set_item(vm, o, len - 1 - i, x)?;
            }
            Ok(o.into())
        }),
        ("indexOf", 1, |vm, a| search(vm, a, false)),
        ("lastIndexOf", 1, |vm, a| search(vm, a, true)),
        ("includes", 1, |vm, a| {
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            let want = a.get(vm, 0);
            for i in vm.to_position(&a.get(vm, 1), len, 0)?..len {
                let key = key(vm, i);
                let v = vm.get_obj(o, key)?;
                if vm.is_same_zero(&v, &want) {
                    return Ok(Value::Bool(true));
                }
            }
            Ok(Value::Bool(false))
        }),
        ("fill", 1, |vm, a| {
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            let from = vm.to_position(&a.get(vm, 1), len, 0)?;
            let to = vm.to_position(&a.get(vm, 2), len, len)?;
            let v = a.get(vm, 0);
            for i in from..to {
                if let Some(place) = plain(vm, &o.into()).and_then(|l| l.get_mut(i)) {
                    *place = v.clone();
                } else {
                    set_item(vm, o, i, Some(v.clone()))?;
                }
            }
            Ok(o.into())
        }),
        ("sort", 1, |vm, a| {
            let f = a.get(vm, 0);
            check_compare(vm, &f)?;
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            let (mut list, mut undefined) = (Vec::new(), 0);
            for i in 0..len {
                match item(vm, o, i)? {
                    Some(Value::Undefined) => undefined += 1,
                    Some(v) => list.push(v),
                    None => {}
                }
            }
            let mut list = sorted(vm, list, &f)?;
            list.extend((0..undefined).map(|_| Value::Undefined));
            let holes = len - list.len();
            if let Some(to) = plain(vm, &o.into()).filter(|l| l.len() == len) {
                list.extend((0..holes).map(|_| Value::Empty));
                *to = list;
                return Ok(o.into());
            }
            let filled = list.len();
            for (i, v) in list.into_iter().enumerate() {
                set_item(vm, o, i, Some(v))?;
            }
            for i in filled..len {
                set_item(vm, o, i, None)?;
            }
            Ok(o.into())
        }),
        ("toString", 0, |vm, a| {
            let o = vm.to_object(&a.this)?;
            let f = vm.get_obj(o, n::join)?;
            if vm.is_callable(&f) { vm.call(&f, &o.into(), &[]) } else { Ok(vm.show(&a.this).into()) }
        }),
        ("keys", 0, |vm, a| {
            // The numbers are fetched as elements of an array that has only its length.
            let o = vm.to_object(&a.this)?;
            let len = length(vm, o)?;
            let list = (0..len).map(|i| Value::Num(i as f64)).collect();
            let array = vm.array(list);
            Ok(iterator(vm, Iter::Array { array, at: 0 }))
        }),
    ]);
    // What `join` is busy with.
    let seen = vm.array(Vec::new());
    if let Some(&Value::Obj(f)) = vm.obj(p.array).props.get(n::join).map(|(v, _)| v) {
        if let Kind::Native(f) = &mut vm.obj_mut(f).kind {
            f.data = seen.into();
        }
    }
    let values = vm.key("values");
    method(vm, p.array, values, 0, |vm, a| {
        let o = vm.to_object(&a.this)?;
        Ok(iterator(vm, Iter::Array { array: o, at: 0 }))
    });
    let f = vm.obj(p.array).props.get(values).map(|(v, _)| v.clone()).unwrap();
    vm.put(p.array, n::sym_iterator, f.clone(), HIDDEN);
    vm.put(p.typed, values, f.clone(), HIDDEN);
    vm.put(p.typed, n::sym_iterator, f, HIDDEN);
}
