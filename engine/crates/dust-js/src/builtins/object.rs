//! `Object`, `Reflect` and `Proxy`.

use super::{class, method, methods, namespace};
use crate::heap::*;
use crate::names::{Key, n};
use crate::vm::{Args, Res, Vm, Wanted};

/// Reads what `defineProperty` is told.
pub fn wanted_from(vm: &mut Vm, v: &Value) -> Res<Wanted> {
    let Value::Obj(o) = *v else {
        let what = vm.show(v);
        return Err(vm.type_error(format!("Property description must be an object: {what}")));
    };
    let mut find = |key: Key| -> Res<Option<Value>> { if vm.has(o, key)? { vm.get_obj(o, key).map(Some) } else { Ok(None) } };
    let (listed, changeable, value, writable) = (find(n::enumerable)?, find(n::configurable)?, find(n::value)?, find(n::writable)?);
    let (get, set) = (find(n::get)?, find(n::set)?);
    for f in get.iter().chain(&set) {
        if !f.is_undefined() && !vm.is_callable(f) {
            let what = vm.show(f);
            return Err(vm.type_error(format!("Getter must be a function: {what}")));
        }
    }
    if (get.is_some() || set.is_some()) && (value.is_some() || writable.is_some()) {
        return Err(vm.type_error("Invalid property descriptor. Cannot both specify accessors and a value or writable attribute"));
    }
    let flag = |v: Option<Value>| v.map(|v| vm.truthy(&v));
    Ok(Wanted { writable: flag(writable), listed: flag(listed), changeable: flag(changeable), value, get, set })
}

pub fn describe(vm: &mut Vm, w: &Wanted) -> Value {
    let o = vm.object();
    let mut put = |key: Key, v: Option<Value>| {
        if let Some(v) = v {
            vm.put(o, key, v, ALL);
        }
    };
    put(n::value, w.value.clone());
    put(n::writable, w.writable.map(Value::Bool));
    put(n::get, w.get.clone());
    put(n::set, w.set.clone());
    put(n::enumerable, w.listed.map(Value::Bool));
    put(n::configurable, w.changeable.map(Value::Bool));
    o.into()
}

fn description(vm: &mut Vm, o: Obj, key: Key) -> Res {
    let Some(slot) = vm.own(o, key)? else { return Ok(Value::Undefined) };
    let mut w = Wanted { listed: Some(slot.flags & LISTED != 0), changeable: Some(slot.flags & CHANGEABLE != 0), ..Wanted::default() };
    match &slot.value {
        Value::Accessor(pair) => (w.get, w.set) = (Some(pair.0.clone()), Some(pair.1.clone())),
        other => {
            let v = if let Value::Cell(_) = other { vm.get_obj(o, key)? } else { other.clone() };
            (w.value, w.writable) = (Some(v), Some(slot.flags & WRITABLE != 0));
        }
    }
    Ok(describe(vm, &w))
}

fn define_or_fail(vm: &mut Vm, o: Obj, key: Key, v: &Value) -> Res<()> {
    let wanted = wanted_from(vm, v)?;
    if vm.define(o, key, wanted)? {
        return Ok(());
    }
    let name = vm.names.text(key);
    Err(vm.type_error(format!("Cannot redefine property: {name}")))
}

fn define_all(vm: &mut Vm, o: Obj, all: &Value) -> Res<()> {
    let all = vm.to_object(all)?;
    for key in vm.own_keys(all)? {
        if vm.is_listed(all, key)? {
            let v = vm.get_obj(all, key)?;
            define_or_fail(vm, o, key, &v)?;
        }
    }
    Ok(())
}

