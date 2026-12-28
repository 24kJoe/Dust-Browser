//! Bytes: `ArrayBuffer`, typed arrays and `DataView`.

use std::rc::Rc;

use crate::big::Big;
use crate::builtins::{class, getter, methods, species};
use crate::heap::*;
use crate::names::n;
use crate::number::{to_int32, to_uint32};
use crate::vm::{Args, Res, Vm};

fn bytes(vm: &Vm, buffer: Obj) -> &[u8] {
    if let Kind::Buffer(b) = &vm.obj(buffer).kind { b } else { &[] }
}

fn decode(element: Element, b: &[u8]) -> Value {
    Value::Num(match element {
        Element::I8 => b[0] as i8 as f64,
        Element::U8 | Element::Clamped | Element::Raw => b[0] as f64,
        Element::I16 => i16::from_le_bytes([b[0], b[1]]) as f64,
        Element::U16 => u16::from_le_bytes([b[0], b[1]]) as f64,
        Element::I32 => i32::from_le_bytes(b.try_into().unwrap()) as f64,
        Element::U32 => u32::from_le_bytes(b.try_into().unwrap()) as f64,
        Element::F32 => f32::from_le_bytes(b.try_into().unwrap()) as f64,
        Element::F64 => f64::from_le_bytes(b.try_into().unwrap()),
        Element::BigI64 => return Value::Big(Rc::new(Big::from_i64(i64::from_le_bytes(b.try_into().unwrap())))),
        Element::BigU64 => return Value::Big(Rc::new(Big::from_u64(u64::from_le_bytes(b.try_into().unwrap())))),
    })
}

fn encode(vm: &mut Vm, element: Element, v: &Value) -> Res<([u8; 8], usize)> {
    let mut out = [0; 8];
    if matches!(element, Element::BigI64 | Element::BigU64) {
        return Ok((vm.to_big(v)?.to_u64().to_le_bytes(), 8));
    }
    let v = vm.to_number(v)?;
    match element {
        Element::I8 | Element::U8 | Element::Raw => out[0] = to_int32(v) as u8,
        // Halves go to the even number.
        Element::Clamped => out[0] = v.round_ties_even() as u8,
        Element::I16 | Element::U16 => out[..2].copy_from_slice(&(to_int32(v) as u16).to_le_bytes()),
        Element::I32 | Element::U32 => out[..4].copy_from_slice(&to_uint32(v).to_le_bytes()),
        Element::F32 => out[..4].copy_from_slice(&(v as f32).to_le_bytes()),
        _ => out = v.to_le_bytes(),
    }
    Ok((out, element.size()))
}

pub fn read(vm: &Vm, t: &Typed, i: usize) -> Option<Value> {
    if i >= t.length {
        return None;
    }
    let size = t.element.size();
    let at = t.offset + i * size;
    Some(decode(t.element, bytes(vm, t.buffer).get(at..at + size)?))
}

pub fn write(vm: &mut Vm, t: &Typed, i: usize, v: &Value) -> Res<()> {
    let (b, size) = encode(vm, t.element, v)?;
    if i < t.length {
        let at = t.offset + i * size;
        if let Kind::Buffer(all) = &mut vm.obj_mut(t.buffer).kind {
            if let Some(place) = all.get_mut(at..at + size) {
                place.copy_from_slice(&b[..size]);
            }
        }
    }
    Ok(())
}

impl Vm {
    pub fn buffer(&mut self, bytes: Vec<u8>) -> Obj {
        self.heap.bytes += bytes.len();
        self.heap.alloc(Some(self.protos.buffer), Kind::Buffer(bytes))
    }

    pub fn bytes_array(&mut self, bytes: Vec<u8>) -> Obj {
        let length = bytes.len();
        let buffer = self.buffer(bytes);
        self.heap.alloc(Some(self.protos.u8), Kind::Typed(Typed { buffer, element: Element::U8, offset: 0, length }))
    }

    /// The bytes of a buffer or of a view on one.
    pub fn bytes_of(&self, v: &Value) -> Option<&[u8]> {
        let o = v.as_obj()?;
        match &self.obj(o).kind {
            Kind::Buffer(b) => Some(b),
            Kind::Typed(t) => bytes(self, t.buffer).get(t.offset..t.offset + t.length * t.element.size()),
            _ => None,
        }
    }

    fn check_size(&mut self, size: f64) -> Res<usize> {
        if size < 0.0 || size > (1u64 << 30) as f64 || size as usize + self.heap.bytes > self.limits.memory {
            return Err(self.range_error("Array buffer allocation failed"));
        }
        Ok(size as usize)
    }
}

