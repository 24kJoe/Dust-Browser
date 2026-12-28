//! What scripts find when they start. The rest is written in JavaScript, in `prelude.js`.

mod array;
mod collections;
mod date;
mod json;
mod math;
pub(crate) mod object;
mod text;

use std::rc::Rc;

use crate::ast::Source;
use crate::heap::*;
use crate::names::{Key, n};
use crate::number;
use crate::parse::{is_expression_of_one_function, parse};
use crate::vm::{Args, Res, Vm};

/// What stands for the address of what is built in.
pub(crate) const PRELUDE: &str = "native";

pub(crate) type Method = (&'static str, usize, NativeFn);

pub fn method(vm: &mut Vm, o: Obj, key: Key, length: usize, f: NativeFn) {
    let f = vm.native(key, length, f);
    vm.put(o, key, f.into(), HIDDEN);
}

pub fn methods(vm: &mut Vm, o: Obj, list: &[Method]) {
    for &(name, length, f) in list {
        let key = vm.key(name);
        method(vm, o, key, length, f);
    }
}

pub fn getter(vm: &mut Vm, o: Obj, name: &str, f: NativeFn) {
    let key = vm.key(name);
    let f = vm.native(key, 0, f);
    vm.put(f, n::name, format!("get {name}").into(), CHANGEABLE);
    vm.put(o, key, Value::Accessor(Rc::new((f.into(), Value::Undefined))), CHANGEABLE);
}

/// Something global that can be constructed.
pub fn class(vm: &mut Vm, name: &str, length: usize, proto: Obj, f: NativeFn) -> Obj {
    let key = vm.key(name);
    let c = vm.native(key, length, f);
    if let Kind::Native(f) = &mut vm.obj_mut(c).kind {
        f.can_construct = true;
    }
    vm.put(c, n::prototype, proto.into(), 0);
    vm.put(proto, n::constructor, c.into(), HIDDEN);
    let global = vm.global;
    vm.put(global, key, c.into(), HIDDEN);
    c
}

pub fn species(vm: &mut Vm, class: Obj) {
    let f = vm.native(n::get, 0, |_, a| Ok(a.this.clone()));
    vm.put(class, n::sym_species, Value::Accessor(Rc::new((f.into(), Value::Undefined))), CHANGEABLE);
}

pub(crate) fn tag(vm: &mut Vm, o: Obj, name: &str) {
    vm.put(o, n::sym_to_string_tag, name.into(), CHANGEABLE);
}

pub(crate) fn namespace(vm: &mut Vm, name: &str) -> Obj {
    let o = vm.object();
    tag(vm, o, name);
    let (global, key) = (vm.global, vm.key(name));
    vm.put(global, key, o.into(), HIDDEN);
    o
}

fn has_instance(vm: &mut Vm, a: &Args) -> Res {
    let Value::Obj(class) = a.this else { return Ok(Value::Bool(false)) };
    Ok(Value::Bool(vm.ordinary_instance_of(&a.get(vm, 0), class)?))
}

pub(crate) const HAS_INSTANCE: NativeFn = has_instance;

pub fn install(vm: &mut Vm) {
    let p = vm.protos;
    // Prototypes that are themselves of their kind.
    vm.obj_mut(p.array).kind = Kind::Array(Vec::new());
    vm.obj_mut(p.string).kind = Kind::Boxed("".into());
    vm.obj_mut(p.number).kind = Kind::Boxed(Value::Num(0.0));
    vm.obj_mut(p.boolean).kind = Kind::Boxed(Value::Bool(false));
    vm.obj_mut(p.function).kind = Kind::Native(Box::new(Native { run: |_, _| Ok(Value::Undefined), can_construct: false, data: Value::Undefined, special: Special::No }));
    for o in [p.type_error, p.range_error, p.reference_error, p.syntax_error, p.eval_error, p.uri_error, p.aggregate_error] {
        vm.obj_mut(o).proto = Some(p.error);
    }
    for o in [p.generator, p.array_iterator] {
        vm.obj_mut(o).proto = Some(p.iterator);
    }
    vm.obj_mut(p.async_generator).proto = Some(p.async_iterator);
    for o in [p.generator_function, p.async_function, p.async_generator_function] {
        vm.obj_mut(o).proto = Some(p.function);
    }

    let global = vm.global;
    vm.put(global, n::global_this, global.into(), HIDDEN);
    vm.put(global, n::undefined, Value::Undefined, 0);
    for (name, v) in [("NaN", f64::NAN), ("Infinity", f64::INFINITY)] {
        let key = vm.key(name);
        vm.put(global, key, Value::Num(v), 0);
    }
    object::install(vm);
    functions(vm);
    errors(vm);
    symbols(vm);
    iterators(vm);
    array::install(vm);
    text::install(vm);
    let code_at = vm.key("charCodeAt");
    if let Some((&Value::Obj(f), _)) = vm.obj(vm.protos.string).props.get(code_at)
        && let Kind::Native(native) = &mut vm.obj_mut(f).kind
    {
        native.special = Special::CodeAt;
    }
    math::install(vm);
    json::install(vm);
    collections::install(vm);
    date::install(vm);
    crate::regex::install(vm);
    crate::promise::install(vm);
    crate::binary::install(vm);
    for (o, name) in [
        (p.promise, "Promise"),
        (p.map, "Map"),
        (p.set, "Set"),
        (p.weak_map, "WeakMap"),
        (p.weak_set, "WeakSet"),
        (p.weak_ref, "WeakRef"),
        (p.symbol, "Symbol"),
        (p.bigint, "BigInt"),
        (p.generator, "Generator"),
        (p.async_generator, "AsyncGenerator"),
        (p.generator_function, "GeneratorFunction"),
        (p.async_function, "AsyncFunction"),
        (p.async_generator_function, "AsyncGeneratorFunction"),
        (p.buffer, "ArrayBuffer"),
        (p.data_view, "DataView"),
        (p.array_iterator, "Array Iterator"),
    ] {
        tag(vm, o, name);
    }
    prelude(vm);
    vm.heap.kept.clear();
}

/// Runs the part that is written in JavaScript, and gives it what only it may use.
fn prelude(vm: &mut Vm) {
    let tools = vm.object();
    methods(vm, tools, &[
        // Copies methods so that they are not listed.
        ("add", 2, |vm, a| {
            if let (Value::Obj(to), Value::Obj(from)) = (a.get(vm, 0), a.get(vm, 1)) {
                for key in vm.own_keys(from)? {
                    if let Some(slot) = vm.own(from, key)? {
                        vm.put(to, key, slot.value, if key == n::sym_to_string_tag { CHANGEABLE } else { slot.flags & !LISTED });
                    }
                }
            }
            Ok(Value::Undefined)
        }),
        ("put", 3, |vm, a| {
            let (o, key, value) = (a.get(vm, 0), a.get(vm, 1), a.get(vm, 2));
            let Value::Obj(o) = o else { return Ok(Value::Undefined) };
            // The end of a plain array is by far the most common place.
            let object = vm.obj_mut(o);
            if let (Kind::Array(list), Value::Num(at)) = (&mut object.kind, &key) {
                if object.extensible && *at == list.len() as f64 && list.capacity() > list.len() {
                    list.push(value);
                    return Ok(Value::Undefined);
                }
            }
            let key = vm.to_key(&key)?;
            if !vm.define(o, key, crate::vm::Wanted { value: Some(value), writable: Some(true), listed: Some(true), changeable: Some(true), ..Default::default() })? {
                return Err(vm.type_error("Cannot define this property"));
            }
            Ok(Value::Undefined)
        }),
        ("bare", 0, |vm, _| Ok(vm.heap.alloc(None, Kind::Plain).into())),
        ("isCallable", 1, |vm, a| Ok(Value::Bool(vm.is_callable(&a.get(vm, 0))))),
        ("isConstructor", 1, |vm, a| Ok(Value::Bool(vm.is_constructor(&a.get(vm, 0))))),
        ("isTyped", 1, |vm, a| Ok(Value::Bool(matches!(a.get(vm, 0).as_obj().map(|o| &vm.obj(o).kind), Some(Kind::Typed(t)) if t.element != Element::Raw)))),
        ("length", 1, |vm, a| {
            let o = a.get(vm, 0);
            let length = vm.get(&o, n::length)?;
            Ok(Value::Num(vm.to_length(&length)? as f64))
        }),
        ("language", 0, |vm, _| Ok(vm.env.language.clone().into())),
        ("timeZone", 0, |vm, _| Ok(vm.env.time_zone.clone().into())),
        // An array as another class wants it, if the original comes from one.
        ("species", 2, |vm, a| {
            let v = a.get(vm, 0);
            let length = vm.to_number(&a.get(vm, 1))?;
            array::like(vm, &v, length as usize).map(Value::from)
        }),
    ]);
    for (name, o) in [("iterator", vm.protos.iterator), ("asyncIterator", vm.protos.async_iterator), ("typed", vm.protos.typed), ("generator", vm.protos.generator)] {
        vm.put_named(tools, name, o);
    }
    let source = Rc::new(Source { url: PRELUDE.into(), text: include_str!("prelude.js").into(), line: 1, line_starts: Default::default() });
    let (func, _) = parse(source.clone(), &mut vm.names, false).unwrap_or_else(|e| panic!("the prelude, line {}: {}", source.line_of(e.at as u32), e.message));
    let f = vm.closure(&func, std::rc::Rc::new([]));
    let result = vm.call(&f.into(), &Value::Undefined, &[]).and_then(|f| vm.call(&f, &Value::Undefined, &[tools.into()]));
    if let Err(e) = result {
        let stack = e.as_obj().and_then(|o| vm.obj(o).props.get(n::stack).map(|(v, _)| vm.show(v)));
        panic!("the prelude: {}", stack.unwrap_or_else(|| vm.error_text(&e)));
    }
}

/// `new Function("a", "return a")`
fn make_function(vm: &mut Vm, a: &Args, start: &str) -> Res {
    let mut parts = Vec::new();
    for v in a.all(vm) {
        parts.push(vm.to_text(&v)?);
    }
    let body = parts.pop().unwrap_or_default();
    let params = parts.join(",");
    let text = format!("({start} anonymous({params}\n) {{\n{body}\n}})");
    // The parts must not close the function and begin something else.
    if text.len() < 1 << 24 && !is_expression_of_one_function(&text, &mut vm.names) {
        let source = Rc::new(Source { url: "anonymous".into(), text, line: 1, line_starts: Default::default() });
        return Err(match parse(source.clone(), &mut vm.names, false) {
            Err(e) => vm.syntax_error(e, &source),
            Ok(_) => vm.error(vm.protos.syntax_error, "The function ends too early"),
        });
    }
    run_text(vm, text, "anonymous")
}

fn run_text(vm: &mut Vm, text: String, url: &str) -> Res {
    let source = Rc::new(Source { url: url.into(), text, line: 1, line_starts: Default::default() });
    let (func, _) = parse(source.clone(), &mut vm.names, false).map_err(|e| vm.syntax_error(e, &source))?;
    let f = vm.closure(&func, std::rc::Rc::new([]));
    vm.call(&f.into(), &vm.global.into(), &[])
}

fn functions(vm: &mut Vm) {
    let p = vm.protos;
    class(vm, "Function", 1, p.function, |vm, a| make_function(vm, a, "function"));
    vm.put(p.function, n::length, Value::Num(0.0), CHANGEABLE);
    vm.put(p.function, n::name, "".into(), CHANGEABLE);
    // The others can only be reached through what they make.
    let global = vm.global;
    let hidden: [(&str, Obj, NativeFn); 3] = [
        ("GeneratorFunction", p.generator_function, |vm, a| make_function(vm, a, "function*")),
        ("AsyncFunction", p.async_function, |vm, a| make_function(vm, a, "async function")),
        ("AsyncGeneratorFunction", p.async_generator_function, |vm, a| make_function(vm, a, "async function*")),
    ];
    for (name, proto, f) in hidden {
        class(vm, name, 1, proto, f);
        let key = vm.key(name);
        vm.obj_mut(global).props.remove(key);
    }
    vm.put(p.generator_function, n::prototype, p.generator.into(), CHANGEABLE);
    vm.put(p.async_generator_function, n::prototype, p.async_generator.into(), CHANGEABLE);

    for (key, length, special) in [(n::construct, 1, Special::Call), (n::apply, 2, Special::Apply)] {
        let name = if special == Special::Call { vm.key("call") } else { key };
        let f = vm.native_with(name, length, |_, _| Ok(Value::Undefined), Value::Undefined, special);
        vm.put(p.function, name, f.into(), HIDDEN);
    }
    methods(vm, p.function, &[
        ("bind", 1, |vm, a| {
            if !vm.is_callable(&a.this) {
                return Err(vm.type_error("Bind must be called on a function"));
            }
            let target = a.this.as_obj().unwrap();
            let proto = vm.proto(target)?;
            let f = vm.heap.alloc(proto, Kind::Bound(Box::new((a.this.clone(), a.get(vm, 0), a.from(vm, 1)))));
            let length = vm.get_obj(target, n::length)?;
            let length = if let Value::Num(v) = length { (v - a.count.saturating_sub(1) as f64).max(0.0) } else { 0.0 };
            vm.put(f, n::length, Value::Num(length), CHANGEABLE);
            let name = vm.get_obj(target, n::name)?;
            let name = if let Value::Str(s) = name { format!("bound {s}") } else { "bound ".into() };
            vm.put(f, n::name, name.into(), CHANGEABLE);
            Ok(f.into())
        }),
        ("toString", 0, |vm, a| {
            let Some(o) = a.this.as_obj().filter(|_| vm.is_callable(&a.this)) else { return Err(vm.type_error("Function.prototype.toString requires that 'this' be a Function")) };
            if let Kind::Func(c) = &vm.obj(o).kind {
                if c.func.source.url != PRELUDE {
                    let f = &c.func;
                    return Ok(f.source.text.get(f.start as usize..f.end as usize).unwrap_or_default().into());
                }
            }
            let name = match vm.get_obj(o, n::name)? {
                Value::Str(s) => s.to_string(),
                _ => String::new(),
            };
            Ok(format!("function {name}() {{ [native code] }}").into())
        }),
    ]);
    let f = vm.native(n::sym_has_instance, 1, has_instance);
    vm.put(p.function, n::sym_has_instance, f.into(), 0);

    methods(vm, global, &[
        ("eval", 1, |vm, a| match a.get(vm, 0) {
            Value::Str(s) => run_text(vm, s.to_string(), "eval"),
            other => Ok(other),
        }),
        ("parseInt", 2, |vm, a| {
            let text = vm.to_text(&a.get(vm, 0))?;
            let radix = number::to_int32(vm.to_number(&a.get(vm, 1))?);
            Ok(Value::Num(number::parse_int(&text, radix)))
        }),
        ("parseFloat", 1, |vm, a| {
            let v = a.get(vm, 0);
            Ok(Value::Num(number::parse_float(&vm.to_text(&v)?)))
        }),
        ("isNaN", 1, |vm, a| Ok(Value::Bool(vm.to_number(&a.get(vm, 0))?.is_nan()))),
        ("isFinite", 1, |vm, a| Ok(Value::Bool(vm.to_number(&a.get(vm, 0))?.is_finite()))),
    ]);
}

fn errors(vm: &mut Vm) {
    fn make(vm: &mut Vm, a: &Args, usual: Obj, first: usize) -> Res {
        let proto = match &a.new_target {
            Some(t) => vm.proto_for(t, usual)?,
            None => usual,
        };
        let o = vm.heap.alloc(Some(proto), Kind::Error);
        let message = a.get(vm, first);
        if !message.is_undefined() {
            let message = vm.to_str(&message)?;
            vm.put(o, n::message, message.into(), HIDDEN);
        }
        if let Value::Obj(options) = a.get(vm, first + 1) {
            if vm.has(options, n::cause)? {
                let cause = vm.get_obj(options, n::cause)?;
                vm.put(o, n::cause, cause, HIDDEN);
            }
        }
        if first == 1 {
            let v = a.get(vm, 0);
            let list = vm.iterate_all(&v)?;
            let list = vm.array(list);
            vm.put(o, n::errors, list.into(), HIDDEN);
        }
        vm.add_stack(o);
        Ok(o.into())
    }
    let p = vm.protos;
    let list: [(&str, Obj, NativeFn); 8] = [
        ("Error", p.error, |vm, a| make(vm, a, vm.protos.error, 0)),
        ("TypeError", p.type_error, |vm, a| make(vm, a, vm.protos.type_error, 0)),
        ("RangeError", p.range_error, |vm, a| make(vm, a, vm.protos.range_error, 0)),
        ("ReferenceError", p.reference_error, |vm, a| make(vm, a, vm.protos.reference_error, 0)),
        ("SyntaxError", p.syntax_error, |vm, a| make(vm, a, vm.protos.syntax_error, 0)),
        ("EvalError", p.eval_error, |vm, a| make(vm, a, vm.protos.eval_error, 0)),
        ("URIError", p.uri_error, |vm, a| make(vm, a, vm.protos.uri_error, 0)),
        ("AggregateError", p.aggregate_error, |vm, a| make(vm, a, vm.protos.aggregate_error, 1)),
    ];
    let mut base = None;
    for (name, proto, f) in list {
        let c = class(vm, name, if name == "AggregateError" { 2 } else { 1 }, proto, f);
        vm.put(proto, n::name, name.into(), HIDDEN);
        vm.put(proto, n::message, "".into(), HIDDEN);
        match base {
            None => base = Some(c),
            Some(_) => vm.obj_mut(c).proto = base,
        }
    }
    methods(vm, base.unwrap(), &[("captureStackTrace", 1, |vm, a| {
        if let Value::Obj(o) = a.get(vm, 0) {
            vm.add_stack(o);
        }
        Ok(Value::Undefined)
    })]);
    methods(vm, p.error, &[("toString", 0, |vm, a| {
        let Value::Obj(o) = a.this else { return Err(vm.type_error("Error.prototype.toString requires that 'this' be an Object")) };
        let name = vm.get_obj(o, n::name)?;
        let name = if name.is_undefined() { "Error".into() } else { vm.to_text(&name)? };
        let message = vm.get_obj(o, n::message)?;
        let message = if message.is_undefined() { String::new() } else { vm.to_text(&message)? };
        Ok(match (name.is_empty(), message.is_empty()) {
            (true, _) => message,
            (_, true) => name,
            _ => format!("{name}: {message}"),
        }
        .into())
    })]);
}

fn symbols(vm: &mut Vm) {
    fn this(vm: &mut Vm, a: &Args) -> Res<Key> {
        match &a.this {
            Value::Sym(k) => return Ok(*k),
            Value::Obj(o) => {
                if let Kind::Boxed(Value::Sym(k)) = vm.obj(*o).kind {
                    return Ok(k);
                }
            }
            _ => {}
        }
        Err(vm.type_error("The receiver is not a symbol"))
    }
    let p = vm.protos;
    let c = class(vm, "Symbol", 0, p.symbol, |vm, a| {
        if a.new_target.is_some() {
            return Err(vm.type_error("Symbol is not a constructor"));
        }
        let v = a.get(vm, 0);
        let description = if v.is_undefined() { None } else { Some(vm.to_str(&v)?) };
        Ok(Value::Sym(vm.names.symbol(description, false)))
    });
    for (name, key) in [
        ("iterator", n::sym_iterator),
        ("asyncIterator", n::sym_async_iterator),
        ("hasInstance", n::sym_has_instance),
        ("toPrimitive", n::sym_to_primitive),
        ("toStringTag", n::sym_to_string_tag),
        ("species", n::sym_species),
        ("unscopables", n::sym_unscopables),
        ("isConcatSpreadable", n::sym_concat),
        ("match", n::sym_match),
        ("matchAll", n::sym_match_all),
        ("replace", n::sym_replace),
        ("search", n::sym_search),
        ("split", n::sym_split),
    ] {
        let name = vm.key(name);
        vm.put(c, name, Value::Sym(key), 0);
    }
    methods(vm, c, &[
        ("for", 1, |vm, a| {
            let text = vm.to_str(&a.get(vm, 0))?;
            Ok(Value::Sym(vm.names.shared_symbol(&text)))
        }),
        ("keyFor", 1, |vm, a| {
            let Value::Sym(k) = a.get(vm, 0) else { return Err(vm.type_error("The argument is not a symbol")) };
            let info = vm.names.symbol_info(k);
            Ok(if info.shared { info.description.clone().map_or(Value::Undefined, Value::Str) } else { Value::Undefined })
        }),
    ]);
    methods(vm, p.symbol, &[
        ("toString", 0, |vm, a| {
            let k = this(vm, a)?;
            Ok(vm.show(&Value::Sym(k)).into())
        }),
        ("valueOf", 0, |vm, a| this(vm, a).map(Value::Sym)),
    ]);
    getter(vm, p.symbol, "description", |vm, a| {
        let k = this(vm, a)?;
        Ok(vm.names.symbol_info(k).description.clone().map_or(Value::Undefined, Value::Str))
    });
    let f = vm.native(n::sym_to_primitive, 1, |vm, a| this(vm, a).map(Value::Sym));
    vm.put(p.symbol, n::sym_to_primitive, f.into(), CHANGEABLE);
}

fn iterators(vm: &mut Vm) {
    let p = vm.protos;
    method(vm, p.iterator, n::sym_iterator, 0, |_, a| Ok(a.this.clone()));
    method(vm, p.async_iterator, n::sym_async_iterator, 0, |_, a| Ok(a.this.clone()));
    methods(vm, p.array_iterator, &[("next", 0, |vm, a| {
        if !matches!(a.this.as_obj().map(|o| &vm.obj(o).kind), Some(Kind::Iter(_))) {
            return Err(vm.type_error("The receiver is not an iterator"));
        }
        let v = vm.advance(&a.this)?;
        let done = v.is_none();
        Ok(vm.iter_result(v.unwrap_or(Value::Undefined), done))
    })]);
    for (name, mode) in [("next", Mode::Next), ("return", Mode::Return), ("throw", Mode::Throw)] {
        let key = vm.key(name);
        let f = vm.native_with(key, 1, |_, _| Ok(Value::Undefined), Value::Undefined, Special::Resume(mode));
        vm.put(p.generator, key, f.into(), HIDDEN);
    }
}

/// An iterator as `values()` and the like give it.
pub(crate) fn iterator(vm: &mut Vm, i: Iter) -> Value {
    vm.heap.alloc(Some(vm.protos.array_iterator), Kind::Iter(Box::new(i))).into()
}
