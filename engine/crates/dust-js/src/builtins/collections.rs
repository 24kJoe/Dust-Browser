//! `Map`, `Set` and those that do not keep what is in them.

use super::{class, getter, iterator, method, methods, species};
use crate::heap::*;
use crate::names::{QuickMap, n};
use crate::vm::{Args, Res, Vm};

fn table<'a>(vm: &'a mut Vm, a: &Args, map: bool) -> Res<&'a mut Table> {
    let found = a.this.as_obj().filter(|&o| matches!((&vm.obj(o).kind, map), (Kind::Map(_), true) | (Kind::Set(_), false)));
    let Some(o) = found else { return Err(vm.type_error(format!("Method called on incompatible receiver, not a {}", if map { "Map" } else { "Set" }))) };
    match &mut vm.obj_mut(o).kind {
        Kind::Map(t) | Kind::Set(t) => Ok(t),
        _ => unreachable!("it was just looked at"),
    }
}

fn weak<'a>(vm: &'a mut Vm, a: &Args) -> Res<&'a mut QuickMap<u32, Value>> {
    let Some(o) = a.this.as_obj().filter(|&o| matches!(vm.obj(o).kind, Kind::Weak(_))) else {
        return Err(vm.type_error("Method called on incompatible receiver"));
    };
    match &mut vm.obj_mut(o).kind {
        Kind::Weak(t) => Ok(t),
        _ => unreachable!("it was just looked at"),
    }
}

/// Makes one and fills it through its own `set` or `add`, as others may have changed that.
fn make(vm: &mut Vm, a: &Args, usual: Obj, kind: Kind, pairs: bool) -> Res {
    let Some(new_target) = a.new_target.clone() else { return Err(vm.type_error("Constructor requires 'new'")) };
    let proto = vm.proto_for(&new_target, usual)?;
    let o = vm.heap.alloc(Some(proto), kind);
    let source = a.get(vm, 0);
    if source.is_nothing() {
        return Ok(o.into());
    }
    let add = vm.get_obj(o, if pairs { n::set } else { n::add })?;
    let iter = vm.iterate(&source)?;
    while let Some(v) = vm.advance(&iter)? {
        let args = if pairs {
            let Value::Obj(pair) = v else {
                let what = vm.show(&v);
                let _ = vm.close_iterator(&iter);
                return Err(vm.type_error(format!("Iterator value {what} is not an entry object")));
            };
            let zero = crate::names::Key::index(0).unwrap();
            vec![vm.get_obj(pair, zero)?, vm.get_obj(pair, crate::names::Key::index(1).unwrap())?]
        } else {
            vec![v]
        };
        if let Err(e) = vm.call(&add, &o.into(), &args) {
            let _ = vm.close_iterator(&iter);
            return Err(e);
        }
    }
    Ok(o.into())
}

fn for_each(vm: &mut Vm, a: &Args, map: bool) -> Res {
    table(vm, a, map)?;
    let (f, this) = (a.get(vm, 0), a.get(vm, 1));
    if !vm.is_callable(&f) {
        let what = vm.show(&f);
        return Err(vm.type_error(format!("{what} is not a function")));
    }
    let mut at = 0;
    while let Some((next, k, v)) = table(vm, a, map)?.from(at) {
        let args = [v.clone(), k.clone(), a.this.clone()];
        let args = if map { args } else { [args[1].clone(), args[1].clone(), args[2].clone()] };
        at = next;
        vm.call(&f, &this, &args)?;
    }
    Ok(Value::Undefined)
}

fn walk(vm: &mut Vm, a: &Args, map: bool, what: What) -> Res {
    table(vm, a, map)?;
    let table = a.this.as_obj().unwrap();
    Ok(iterator(vm, Iter::Table { table, at: 0, what }))
}

fn weak_key(vm: &mut Vm, v: &Value) -> Res<u32> {
    match v {
        Value::Obj(o) => Ok(o.0),
        _ => {
            let what = vm.show(v);
            Err(vm.type_error(format!("Invalid value used as weak map key: {what}")))
        }
    }
}