/// Forbids to add, to delete and perhaps to change properties.
fn lock(vm: &mut Vm, v: Value, freeze: bool) -> Res {
    let Value::Obj(o) = v else { return Ok(v) };
    if matches!(vm.obj(o).kind, Kind::Typed(_)) && freeze {
        return Err(vm.type_error("Cannot freeze array buffer views with elements"));
    }
    if !vm.prevent_extensions(o)? {
        return Err(vm.type_error("Cannot prevent extensions"));
    }
    if matches!(vm.obj(o).kind, Kind::Proxy(_)) {
        for key in vm.own_keys(o)? {
            vm.define(o, key, Wanted { changeable: Some(false), writable: freeze.then_some(false), ..Wanted::default() })?;
        }
        return Ok(v);
    }
    vm.own_keys(o)?;
    let object = vm.obj_mut(o);
    object.lock = object.lock.max(1 + freeze as u8);
    object.props.each_flags(|v, flags| {
        *flags &= !CHANGEABLE;
        if freeze && !matches!(v, Value::Accessor(_)) {
            *flags &= !WRITABLE;
        }
    });
    Ok(v)
}

fn is_locked(vm: &mut Vm, v: &Value, frozen: bool) -> Res {
    let Value::Obj(o) = *v else { return Ok(Value::Bool(true)) };
    if vm.is_extensible(o)? {
        return Ok(Value::Bool(false));
    }
    for key in vm.own_keys(o)? {
        if let Some(slot) = vm.own(o, key)? {
            if slot.flags & CHANGEABLE != 0 || frozen && slot.flags & WRITABLE != 0 && !matches!(slot.value, Value::Accessor(_)) {
                return Ok(Value::Bool(false));
            }
        }
    }
    Ok(Value::Bool(true))
}

fn list(vm: &mut Vm, a: &Args, what: What) -> Res {
    let o = vm.to_object(&a.get(vm, 0))?;
    let mut out = Vec::new();
    for key in vm.own_keys(o)? {
        if key.is_symbol() || !vm.is_listed(o, key)? {
            continue;
        }
        let name = vm.key_value(key);
        let item = match what {
            What::Keys => name,
            What::Values => vm.get_obj(o, key)?,
            What::Both => {
                let v = vm.get_obj(o, key)?;
                vm.array(vec![name, v]).into()
            }
        };
        if let Value::Obj(o) = item {
            vm.heap.kept.push(o);
        }
        out.push(item);
    }
    Ok(vm.array(out).into())
}

fn own_list(vm: &mut Vm, a: &Args, symbols: bool) -> Res {
    let o = vm.to_object(&a.get(vm, 0))?;
    let keys = vm.own_keys(o)?;
    let names = keys.into_iter().filter(|k| k.is_symbol() == symbols).map(|k| vm.key_value(k)).collect();
    Ok(vm.array(names).into())
}

fn proto_from(vm: &mut Vm, v: &Value) -> Res<Option<Obj>> {
    match v {
        Value::Obj(o) => Ok(Some(*o)),
        Value::Null => Ok(None),
        _ => {
            let what = vm.show(v);
            Err(vm.type_error(format!("Object prototype may only be an Object or null: {what}")))
        }
    }
}

fn has_own(vm: &mut Vm, o: &Value, key: &Value) -> Res {
    let key = vm.to_key(key)?;
    let o = vm.to_object(o)?;
    Ok(Value::Bool(vm.own(o, key)?.is_some()))
}

fn target(vm: &mut Vm, a: &Args) -> Res<Obj> {
    match a.get(vm, 0) {
        Value::Obj(o) => Ok(o),
        _ => Err(vm.type_error("Reflect method called on non-object")),
    }
}