fn this_typed(vm: &mut Vm, a: &Args) -> Res<Typed> {
    match a.this.as_obj().map(|o| &vm.obj(o).kind) {
        Some(Kind::Typed(t)) => Ok(*t),
        _ => Err(vm.type_error("this is not a typed array")),
    }
}

fn create(vm: &mut Vm, a: &Args, element: Element, usual: Obj) -> Res {
    let Some(new_target) = a.new_target.clone() else { return Err(vm.type_error("Constructor requires 'new'")) };
    let proto = vm.proto_for(&new_target, usual)?;
    let size = element.size();
    let first = a.get(vm, 0);
    let fresh = |vm: &mut Vm, length: usize| -> Res<Typed> {
        let bytes = vm.check_size(length as f64 * size as f64)?;
        Ok(Typed { buffer: vm.buffer(vec![0; bytes]), element, offset: 0, length })
    };
    let t = match &first {
        Value::Obj(o) => {
            if let Kind::Buffer(b) = &vm.obj(*o).kind {
                let total = b.len();
                let offset = vm.to_integer(&a.get(vm, 1))?;
                let length = a.get(vm, 2);
                if offset < 0.0 || offset % size as f64 != 0.0 || offset > total as f64 {
                    return Err(vm.range_error("Start offset is outside the bounds of the buffer or not aligned"));
                }
                let offset = offset as usize;
                let length = if length.is_undefined() {
                    if (total - offset) % size != 0 {
                        return Err(vm.range_error("The byte length should be a multiple of the size of an element"));
                    }
                    (total - offset) / size
                } else {
                    vm.to_length(&length)?
                };
                if length.saturating_mul(size) > total - offset {
                    return Err(vm.range_error("Invalid typed array length"));
                }
                Typed { buffer: *o, element, offset, length }
            } else {
                let list = if matches!(vm.obj(*o).kind, Kind::Typed(_) | Kind::Array(_)) || vm.get_obj(*o, n::sym_iterator)?.is_nothing() {
                    vm.typed_list(&first)?
                } else {
                    vm.iterate_all(&first)?
                };
                let t = fresh(vm, list.len())?;
                for (i, v) in list.iter().enumerate() {
                    write(vm, &t, i, v)?;
                }
                t
            }
        }
        _ => {
            let length = vm.to_integer(&first)?;
            if !(0.0..=4294967296.0).contains(&length) {
                return Err(vm.range_error("Invalid typed array length"));
            }
            fresh(vm, length as usize)?
        }
    };
    Ok(vm.heap.alloc(Some(proto), Kind::Typed(t)).into())
}

impl Vm {
    /// The elements of an array, also a typed one.
    pub(crate) fn typed_list(&mut self, v: &Value) -> Res<Vec<Value>> {
        if let Some(Kind::Typed(t)) = v.as_obj().map(|o| &self.obj(o).kind) {
            let t = *t;
            return Ok((0..t.length).filter_map(|i| read(self, &t, i)).collect());
        }
        self.list_from(v)
    }
}

fn view(vm: &mut Vm, a: &Args) -> Res<Typed> {
    match a.this.as_obj().map(|o| &vm.obj(o).kind) {
        Some(Kind::Typed(t)) if t.element == Element::Raw => Ok(*t),
        _ => Err(vm.type_error("this is not a DataView")),
    }
}

fn view_place(vm: &mut Vm, a: &Args, size: usize) -> Res<(Typed, usize)> {
    let t = view(vm, a)?;
    let at = vm.to_integer(&a.get(vm, 0))?;
    if at < 0.0 || at + size as f64 > t.length as f64 {
        return Err(vm.range_error("Offset is outside the bounds of the DataView"));
    }
    Ok((t, t.offset + at as usize))
}

fn view_get(vm: &mut Vm, a: &Args, element: Element) -> Res {
    let size = element.size();
    let (t, at) = view_place(vm, a, size)?;
    let little = vm.truthy(&a.get(vm, 1));
    let mut b = bytes(vm, t.buffer)[at..at + size].to_vec();
    if !little {
        b.reverse();
    }
    Ok(decode(element, &b))
}

fn view_set(vm: &mut Vm, a: &Args, element: Element) -> Res {
    let (mut b, size) = encode(vm, element, &a.get(vm, 1))?;
    let (t, at) = view_place(vm, a, size)?;
    if !vm.truthy(&a.get(vm, 2)) {
        b[..size].reverse();
    }
    if let Kind::Buffer(all) = &mut vm.obj_mut(t.buffer).kind {
        all[at..at + size].copy_from_slice(&b[..size]);
    }
    Ok(Value::Undefined)
}