pub fn install(vm: &mut Vm) {
    let p = vm.protos;
    let c = class(vm, "Map", 0, p.map, |vm, a| make(vm, a, vm.protos.map, Kind::Map(Box::default()), true));
    species(vm, c);
    methods(vm, p.map, &[
        ("get", 1, |vm, a| {
            let key = a.get(vm, 0);
            Ok(table(vm, a, true)?.get(&key).cloned().unwrap_or(Value::Undefined))
        }),
        ("set", 2, |vm, a| {
            let (key, value) = (a.get(vm, 0), a.get(vm, 1));
            table(vm, a, true)?.put(key, value);
            vm.heap.bytes += 80;
            Ok(a.this.clone())
        }),
        ("has", 1, |vm, a| {
            let key = a.get(vm, 0);
            Ok(Value::Bool(table(vm, a, true)?.has(&key)))
        }),
        ("delete", 1, |vm, a| {
            let key = a.get(vm, 0);
            Ok(Value::Bool(table(vm, a, true)?.remove(&key)))
        }),
        ("clear", 0, |vm, a| {
            table(vm, a, true)?.clear();
            Ok(Value::Undefined)
        }),
        ("forEach", 1, |vm, a| for_each(vm, a, true)),
        ("keys", 0, |vm, a| walk(vm, a, true, What::Keys)),
        ("values", 0, |vm, a| walk(vm, a, true, What::Values)),
        ("entries", 0, |vm, a| walk(vm, a, true, What::Both)),
    ]);
    getter(vm, p.map, "size", |vm, a| Ok(Value::Num(table(vm, a, true)?.len() as f64)));
    method(vm, p.map, n::sym_iterator, 0, |vm, a| walk(vm, a, true, What::Both));

    let c = class(vm, "Set", 0, p.set, |vm, a| make(vm, a, vm.protos.set, Kind::Set(Box::default()), false));
    species(vm, c);
    methods(vm, p.set, &[
        ("add", 1, |vm, a| {
            let key = a.get(vm, 0);
            table(vm, a, false)?.put(key, Value::Undefined);
            vm.heap.bytes += 80;
            Ok(a.this.clone())
        }),
        ("has", 1, |vm, a| {
            let key = a.get(vm, 0);
            Ok(Value::Bool(table(vm, a, false)?.has(&key)))
        }),
        ("delete", 1, |vm, a| {
            let key = a.get(vm, 0);
            Ok(Value::Bool(table(vm, a, false)?.remove(&key)))
        }),
        ("clear", 0, |vm, a| {
            table(vm, a, false)?.clear();
            Ok(Value::Undefined)
        }),
        ("forEach", 1, |vm, a| for_each(vm, a, false)),
        ("keys", 0, |vm, a| walk(vm, a, false, What::Keys)),
        ("values", 0, |vm, a| walk(vm, a, false, What::Keys)),
        ("entries", 0, |vm, a| walk(vm, a, false, What::Both)),
    ]);
    getter(vm, p.set, "size", |vm, a| Ok(Value::Num(table(vm, a, false)?.len() as f64)));
    method(vm, p.set, n::sym_iterator, 0, |vm, a| walk(vm, a, false, What::Keys));

    class(vm, "WeakMap", 0, p.weak_map, |vm, a| make(vm, a, vm.protos.weak_map, Kind::Weak(Box::default()), true));
    methods(vm, p.weak_map, &[
        ("get", 1, |vm, a| {
            let key = a.get(vm, 0).as_obj();
            let t = weak(vm, a)?;
            Ok(key.and_then(|k| t.get(&k.0)).cloned().unwrap_or(Value::Undefined))
        }),
        ("set", 2, |vm, a| {
            let (key, value) = (a.get(vm, 0), a.get(vm, 1));
            let key = weak_key(vm, &key)?;
            weak(vm, a)?.insert(key, value);
            vm.heap.bytes += 40;
            Ok(a.this.clone())
        }),
    ]);
    class(vm, "WeakSet", 0, p.weak_set, |vm, a| make(vm, a, vm.protos.weak_set, Kind::Weak(Box::default()), false));
    methods(vm, p.weak_set, &[("add", 1, |vm, a| {
        let key = a.get(vm, 0);
        let key = weak_key(vm, &key)?;
        weak(vm, a)?.insert(key, Value::Undefined);
        vm.heap.bytes += 40;
        Ok(a.this.clone())
    })]);
    for o in [p.weak_map, p.weak_set] {
        methods(vm, o, &[
            ("has", 1, |vm, a| {
                let key = a.get(vm, 0).as_obj();
                let t = weak(vm, a)?;
                Ok(Value::Bool(key.is_some_and(|k| t.contains_key(&k.0))))
            }),
            ("delete", 1, |vm, a| {
                let key = a.get(vm, 0).as_obj();
                let t = weak(vm, a)?;
                Ok(Value::Bool(key.is_some_and(|k| t.remove(&k.0).is_some())))
            }),
        ]);
    }
    class(vm, "WeakRef", 1, p.weak_ref, |vm, a| {
        let (Value::Obj(target), Some(t)) = (a.get(vm, 0), a.new_target.clone()) else { return Err(vm.type_error("WeakRef: target must be an object")) };
        let proto = vm.proto_for(&t, vm.protos.weak_ref)?;
        Ok(vm.heap.alloc(Some(proto), Kind::WeakRef(Some(target))).into())
    });
    methods(vm, p.weak_ref, &[("deref", 0, |vm, a| {
        Ok(match a.this.as_obj().map(|o| &vm.obj(o).kind) {
            Some(Kind::WeakRef(Some(o))) => Value::Obj(*o),
            _ => Value::Undefined,
        })
    })]);
}