pub fn install(vm: &mut Vm) {
    let p = vm.protos;
    let c = class(vm, "Object", 1, p.object, |vm, a| {
        let v = a.get(vm, 0);
        if let (Some(Value::Obj(t)), true) = (&a.new_target, v.is_nothing()) {
            let proto = vm.proto_for(&Value::Obj(*t), vm.protos.object)?;
            return Ok(vm.heap.alloc(Some(proto), Kind::Plain).into());
        }
        if v.is_nothing() { Ok(vm.object().into()) } else { Ok(vm.to_object(&v)?.into()) }
    });
    methods(vm, c, &[
        ("keys", 1, |vm, a| list(vm, a, What::Keys)),
        ("values", 1, |vm, a| list(vm, a, What::Values)),
        ("entries", 1, |vm, a| list(vm, a, What::Both)),
        ("assign", 2, |vm, a| {
            let first = a.get(vm, 0);
            let to = Value::Obj(vm.to_object(&first)?);
            for source in a.from(vm, 1) {
                if source.is_nothing() {
                    continue;
                }
                let from = vm.to_object(&source)?;
                for key in vm.own_keys(from)? {
                    if vm.is_listed(from, key)? {
                        let v = vm.get_obj(from, key)?;
                        vm.set_or_fail(&to, key, v)?;
                    }
                }
            }
            Ok(to)
        }),
        ("create", 2, |vm, a| {
            let proto = a.get(vm, 0);
            let proto = proto_from(vm, &proto)?;
            let o = vm.heap.alloc(proto, Kind::Plain);
            let all = a.get(vm, 1);
            if !all.is_undefined() {
                define_all(vm, o, &all)?;
            }
            Ok(o.into())
        }),
        ("defineProperty", 3, |vm, a| {
            let Value::Obj(o) = a.get(vm, 0) else { return Err(vm.type_error("Object.defineProperty called on non-object")) };
            let key = vm.to_key(&a.get(vm, 1))?;
            define_or_fail(vm, o, key, &a.get(vm, 2))?;
            Ok(o.into())
        }),
        ("defineProperties", 2, |vm, a| {
            let Value::Obj(o) = a.get(vm, 0) else { return Err(vm.type_error("Object.defineProperties called on non-object")) };
            define_all(vm, o, &a.get(vm, 1))?;
            Ok(o.into())
        }),
        ("getOwnPropertyDescriptor", 2, |vm, a| {
            let o = vm.to_object(&a.get(vm, 0))?;
            let key = vm.to_key(&a.get(vm, 1))?;
            description(vm, o, key)
        }),
        ("getOwnPropertyDescriptors", 1, |vm, a| {
            let o = vm.to_object(&a.get(vm, 0))?;
            let out = vm.object();
            for key in vm.own_keys(o)? {
                let d = description(vm, o, key)?;
                vm.put(out, key, d, ALL);
            }
            Ok(out.into())
        }),
        ("getOwnPropertyNames", 1, |vm, a| own_list(vm, a, false)),
        ("getOwnPropertySymbols", 1, |vm, a| own_list(vm, a, true)),
        ("getPrototypeOf", 1, |vm, a| {
            let v = a.get(vm, 0);
            if let Value::Obj(o) = v {
                return Ok(vm.proto(o)?.into());
            }
            match vm.proto_of_value(&v) {
                Some(p) => Ok(p.into()),
                None => Err(vm.type_error("Cannot convert undefined or null to object")),
            }
        }),
        ("setPrototypeOf", 2, |vm, a| {
            let v = a.get(vm, 0);
            let proto = a.get(vm, 1);
            let proto = proto_from(vm, &proto)?;
            if let Value::Obj(o) = v {
                if !vm.set_proto(o, proto)? {
                    return Err(vm.type_error("Cannot set this prototype: the object is not extensible, or it would be its own"));
                }
            }
            Ok(v)
        }),
        ("freeze", 1, |vm, a| lock(vm, a.get(vm, 0), true)),
        ("seal", 1, |vm, a| lock(vm, a.get(vm, 0), false)),
        ("preventExtensions", 1, |vm, a| {
            let v = a.get(vm, 0);
            if let Value::Obj(o) = v {
                vm.prevent_extensions(o)?;
            }
            Ok(v)
        }),
        ("isFrozen", 1, |vm, a| is_locked(vm, &a.get(vm, 0), true)),
        ("isSealed", 1, |vm, a| is_locked(vm, &a.get(vm, 0), false)),
        ("isExtensible", 1, |vm, a| match a.get(vm, 0) {
            Value::Obj(o) => vm.is_extensible(o).map(Value::Bool),
            _ => Ok(Value::Bool(false)),
        }),
        ("is", 2, |vm, a| Ok(Value::Bool(vm.is_same(&a.get(vm, 0), &a.get(vm, 1))))),
        ("hasOwn", 2, |vm, a| has_own(vm, &a.get(vm, 0), &a.get(vm, 1))),
    ]);
    methods(vm, p.object, &[
        ("hasOwnProperty", 1, |vm, a| has_own(vm, &a.this, &a.get(vm, 0))),
        ("isPrototypeOf", 1, |vm, a| {
            let (Value::Obj(v), this) = (a.get(vm, 0), vm.to_object(&a.this)?) else { return Ok(Value::Bool(false)) };
            let mut at = vm.proto(v)?;
            while let Some(o) = at {
                if o == this {
                    return Ok(Value::Bool(true));
                }
                at = vm.proto(o)?;
            }
            Ok(Value::Bool(false))
        }),
        ("propertyIsEnumerable", 1, |vm, a| {
            let key = vm.to_key(&a.get(vm, 0))?;
            let o = vm.to_object(&a.this)?;
            Ok(Value::Bool(vm.is_listed(o, key)?))
        }),
        ("toString", 0, |vm, a| {
            let builtin = match &a.this {
                Value::Undefined => return Ok("[object Undefined]".into()),
                Value::Null => return Ok("[object Null]".into()),
                v if vm.is_callable(v) => "Function",
                v => {
                    let o = vm.to_object(v)?;
                    match &vm.obj(o).kind {
                        Kind::Array(_) => "Array",
                        Kind::Arguments(_) => "Arguments",
                        Kind::Error => "Error",
                        Kind::Boxed(Value::Str(_)) => "String",
                        Kind::Boxed(Value::Num(_)) => "Number",
                        Kind::Boxed(Value::Bool(_)) => "Boolean",
                        Kind::Date(_) => "Date",
                        Kind::Regex(_) => "RegExp",
                        _ => "Object",
                    }
                }
            };
            Ok(match vm.get(&a.this, n::sym_to_string_tag)? {
                Value::Str(tag) => format!("[object {tag}]"),
                _ => format!("[object {builtin}]"),
            }
            .into())
        }),
        ("toLocaleString", 0, |vm, a| vm.call_method(&a.this, n::to_string, &[])),
        ("valueOf", 0, |vm, a| Ok(vm.to_object(&a.this)?.into())),
        ("__defineGetter__", 2, |vm, a| {
            let (o, key) = (vm.to_object(&a.this)?, vm.to_key(&a.get(vm, 0))?);
            vm.define(o, key, Wanted { get: Some(a.get(vm, 1)), listed: Some(true), changeable: Some(true), ..Wanted::default() })?;
            Ok(Value::Undefined)
        }),
        ("__defineSetter__", 2, |vm, a| {
            let (o, key) = (vm.to_object(&a.this)?, vm.to_key(&a.get(vm, 0))?);
            vm.define(o, key, Wanted { set: Some(a.get(vm, 1)), listed: Some(true), changeable: Some(true), ..Wanted::default() })?;
            Ok(Value::Undefined)
        }),
    ]);
    let get = vm.native(n::proto, 0, |vm, a| {
        let o = vm.to_object(&a.this)?;
        Ok(match vm.obj(o).kind {
            Kind::Boxed(_) if !matches!(a.this, Value::Obj(_)) => vm.obj(o).proto,
            _ => vm.proto(o)?,
        }
        .into())
    });
    let set = vm.native(n::proto, 1, |vm, a| {
        let proto = a.get(vm, 0);
        if let (Value::Obj(o), Value::Obj(_) | Value::Null) = (&a.this, &proto) {
            if !vm.set_proto(*o, proto.as_obj())? {
                return Err(vm.type_error("Cyclic __proto__ value"));
            }
        }
        Ok(Value::Undefined)
    });
    vm.put(p.object, n::proto, Value::Accessor(std::rc::Rc::new((get.into(), set.into()))), CHANGEABLE);

    let reflect = namespace(vm, "Reflect");
    methods(vm, reflect, &[
        ("get", 2, |vm, a| {
            let (o, key) = (target(vm, a)?, vm.to_key(&a.get(vm, 1))?);
            let receiver = if a.count > 2 { a.get(vm, 2) } else { o.into() };
            vm.get_from(o, &receiver, key)
        }),
        ("set", 3, |vm, a| {
            let (o, key) = (target(vm, a)?, vm.to_key(&a.get(vm, 1))?);
            let receiver = if a.count > 3 { a.get(vm, 3) } else { o.into() };
            vm.set_on(o, key, a.get(vm, 2), &receiver).map(Value::Bool)
        }),
        ("has", 2, |vm, a| {
            let (o, key) = (target(vm, a)?, vm.to_key(&a.get(vm, 1))?);
            vm.has(o, key).map(Value::Bool)
        }),
        ("deleteProperty", 2, |vm, a| {
            let (o, key) = (target(vm, a)?, vm.to_key(&a.get(vm, 1))?);
            vm.delete(o, key).map(Value::Bool)
        }),
        ("defineProperty", 3, |vm, a| {
            let (o, key) = (target(vm, a)?, vm.to_key(&a.get(vm, 1))?);
            let wanted = wanted_from(vm, &a.get(vm, 2))?;
            vm.define(o, key, wanted).map(Value::Bool)
        }),
        ("getOwnPropertyDescriptor", 2, |vm, a| {
            let (o, key) = (target(vm, a)?, vm.to_key(&a.get(vm, 1))?);
            description(vm, o, key)
        }),
        ("ownKeys", 1, |vm, a| {
            let o = target(vm, a)?;
            let keys = vm.own_keys(o)?.into_iter().map(|k| vm.key_value(k)).collect();
            Ok(vm.array(keys).into())
        }),
        ("getPrototypeOf", 1, |vm, a| {
            let o = target(vm, a)?;
            Ok(vm.proto(o)?.into())
        }),
        ("setPrototypeOf", 2, |vm, a| {
            let o = target(vm, a)?;
            let proto = a.get(vm, 1);
            let proto = proto_from(vm, &proto)?;
            vm.set_proto(o, proto).map(Value::Bool)
        }),
        ("isExtensible", 1, |vm, a| {
            let o = target(vm, a)?;
            vm.is_extensible(o).map(Value::Bool)
        }),
        ("preventExtensions", 1, |vm, a| {
            let o = target(vm, a)?;
            vm.prevent_extensions(o).map(Value::Bool)
        }),
        ("apply", 3, |vm, a| {
            let args = vm.list_from(&a.get(vm, 2))?;
            vm.call(&a.get(vm, 0), &a.get(vm, 1), &args)
        }),
        ("construct", 2, |vm, a| {
            let args = vm.list_from(&a.get(vm, 1))?;
            let f = a.get(vm, 0);
            let new_target = if a.count > 2 { a.get(vm, 2) } else { f.clone() };
            if !vm.is_constructor(&new_target) {
                return Err(vm.type_error("The new target is not a constructor"));
            }
            vm.construct(&f, &args, &new_target)
        }),
    ]);

    fn make_proxy(vm: &mut Vm, a: &Args) -> Res<Obj> {
        match (a.get(vm, 0), a.get(vm, 1)) {
            (Value::Obj(target), Value::Obj(handler)) => Ok(vm.heap.alloc(None, Kind::Proxy(Some((target, handler))))),
            _ => Err(vm.type_error("Cannot create proxy with a non-object as target or handler")),
        }
    }
    let unused = vm.object();
    let c = class(vm, "Proxy", 2, unused, |vm, a| {
        if a.new_target.is_none() {
            return Err(vm.type_error("Constructor Proxy requires 'new'"));
        }
        make_proxy(vm, a).map(Value::Obj)
    });
    vm.obj_mut(c).props.remove(n::prototype);
    let key = vm.key("revocable");
    method(vm, c, key, 2, |vm, a| {
        let proxy = make_proxy(vm, a)?;
        let revoke = vm.native_with(
            n::empty,
            0,
            |vm, a| {
                if let Value::Obj(p) = a.data(vm) {
                    vm.obj_mut(p).kind = Kind::Proxy(None);
                }
                Ok(Value::Undefined)
            },
            proxy.into(),
            Special::No,
        );
        let o = vm.object();
        vm.put_named(o, "proxy", proxy);
        vm.put_named(o, "revoke", revoke);
        Ok(o.into())
    });
}