pub(crate) fn install(vm: &mut Vm) {
    let p = vm.protos;
    let buffer = class(vm, "ArrayBuffer", 1, p.buffer, |vm, a| {
        let Some(new_target) = a.new_target.clone() else { return Err(vm.type_error("Constructor ArrayBuffer requires 'new'")) };
        let size = vm.to_integer(&a.get(vm, 0))?;
        let size = vm.check_size(size)?;
        let proto = vm.proto_for(&new_target, vm.protos.buffer)?;
        let o = vm.buffer(vec![0; size]);
        vm.obj_mut(o).proto = Some(proto);
        Ok(o.into())
    });
    species(vm, buffer);
    methods(vm, buffer, &[("isView", 1, |vm, a| Ok(Value::Bool(matches!(a.get(vm, 0).as_obj().map(|o| &vm.obj(o).kind), Some(Kind::Typed(_))))))]);
    getter(vm, p.buffer, "byteLength", |vm, a| Ok(Value::Num(vm.bytes_of(&a.this).map_or(0, <[u8]>::len) as f64)));
    methods(vm, p.buffer, &[("slice", 2, |vm, a| {
        let Some(len) = vm.bytes_of(&a.this).map(<[u8]>::len) else { return Err(vm.type_error("this is not an ArrayBuffer")) };
        let from = vm.to_position(&a.get(vm, 0), len, 0)?;
        let to = vm.to_position(&a.get(vm, 1), len, len)?;
        let part = vm.bytes_of(&a.this).unwrap()[from..to.max(from)].to_vec();
        Ok(vm.buffer(part).into())
    })]);

    let base = class(vm, "TypedArray", 0, p.typed, |vm, _| Err(vm.type_error("Abstract class TypedArray not directly constructable")));
    let global = vm.global;
    let key = vm.key("TypedArray");
    vm.obj_mut(global).props.remove(key);
    species(vm, base);
    getter(vm, p.typed, "buffer", |vm, a| Ok(this_typed(vm, a)?.buffer.into()));
    getter(vm, p.typed, "byteLength", |vm, a| this_typed(vm, a).map(|t| Value::Num((t.length * t.element.size()) as f64)));
    getter(vm, p.typed, "byteOffset", |vm, a| this_typed(vm, a).map(|t| Value::Num(t.offset as f64)));
    getter(vm, p.typed, "length", |vm, a| this_typed(vm, a).map(|t| Value::Num(t.length as f64)));
    methods(vm, p.typed, &[
        ("set", 1, |vm, a| {
            let t = this_typed(vm, a)?;
            let source = a.get(vm, 0);
            let offset = vm.to_integer(&a.get(vm, 1))?;
            let same = matches!(source.as_obj().map(|o| &vm.obj(o).kind), Some(Kind::Typed(s)) if s.element == t.element);
            let raw = if same { vm.bytes_of(&source).map(<[u8]>::to_vec) } else { None };
            let size = t.element.size();
            let list = if raw.is_some() { Vec::new() } else { vm.typed_list(&source)? };
            let count = raw.as_ref().map_or(list.len(), |r| r.len() / size);
            if offset < 0.0 || offset + count as f64 > t.length as f64 {
                return Err(vm.range_error("offset is out of bounds"));
            }
            let offset = offset as usize;
            if let Some(raw) = raw {
                let at = t.offset + offset * size;
                if let Kind::Buffer(all) = &mut vm.obj_mut(t.buffer).kind {
                    all[at..at + raw.len()].copy_from_slice(&raw);
                }
            }
            for (i, v) in list.iter().enumerate() {
                write(vm, &t, offset + i, v)?;
            }
            Ok(Value::Undefined)
        }),
        ("subarray", 2, |vm, a| {
            let t = this_typed(vm, a)?;
            let from = vm.to_position(&a.get(vm, 0), t.length, 0)?;
            let to = vm.to_position(&a.get(vm, 1), t.length, t.length)?.max(from);
            let proto = vm.obj(a.this.as_obj().unwrap()).proto;
            Ok(vm.heap.alloc(proto, Kind::Typed(Typed { offset: t.offset + from * t.element.size(), length: to - from, ..t })).into())
        }),
        ("slice", 2, |vm, a| {
            let t = this_typed(vm, a)?;
            let from = vm.to_position(&a.get(vm, 0), t.length, 0)?;
            let to = vm.to_position(&a.get(vm, 1), t.length, t.length)?.max(from);
            let size = t.element.size();
            let part = vm.bytes_of(&a.this).map_or(Vec::new(), |b| b[from * size..to * size].to_vec());
            let proto = vm.obj(a.this.as_obj().unwrap()).proto;
            let buffer = vm.buffer(part);
            Ok(vm.heap.alloc(proto, Kind::Typed(Typed { buffer, offset: 0, length: to - from, ..t })).into())
        }),
        ("fill", 1, |vm, a| {
            let t = this_typed(vm, a)?;
            let from = vm.to_position(&a.get(vm, 1), t.length, 0)?;
            let to = vm.to_position(&a.get(vm, 2), t.length, t.length)?;
            let (b, size) = encode(vm, t.element, &a.get(vm, 0))?;
            if let Kind::Buffer(all) = &mut vm.obj_mut(t.buffer).kind {
                for i in from..to {
                    all[t.offset + i * size..t.offset + (i + 1) * size].copy_from_slice(&b[..size]);
                }
            }
            Ok(a.this.clone())
        }),
    ]);
    let tag = vm.native(n::get, 0, |vm, a| {
        Ok(match a.this.as_obj().map(|o| &vm.obj(o).kind) {
            Some(Kind::Typed(t)) if t.element != Element::Raw => name_of(t.element).into(),
            _ => Value::Undefined,
        })
    });
    vm.put(p.typed, n::sym_to_string_tag, Value::Accessor(Rc::new((tag.into(), Value::Undefined))), CHANGEABLE);

    macro_rules! typed {
        ($($element:ident $proto:ident),*) => {$(
            let c = class(vm, name_of(Element::$element), 3, p.$proto, |vm, a| create(vm, a, Element::$element, vm.protos.$proto));
            vm.obj_mut(c).proto = Some(base);
            vm.obj_mut(p.$proto).proto = Some(p.typed);
            let key = vm.key("BYTES_PER_ELEMENT");
            let size = Value::Num(Element::$element.size() as f64);
            vm.put(c, key, size.clone(), 0);
            vm.put(p.$proto, key, size, 0);
        )*};
    }
    typed!(I8 i8, U8 u8, Clamped clamped, I16 i16, U16 u16, I32 i32, U32 u32, F32 f32, F64 f64, BigI64 big_i64, BigU64 big_u64);

    class(vm, "DataView", 1, p.data_view, |vm, a| {
        let Some(new_target) = a.new_target.clone() else { return Err(vm.type_error("Constructor DataView requires 'new'")) };
        let source = a.get(vm, 0);
        let Some(Kind::Buffer(b)) = source.as_obj().map(|o| &vm.obj(o).kind) else {
            return Err(vm.type_error("First argument to DataView constructor must be an ArrayBuffer"));
        };
        let total = b.len();
        let offset = vm.to_integer(&a.get(vm, 1))?;
        let length = a.get(vm, 2);
        let length = if length.is_undefined() { total as f64 - offset } else { vm.to_integer(&length)? };
        if offset < 0.0 || length < 0.0 || offset + length > total as f64 {
            return Err(vm.range_error("Start offset is outside the bounds of the buffer"));
        }
        let proto = vm.proto_for(&new_target, vm.protos.data_view)?;
        let t = Typed { buffer: source.as_obj().unwrap(), element: Element::Raw, offset: offset as usize, length: length as usize };
        Ok(vm.heap.alloc(Some(proto), Kind::Typed(t)).into())
    });
    getter(vm, p.data_view, "buffer", |vm, a| Ok(view(vm, a)?.buffer.into()));
    getter(vm, p.data_view, "byteLength", |vm, a| view(vm, a).map(|t| Value::Num(t.length as f64)));
    getter(vm, p.data_view, "byteOffset", |vm, a| view(vm, a).map(|t| Value::Num(t.offset as f64)));
    macro_rules! views {
        ($($name:literal $element:ident),*) => {
            methods(vm, p.data_view, &[$(
                (concat!("get", $name), 1, |vm, a| view_get(vm, a, Element::$element)),
                (concat!("set", $name), 2, |vm, a| view_set(vm, a, Element::$element)),
            )*]);
        };
    }
    views!("Int8" I8, "Uint8" U8, "Int16" I16, "Uint16" U16, "Int32" I32, "Uint32" U32, "Float32" F32, "Float64" F64, "BigInt64" BigI64, "BigUint64" BigU64);

}

fn name_of(element: Element) -> &'static str {
    match element {
        Element::I8 => "Int8Array",
        Element::U8 => "Uint8Array",
        Element::Clamped => "Uint8ClampedArray",
        Element::I16 => "Int16Array",
        Element::U16 => "Uint16Array",
        Element::I32 => "Int32Array",
        Element::U32 => "Uint32Array",
        Element::F32 => "Float32Array",
        Element::F64 => "Float64Array",
        Element::BigI64 => "BigInt64Array",
        Element::BigU64 => "BigUint64Array",
        Element::Raw => "DataView",
    }
}
