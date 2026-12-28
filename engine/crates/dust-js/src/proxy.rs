//! Objects whose behaviour a script decides.

use crate::builtins::object::{describe, wanted_from};
use crate::heap::*;
use crate::names::{Key, n};
use crate::vm::{Res, Vm, Wanted};

/// The target, the handler, and the function in it that is asked, if there is one.
fn trap(vm: &mut Vm, o: Obj, name: Key) -> Res<(Obj, Value, Option<Value>)> {
    vm.check_depth()?;
    let Kind::Proxy(Some((target, handler))) = vm.obj(o).kind else {
        let name = vm.names.text(name);
        return Err(vm.type_error(format!("Cannot perform '{name}' on a proxy that has been revoked")));
    };
    let f = vm.get_obj(handler, name)?;
    if f.is_nothing() {
        return Ok((target, handler.into(), None));
    }
    if !vm.is_callable(&f) {
        let name = vm.names.text(name);
        return Err(vm.type_error(format!("The trap '{name}' is not a function")));
    }
    Ok((target, handler.into(), Some(f)))
}

fn ask(vm: &mut Vm, f: &Value, handler: &Value, args: &[Value]) -> Res<bool> {
    let result = vm.call(f, handler, args)?;
    Ok(vm.truthy(&result))
}

pub fn own(vm: &mut Vm, o: Obj, key: Key) -> Res<Option<Slot>> {
    let (target, handler, Some(f)) = trap(vm, o, n::get_own_property_descriptor)? else {
        let Kind::Proxy(Some((target, _))) = vm.obj(o).kind else { return Ok(None) };
        return vm.own(target, key);
    };
    let result = vm.call(&f, &handler, &[target.into(), vm.key_value(key)])?;
    if result.is_undefined() {
        return Ok(None);
    }
    let w = wanted_from(vm, &result)?;
    let flag = |w: Option<bool>, f: u8| if w == Some(true) { f } else { 0 };
    let flags = flag(w.writable, WRITABLE) | flag(w.listed, LISTED) | flag(w.changeable, CHANGEABLE);
    let value = if w.get.is_some() || w.set.is_some() {
        Value::Accessor(std::rc::Rc::new((w.get.unwrap_or(Value::Undefined), w.set.unwrap_or(Value::Undefined))))
    } else {
        w.value.unwrap_or(Value::Undefined)
    };
    Ok(Some(Slot { value, flags }))
}

pub fn get(vm: &mut Vm, o: Obj, key: Key, receiver: &Value) -> Res {
    match trap(vm, o, n::get)? {
        (target, handler, Some(f)) => vm.call(&f, &handler, &[target.into(), vm.key_value(key), receiver.clone()]),
        (target, ..) => vm.get_from(target, receiver, key),
    }
}

pub fn set(vm: &mut Vm, o: Obj, key: Key, value: Value, receiver: &Value) -> Res<bool> {
    match trap(vm, o, n::set)? {
        (target, handler, Some(f)) => ask(vm, &f, &handler, &[target.into(), vm.key_value(key), value, receiver.clone()]),
        (target, ..) => vm.set_on(target, key, value, receiver),
    }
}

pub fn define(vm: &mut Vm, o: Obj, key: Key, wanted: Wanted) -> Res<bool> {
    match trap(vm, o, n::define_property)? {
        (target, handler, Some(f)) => {
            let what = describe(vm, &wanted);
            ask(vm, &f, &handler, &[target.into(), vm.key_value(key), what])
        }
        (target, ..) => vm.define(target, key, wanted),
    }
}

pub fn has(vm: &mut Vm, o: Obj, key: Key) -> Res<bool> {
    match trap(vm, o, n::has)? {
        (target, handler, Some(f)) => ask(vm, &f, &handler, &[target.into(), vm.key_value(key)]),
        (target, ..) => vm.has(target, key),
    }
}

pub fn delete(vm: &mut Vm, o: Obj, key: Key) -> Res<bool> {
    match trap(vm, o, n::delete_property)? {
        (target, handler, Some(f)) => ask(vm, &f, &handler, &[target.into(), vm.key_value(key)]),
        (target, ..) => vm.delete(target, key),
    }
}

pub fn keys(vm: &mut Vm, o: Obj) -> Res<Vec<Key>> {
    match trap(vm, o, n::own_keys)? {
        (target, handler, Some(f)) => {
            let result = vm.call(&f, &handler, &[target.into()])?;
            let list = vm.list_from(&result)?;
            list.iter().map(|v| vm.to_key(v)).collect()
        }
        (target, ..) => vm.own_keys(target),
    }
}

pub fn proto(vm: &mut Vm, o: Obj) -> Res<Option<Obj>> {
    match trap(vm, o, n::get_prototype_of)? {
        (target, handler, Some(f)) => Ok(vm.call(&f, &handler, &[target.into()])?.as_obj()),
        (target, ..) => vm.proto(target),
    }
}

pub fn set_proto(vm: &mut Vm, o: Obj, proto: Option<Obj>) -> Res<bool> {
    match trap(vm, o, n::set_prototype_of)? {
        (target, handler, Some(f)) => ask(vm, &f, &handler, &[target.into(), proto.into()]),
        (target, ..) => vm.set_proto(target, proto),
    }
}

pub fn is_extensible(vm: &mut Vm, o: Obj) -> Res<bool> {
    match trap(vm, o, n::is_extensible)? {
        (target, handler, Some(f)) => ask(vm, &f, &handler, &[target.into()]),
        (target, ..) => vm.is_extensible(target),
    }
}

pub fn prevent_extensions(vm: &mut Vm, o: Obj) -> Res<bool> {
    match trap(vm, o, n::prevent_extensions)? {
        (target, handler, Some(f)) => ask(vm, &f, &handler, &[target.into()]),
        (target, ..) => vm.prevent_extensions(target),
    }
}

pub fn call(vm: &mut Vm, o: Obj, this: &Value, args: Vec<Value>) -> Res {
    match trap(vm, o, n::apply)? {
        (target, handler, Some(f)) => {
            let list = vm.array(args);
            vm.call(&f, &handler, &[target.into(), this.clone(), list.into()])
        }
        (target, ..) => vm.call(&target.into(), this, &args),
    }
}

pub fn construct(vm: &mut Vm, o: Obj, args: Vec<Value>, new_target: &Value) -> Res {
    match trap(vm, o, n::construct)? {
        (target, handler, Some(f)) => {
            let list = vm.array(args);
            let result = vm.call(&f, &handler, &[target.into(), list.into(), new_target.clone()])?;
            if let Value::Obj(_) = result { Ok(result) } else { Err(vm.type_error("proxy [[Construct]] must return an object")) }
        }
        (target, ..) => {
            let new_target = if new_target.as_obj() == Some(o) { target.into() } else { new_target.clone() };
            vm.construct(&target.into(), &args, &new_target)
        }
    }
}

impl Vm {
    pub fn is_extensible(&mut self, o: Obj) -> Res<bool> {
        if matches!(self.obj(o).kind, Kind::Proxy(_)) { is_extensible(self, o) } else { Ok(self.obj(o).extensible) }
    }

    pub fn prevent_extensions(&mut self, o: Obj) -> Res<bool> {
        if matches!(self.obj(o).kind, Kind::Proxy(_)) {
            return prevent_extensions(self, o);
        }
        self.obj_mut(o).extensible = false;
        Ok(true)
    }
}
