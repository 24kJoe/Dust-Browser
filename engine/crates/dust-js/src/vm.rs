//! The machine that runs the steps.

use std::any::Any;
use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::ast::{Binary, Func, FuncKind, Source};
use crate::code::{Code, Const, From, Op, Part};
use crate::generate::code_of;
use crate::heap::*;
use crate::module::Modules;
use crate::names::{Key, Names, n};
use crate::parse::{parse, stack_place};
use crate::promise::Job;
use crate::scan::SyntaxError;
use crate::string::JsStr;

/// What was thrown is the error.
pub type Res<T = Value> = Result<T, Value>;

/// How much of the stack of the thread scripts may use, all in all.
const STACK: usize = 560 * 1024;
const MAX_FRAMES: usize = 9000;
/// So many jumps back and calls pass before looking at the time and the memory.
/// A prime, so that it runs out at every place of a loop some day.
const FUEL: u32 = 3989;

/// A function that is being run.
pub struct Frame {
    pub code: Rc<Code>,
    pub this: Value,
    /// What most calls do without. They are many, and quicker with less to move.
    pub rare: Option<Box<Rare>>,
    pub pc: u32,
    /// Where the function lies on the stack; its variables begin two further.
    pub start: u32,
    pub func: Obj,
    pub new_target: Option<Obj>,
    pub constructs: bool,
    pub mode: Mode,
}

#[derive(Default)]
pub struct Rare {
    /// Only for functions that ask for all of them.
    pub arguments: Vec<Value>,
    pub tries: Vec<u32>,
    pub coroutine: Option<Obj>,
}

impl Frame {
    fn rare(&mut self) -> &mut Rare {
        self.rare.get_or_insert_default()
    }

    pub fn coroutine(&self) -> Option<Obj> {
        self.rare.as_ref()?.coroutine
    }

    pub fn arguments(&self) -> &[Value] {
        self.rare.as_ref().map_or(&[], |r| &r.arguments)
    }
}

/// The arguments of a function written in Rust.
pub struct Args {
    pub this: Value,
    pub new_target: Option<Value>,
    pub callee: Obj,
    start: usize,
    pub count: usize,
}

impl Args {
    #[inline(never)]
    pub fn get(&self, vm: &Vm, i: usize) -> Value {
        if i < self.count { vm.stack[self.start + i].clone() } else { Value::Undefined }
    }

    pub fn all(&self, vm: &Vm) -> Vec<Value> {
        self.from(vm, 0)
    }

    pub fn from(&self, vm: &Vm, i: usize) -> Vec<Value> {
        vm.stack[(self.start + i).min(self.start + self.count)..self.start + self.count].to_vec()
    }

    pub fn data(&self, vm: &Vm) -> Value {
        match &vm.heap.objects[self.callee.0 as usize].kind {
            Kind::Native(n) => n.data.clone(),
            _ => Value::Undefined,
        }
    }
}

/// What the program around has to tell.
pub struct Env {
    /// Milliseconds since 1970.
    pub now: fn() -> f64,
    /// How many minutes the local time is ahead at a time.
    pub offset: fn(f64) -> f64,
    pub language: String,
    pub time_zone: String,
}

impl Default for Env {
    fn default() -> Self {
        let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
        Self { now, offset: |_| 0.0, language: "en-US".into(), time_zone: "UTC".into() }
    }
}

macro_rules! protos {
    ($($name:ident),* $(,)?) => {
        /// The objects that others inherit from.
        #[derive(Clone, Copy)]
        pub struct Protos { $(pub $name: Obj),* }

        impl Protos {
            pub(crate) fn new(heap: &mut Heap) -> Self {
                let object = heap.alloc(None, Kind::Plain);
                $(#[allow(unused_mut, unused_assignments)] let mut $name = object;)*
                $(if stringify!($name) != "object" { $name = heap.alloc(Some(object), Kind::Plain); })*
                Self { $($name),* }
            }

            pub(crate) fn each(&self) -> Vec<Obj> {
                vec![$(self.$name),*]
            }
        }
    };
}

protos! {
    object, function, array, string, number, boolean, symbol, bigint, error, type_error, range_error, reference_error, syntax_error, eval_error,
    uri_error, aggregate_error, iterator, async_iterator, generator, async_generator, generator_function, async_function, async_generator_function,
    array_iterator, promise, regexp, date, map, set, weak_map, weak_set, weak_ref, buffer, typed, i8, u8, clamped, i16, u16, i32, u32, f32, f64,
    big_i64, big_u64, data_view,
}

pub struct Limits {
    /// How long one task may take.
    pub time: Duration,
    /// How many bytes scripts may use.
    pub memory: usize,
    /// Free what nobody uses after that many jumps and calls, needed or not. Finds mistakes.
    pub every: Option<u32>,
}

pub struct Vm {
    pub names: Names,
    pub heap: Heap,
    pub(crate) stack: Vec<Value>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) pc: usize,
    pub global: Obj,
    /// Constants are those that are not [`WRITABLE`].
    pub(crate) lexicals: Props,
    pub protos: Protos,
    pub(crate) jobs: VecDeque<Job>,
    /// The one that runs.
    pub(crate) job: Option<Job>,
    /// Promises that failed without anyone to care, as far as was known then.
    pub(crate) unhandled: Vec<Obj>,
    pub(crate) modules: Modules,
    /// For the many functions that use nothing from around them.
    no_cells: Rc<[u32]>,
    templates: HashMap<(usize, u32), (Rc<Code>, Obj)>,
    fuel: u32,
    deadline: Option<Instant>,
    pub limits: Limits,
    /// Why all scripts were stopped. No script can catch that.
    pub stopped: Option<String>,
    base: usize,
    /// How many loops of steps wait for each other.
    nested: usize,
    pending: Option<Value>,
    /// The original `Promise`.
    pub(crate) promise_class: Option<Obj>,
    /// Errors of tasks that nobody could catch.
    pub(crate) uncaught: Vec<Value>,
    roots: Vec<Value>,
    pub env: Env,
    pub(crate) random: u64,
    pub host: Box<dyn Any>,
}

/// The parts of a property that `defineProperty` was told.
#[derive(Clone, Default, Debug)]
pub struct Wanted {
    pub value: Option<Value>,
    pub get: Option<Value>,
    pub set: Option<Value>,
    pub writable: Option<bool>,
    pub listed: Option<bool>,
    pub changeable: Option<bool>,
}

/// How it goes on after a step.
enum Flow {
    /// At a place in the code.
    On(usize),
    /// In another function.
    Frame,
    /// The last function is done, or pauses.
    Done(Value),
}

enum Entered {
    /// A frame was added.
    Frame,
    /// The result is on the stack already.
    Done,
}

impl Vm {
    pub fn new(env: Env, host: Box<dyn Any>) -> Self {
        let mut heap = Heap::default();
        let protos = Protos::new(&mut heap);
        let global = heap.alloc(Some(protos.object), Kind::Plain);
        let seed = std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 1);
        let mut vm = Self {
            names: Names::default(),
            heap,
            stack: Vec::new(),
            frames: Vec::new(),
            pc: 0,
            global,
            lexicals: Props::default(),
            no_cells: Rc::new([]),
            protos,
            jobs: VecDeque::new(),
            job: None,
            unhandled: Vec::new(),
            modules: Modules::default(),
            templates: HashMap::new(),
            fuel: FUEL,
            deadline: None,
            limits: Limits { time: Duration::from_secs(5), memory: 512 << 20, every: None },
            stopped: None,
            base: 0,
            nested: 0,
            pending: None,
            promise_class: None,
            uncaught: Vec::new(),
            roots: Vec::new(),
            env,
            random: seed | 1,
            host,
        };
        crate::builtins::install(&mut vm);
        vm
    }

    // From outside

    /// Gives scripts their time from now on.
    pub fn begin(&mut self) {
        if self.frames.is_empty() {
            self.deadline = Some(Instant::now() + self.limits.time);
            self.base = stack_place();
            self.heap.kept.clear();
            self.stopped = None;
        }
    }

    /// Waiting for a person or a server does not count.
    pub fn extend(&mut self, by: Duration) {
        self.deadline = self.deadline.map(|d| d + by);
    }

    /// Runs a script and gives the value of its last statement.
    pub fn run_script(&mut self, text: &str, url: &str, line: u32) -> Res {
        self.begin();
        let source = Rc::new(Source { url: url.into(), text: text.into(), line, line_starts: OnceCell::new() });
        let (func, _) = parse(source.clone(), &mut self.names, false).map_err(|e| self.syntax_error(e, &source))?;
        let func = self.closure(&func, Rc::new([]));
        self.call(&func.into(), &self.global.into(), &[])
    }

    /// Reads a script without running it. The error says what is wrong and on which line.
    pub fn check(&mut self, text: &str, module: bool) -> Result<(), String> {
        let source = Rc::new(Source { url: "".into(), text: text.into(), line: 1, line_starts: OnceCell::new() });
        parse(source.clone(), &mut self.names, module).map(drop).map_err(|e| format!("line {}: {}", source.line_of(e.at as u32), e.message))
    }

    /// Keeps a value from being freed until it is given back.
    pub fn hold(&mut self, value: Value) -> usize {
        match self.roots.iter().position(Value::is_empty) {
            Some(at) => {
                self.roots[at] = value;
                at
            }
            None => {
                self.roots.push(value);
                self.roots.len() - 1
            }
        }
    }

    pub fn held(&self, at: usize) -> Value {
        self.roots[at].clone()
    }

    pub fn release(&mut self, at: usize) -> Value {
        std::mem::replace(&mut self.roots[at], Value::Empty)
    }

    pub fn collect(&mut self) {
        let mut heap = std::mem::take(&mut self.heap);
        heap.collect(|m| {
            m.values(&self.stack);
            m.values(&self.roots);
            self.frames.iter().for_each(|f| m.frame(f));
            m.object(self.global);
            self.protos.each().into_iter().for_each(|o| m.object(o));
            self.lexicals.values().for_each(|v| m.value(v));
            self.pending.iter().chain(&self.uncaught).for_each(|v| m.value(v));
            self.promise_class.iter().for_each(|&o| m.object(o));
            self.jobs.iter().chain(&self.job).for_each(|j| j.mark(m));
            self.unhandled.iter().for_each(|&o| m.object(o));
            self.templates.values().for_each(|(_, o)| m.object(*o));
            self.modules.mark(m);
        });
        self.heap = heap;
    }

    /// Now and then: is there still time and memory?
    #[cold]
    fn refuel(&mut self) -> Res<()> {
        self.fuel = self.limits.every.unwrap_or(FUEL);
        if self.stopped.is_some() {
            return Err(Value::Undefined);
        }
        if self.deadline.is_some_and(|d| Instant::now() > d) {
            return self.stop("The script takes too long.");
        }
        // Functions in Rust that call back may hold what nobody else does, so with them it can wait.
        let too_much = self.heap.used() > self.limits.memory;
        if (self.heap.is_full() || self.limits.every.is_some()) && (self.nested < 2 || self.heap.bytes > self.heap.limit * 4) || too_much {
            self.collect();
            // Otherwise nobody would look again before twice as much is in use.
            self.heap.limit = self.heap.limit.min(self.limits.memory);
            if self.heap.used() > self.limits.memory {
                return self.stop("The script needs too much memory.");
            }
        }
        if self.names.len() > 1 << 22 {
            return self.stop("The script uses too many names.");
        }
        Ok(())
    }

    fn stop<T>(&mut self, why: &str) -> Res<T> {
        self.stopped = Some(why.into());
        Err(Value::Undefined)
    }

    /// Roughly how many bytes scripts use.
    pub fn memory(&self) -> usize {
        self.heap.used()
    }

    /// Whether there would still be room for some bytes more, before much is made in one go.
    /// What could be thrown away counts too, so this is more generous than the limit itself.
    pub fn check_room(&mut self, more: usize) -> Res<()> {
        if self.heap.used().saturating_add(more) > self.limits.memory * 2 { self.stop("The script needs too much memory.") } else { Ok(()) }
    }

    /// Something that a script made takes room outside of here, and never gives it back.
    pub fn use_up(&mut self, bytes: usize) -> Res<()> {
        self.check_room(bytes)?;
        self.heap.elsewhere += bytes;
        Ok(())
    }

    /// Whether there is still time, for work that is done in one go.
    pub(crate) fn check_time(&mut self) -> Res<()> {
        self.check_room(0)?;
        if self.deadline.is_some_and(|d| Instant::now() > d) { self.stop("The script takes too long.") } else { Ok(()) }
    }

    fn burn(&mut self) -> Res<()> {
        self.fuel -= 1;
        if self.fuel == 0 { self.refuel() } else { Ok(()) }
    }

    /// Fails before the stack of the thread is used up.
    pub fn check_depth(&mut self) -> Res<()> {
        if self.base != 0 && self.base.abs_diff(stack_place()) > STACK || self.frames.len() > MAX_FRAMES {
            return Err(self.range_error("Maximum call stack size exceeded"));
        }
        Ok(())
    }

    // Errors

    pub fn error(&mut self, proto: Obj, message: &str) -> Value {
        let o = self.heap.alloc(Some(proto), Kind::Error);
        self.put(o, n::message, message.into(), HIDDEN);
        self.add_stack(o);
        o.into()
    }

    /// Notes on an error where it came from.
    pub(crate) fn add_stack(&mut self, o: Obj) {
        let trace = self.trace();
        let head = self.error_text(&o.into());
        self.put(o, n::stack, format!("{head}{trace}").into(), HIDDEN);
    }

    /// The name and message of an error without running anything.
    pub fn error_text(&self, value: &Value) -> String {
        let Some(o) = value.as_obj() else { return self.show(value) };
        let look = |key| {
            let mut at = Some(o);
            while let Some(o) = at {
                let object = self.obj(o);
                if let Some((Value::Str(s), _)) = object.props.get(key) {
                    return Some(s.to_string());
                }
                at = object.proto;
            }
            None
        };
        match (look(n::name), look(n::message)) {
            (Some(name), Some(message)) if !message.is_empty() => format!("{name}: {message}"),
            (Some(name), _) => name,
            _ => self.show(value),
        }
    }

    fn trace(&mut self) -> String {
        let mut out = String::new();
        if let Some(f) = self.frames.last_mut() {
            f.pc = self.pc as u32;
        }
        for f in self.frames.iter().rev().take(10) {
            let Kind::Func(c) = &self.obj(f.func).kind else { continue };
            if c.func.source.url == crate::builtins::PRELUDE {
                continue;
            }
            let line = f.code.place((f.pc as usize).saturating_sub(1)).map_or(0, |pos| c.func.source.line_of(pos));
            let name = self.names.text(c.name);
            let place = format!("{}:{line}", c.func.source.url);
            out += &if name.is_empty() { format!("\n    at {place}") } else { format!("\n    at {name} ({place})") };
        }
        out
    }

    /// The address and line of the function that runs.
    pub fn place(&mut self) -> Option<(String, u32)> {
        if let Some(f) = self.frames.last_mut() {
            f.pc = self.pc as u32;
        }
        let f = self.frames.last()?;
        let Kind::Func(c) = &self.obj(f.func).kind else { return None };
        Some((c.func.source.url.clone(), f.code.place((f.pc as usize).saturating_sub(1)).map_or(0, |pos| c.func.source.line_of(pos))))
    }

    pub fn type_error(&mut self, message: impl AsRef<str>) -> Value {
        self.error(self.protos.type_error, message.as_ref())
    }

    pub fn range_error(&mut self, message: &str) -> Value {
        self.error(self.protos.range_error, message)
    }

    pub fn reference_error(&mut self, message: &str) -> Value {
        self.error(self.protos.reference_error, message)
    }

    pub(crate) fn syntax_error(&mut self, e: SyntaxError, source: &Source) -> Value {
        let mut message = e.message;
        if let Some(first) = message.get(..1) {
            message = first.to_uppercase() + &message[1..];
        }
        let line = source.line_of(e.at as u32);
        let error = self.error(self.protos.syntax_error, &message);
        if let Some(o) = error.as_obj() {
            self.put(o, n::stack, format!("SyntaxError: {message}\n    at {}:{line}", source.url).into(), HIDDEN);
            self.put(o, n::line, Value::Num(line as f64), HIDDEN);
        }
        error
    }

    // Objects

    pub fn obj(&self, o: Obj) -> &Object {
        &self.heap.objects[o.0 as usize]
    }

    pub fn obj_mut(&mut self, o: Obj) -> &mut Object {
        &mut self.heap.objects[o.0 as usize]
    }

    pub fn object(&mut self) -> Obj {
        self.heap.alloc(Some(self.protos.object), Kind::Plain)
    }

    pub fn array(&mut self, items: Vec<Value>) -> Obj {
        self.heap.alloc(Some(self.protos.array), Kind::Array(items))
    }

    pub fn key(&mut self, name: &str) -> Key {
        self.names.of(name)
    }

    /// A function written in Rust.
    pub fn native(&mut self, name: Key, length: usize, run: NativeFn) -> Obj {
        self.native_with(name, length, run, Value::Undefined, Special::No)
    }

    pub fn native_with(&mut self, name: Key, length: usize, run: NativeFn, data: Value, special: Special) -> Obj {
        let o = self.heap.alloc(Some(self.protos.function), Kind::Native(Box::new(Native { run, can_construct: false, data, special })));
        let text = if name.is_symbol() { format!("[{}]", self.names.text(name)).into() } else { self.names.text(name) };
        self.put(o, n::length, Value::Num(length as f64), CHANGEABLE);
        self.put(o, n::name, text.into(), CHANGEABLE);
        o
    }

    /// Sets a property of an ordinary object without asking anyone.
    pub fn put(&mut self, o: Obj, key: Key, value: Value, flags: u8) {
        self.heap.bytes += 40;
        if let (Some(i), Kind::Array(list) | Kind::Arguments(list)) = (key.as_index(), &mut self.heap.objects[o.0 as usize].kind) {
            let i = i as usize;
            if i >= list.len() {
                self.heap.bytes += (i + 1 - list.len()) * 16;
                list.resize(i + 1, Value::Empty);
            }
            list[i] = value;
            return;
        }
        self.obj_mut(o).props.put(key, value, flags);
    }

    pub fn put_named(&mut self, o: Obj, name: &str, value: impl Into<Value>) {
        let key = self.key(name);
        self.put(o, key, value.into(), ALL);
    }

    /// Makes the properties of a function that exist only once someone looks.
    fn finish_function(&mut self, o: Obj) {
        let Kind::Func(c) = &mut self.heap.objects[o.0 as usize].kind else { return };
        if !std::mem::replace(&mut c.fresh, false) {
            return;
        }
        let (func, name) = (c.func.clone(), c.name);
        let text = if name.is_symbol() { format!("[{}]", self.names.text(name)).into() } else { self.names.text(name) };
        self.put(o, n::length, Value::Num(func.length() as f64), CHANGEABLE);
        self.put(o, n::name, text.into(), CHANGEABLE);
        if func.is_generator {
            let base = if func.is_async { self.protos.async_generator } else { self.protos.generator };
            let proto = self.heap.alloc(Some(base), Kind::Plain);
            self.put(o, n::prototype, proto.into(), WRITABLE);
        } else if func.kind == FuncKind::Normal && !func.is_async {
            let proto = self.object();
            self.put(proto, n::constructor, o.into(), HIDDEN);
            self.put(o, n::prototype, proto.into(), WRITABLE);
        }
    }

    fn is_unfinished(&self, o: Obj) -> bool {
        matches!(&self.obj(o).kind, Kind::Func(c) if c.fresh)
    }

    /// A property of the object itself.
    pub fn own(&mut self, o: Obj, key: Key) -> Res<Option<Slot>> {
        let object = self.obj(o);
        match &object.kind {
            Kind::Plain => {}
            Kind::Array(list) | Kind::Arguments(list) => {
                let flags = [ALL, WRITABLE | LISTED, LISTED][object.lock as usize];
                if let Some(i) = key.as_index() {
                    if let Some(v) = list.get(i as usize).filter(|v| !v.is_empty()) {
                        return Ok(Some(Slot { value: v.clone(), flags }));
                    }
                } else if key == n::length && matches!(object.kind, Kind::Array(_)) {
                    return Ok(Some(Slot { value: Value::Num(list.len() as f64), flags: flags & WRITABLE }));
                }
            }
            Kind::Func(c) if c.fresh && matches!(key, n::prototype | n::name | n::length) => self.finish_function(o),
            Kind::Boxed(Value::Str(s)) => {
                if let Some(&unit) = key.as_index().and_then(|i| s.units().get(i as usize)) {
                    return Ok(Some(Slot { value: JsStr::of(&[unit]).into(), flags: LISTED }));
                }
                if key == n::length {
                    return Ok(Some(Slot { value: Value::Num(s.len() as f64), flags: 0 }));
                }
            }
            Kind::Typed(t) if t.element != Element::Raw => {
                if let Some(i) = key.as_index() {
                    let t = *t;
                    return Ok(crate::binary::read(self, &t, i as usize).map(|value| Slot { value, flags: ALL }));
                }
            }
            Kind::Host(Host { exotic: Some(e), .. }) if !self.names.is_private(key) => {
                if let Some(value) = (e.get)(self, o, key)? {
                    return Ok(Some(Slot { value, flags: ALL }));
                }
            }
            Kind::Proxy(_) if !self.names.is_private(key) => return crate::proxy::own(self, o, key),
            _ => {}
        }
        Ok(self.obj(o).props.get(key).map(|(v, flags)| Slot { value: v.clone(), flags }))
    }

    /// What a found property has to say.
    #[inline(never)]
    fn read(&mut self, value: Value, receiver: &Value) -> Res {
        match value {
            Value::Accessor(pair) => match &pair.0 {
                Value::Undefined => Ok(Value::Undefined),
                get => self.call(get, receiver, &[]),
            },
            // The variable of a module.
            Value::Cell(c) => match self.heap.cells[c as usize].clone() {
                Value::Empty => Err(self.reference_error("This export has no value yet")),
                v => Ok(v),
            },
            v => Ok(v),
        }
    }

    pub fn get_from(&mut self, start: Obj, receiver: &Value, key: Key) -> Res {
        let mut at = Some(start);
        while let Some(o) = at {
            let object = &self.heap.objects[o.0 as usize];
            let found = match &object.kind {
                Kind::Plain => object.props.get(key).map(|(v, _)| v.clone()),
                Kind::Proxy(_) if !self.names.is_private(key) => return crate::proxy::get(self, o, key, receiver),
                _ => self.own(o, key)?.map(|s| s.value),
            };
            if let Some(v) = found {
                return self.read(v, receiver);
            }
            at = self.heap.objects[o.0 as usize].proto;
        }
        Ok(Value::Undefined)
    }

    /// What values that are no objects inherit from.
    pub(crate) fn proto_of_value(&self, v: &Value) -> Option<Obj> {
        Some(match v {
            Value::Str(_) => self.protos.string,
            Value::Num(_) => self.protos.number,
            Value::Bool(_) => self.protos.boolean,
            Value::Sym(_) => self.protos.symbol,
            Value::Big(_) => self.protos.bigint,
            _ => return None,
        })
    }

    /// Finds a property where that is simple; none when it is not. What is found may be an accessor.
    #[inline(always)]
    fn look<'a>(heap: &'a Heap, strings: Obj, base: &Value, key: Key, hint: &Cell<u32>) -> Option<&'a Value> {
        let mut at = match base {
            Value::Obj(o) => *o,
            Value::Str(_) if key != n::length && key.as_index().is_none() => strings,
            _ => return None,
        };
        loop {
            let object = &heap.objects[at.0 as usize];
            if !object.kind.is_simple_for(key) {
                return None;
            }
            if let Some(v) = object.props.get_at(key, hint) {
                return Some(v);
            }
            match object.proto {
                Some(proto) => at = proto,
                None => return Some(&Value::Undefined),
            }
        }
    }

    /// The length of what has one of its own.
    fn length_of(&self, base: &Value) -> Option<f64> {
        match base {
            Value::Str(s) => Some(s.len() as f64),
            Value::Obj(o) => match &self.heap.objects[o.0 as usize].kind {
                Kind::Array(list) => Some(list.len() as f64),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn get(&mut self, base: &Value, key: Key) -> Res {
        match base {
            Value::Obj(o) => return self.get_from(*o, base, key),
            Value::Str(s) => {
                if key == n::length {
                    return Ok(Value::Num(s.len() as f64));
                }
                if let Some(i) = key.as_index() {
                    return Ok(s.units().get(i as usize).map_or(Value::Undefined, |&u| JsStr::of(&[u]).into()));
                }
            }
            _ => {}
        }
        match self.proto_of_value(base) {
            Some(proto) => self.get_from(proto, base, key),
            None => {
                let (what, name) = (self.show(base), self.names.text(key));
                Err(self.type_error(format!("Cannot read properties of {what} (reading '{name}')")))
            }
        }
    }

    pub fn get_obj(&mut self, o: Obj, key: Key) -> Res {
        self.get_from(o, &Value::Obj(o), key)
    }

    pub fn get_named(&mut self, o: Obj, name: &str) -> Res {
        let key = self.key(name);
        self.get_obj(o, key)
    }

    /// Assigns. False when that is not allowed.
    #[inline(never)]
    pub fn set(&mut self, base: &Value, key: Key, value: Value) -> Res<bool> {
        let start = match base {
            Value::Obj(o) => {
                let object = &mut self.heap.objects[o.0 as usize];
                match &mut object.kind {
                    Kind::Array(list) if object.lock == 0 => {
                        if let Some(old) = key.as_index().and_then(|i| list.get_mut(i as usize)).filter(|v| !v.is_empty()) {
                            *old = value;
                            return Ok(true);
                        }
                    }
                    Kind::Plain | Kind::Host(Host { exotic: None, .. }) => {
                        if let Some((old, flags)) = object.props.get_mut(key) {
                            if *flags & WRITABLE != 0 && !matches!(old, Value::Accessor(_) | Value::Cell(_)) {
                                *old = value;
                                return Ok(true);
                            }
                        }
                    }
                    _ => {}
                }
                // A new one, with nobody to ask about it.
                if object.extensible && object.kind.is_simple_for(key) {
                    let mut at = Some(*o);
                    while let Some(p) = at.map(|p| &self.heap.objects[p.0 as usize]) {
                        if !p.kind.is_simple_for(key) || p.props.get(key).is_some() {
                            break;
                        }
                        at = p.proto;
                    }
                    if at.is_none() {
                        self.heap.bytes += 40;
                        self.heap.objects[o.0 as usize].props.add(key, value, ALL);
                        return Ok(true);
                    }
                }
                *o
            }
            _ => match self.proto_of_value(base) {
                Some(proto) => proto,
                None => {
                    let (what, name) = (self.show(base), self.names.text(key));
                    return Err(self.type_error(format!("Cannot set properties of {what} (setting '{name}')")));
                }
            },
        };
        self.set_on(start, key, value, base)
    }

    /// Looks for a setter from `start` on, and else puts the value on the receiver.
    pub fn set_on(&mut self, start: Obj, key: Key, value: Value, receiver: &Value) -> Res<bool> {
        let mut at = Some(start);
        while let Some(o) = at {
            match &self.obj(o).kind {
                Kind::Proxy(_) if !self.names.is_private(key) => return crate::proxy::set(self, o, key, value, receiver),
                Kind::Host(Host { exotic: Some(e), .. }) if receiver.as_obj() == Some(o) => {
                    if (e.set)(self, o, key, &value)? {
                        return Ok(true);
                    }
                }
                // There is nothing beyond the end, and nobody else is asked.
                Kind::Typed(t) if t.element != Element::Raw && key.as_index().is_some() => {
                    let t = *t;
                    crate::binary::write(self, &t, key.as_index().unwrap() as usize, &value)?;
                    return Ok(true);
                }
                _ => {}
            }
            if let Some(slot) = self.own(o, key)? {
                match slot.value {
                    Value::Accessor(pair) => {
                        if pair.1.is_undefined() {
                            return Ok(false);
                        }
                        self.call(&pair.1, receiver, &[value])?;
                        return Ok(true);
                    }
                    Value::Cell(_) => return Ok(false),
                    _ if slot.flags & WRITABLE == 0 => return Ok(false),
                    _ => {}
                }
                break;
            }
            at = self.obj(o).proto;
        }
        let Some(o) = receiver.as_obj() else { return Ok(false) };
        if key == n::length && matches!(self.obj(o).kind, Kind::Array(_)) {
            return self.set_length(o, &value);
        }
        if matches!(self.obj(o).kind, Kind::Proxy(_)) {
            let wanted = Wanted { value: Some(value), writable: Some(true), listed: Some(true), changeable: Some(true), ..Wanted::default() };
            return self.define(o, key, wanted);
        }
        match self.own(o, key)? {
            Some(slot) => {
                if matches!(slot.value, Value::Accessor(_)) || slot.flags & WRITABLE == 0 {
                    return Ok(false);
                }
                self.put(o, key, value, slot.flags);
            }
            None => {
                if !self.obj(o).extensible {
                    return Ok(false);
                }
                self.check_index(o, key)?;
                self.put(o, key, value, ALL);
            }
        }
        Ok(true)
    }

    /// Arrays hold all their elements, so that a wild index would take all memory.
    fn check_index(&mut self, o: Obj, key: Key) -> Res<()> {
        if let (Some(i), Kind::Array(list) | Kind::Arguments(list)) = (key.as_index(), &self.obj(o).kind) {
            if i as usize > list.len() + (1 << 24) {
                return Err(self.range_error("The array is too long"));
            }
        }
        Ok(())
    }

    pub(crate) fn set_length(&mut self, o: Obj, value: &Value) -> Res<bool> {
        let length = self.to_number(value)?;
        if length < 0.0 || length.fract() != 0.0 || length > 4294967295.0 || length.is_nan() {
            return Err(self.range_error("Invalid array length"));
        }
        if self.obj(o).lock > 0 {
            return Ok(false);
        }
        let length = length as usize;
        let Kind::Array(list) = &mut self.obj_mut(o).kind else { return Ok(false) };
        if length > list.len() + (1 << 24) {
            return Err(self.range_error("The array is too long"));
        }
        let more = length.saturating_sub(list.len());
        list.resize(length, Value::Empty);
        self.heap.bytes += more * 16;
        Ok(true)
    }

    /// Assigns, and fails when that is not allowed.
    pub fn set_or_fail(&mut self, base: &Value, key: Key, value: Value) -> Res<()> {
        if self.set(base, key, value)? {
            return Ok(());
        }
        let name = self.names.text(key);
        Err(self.type_error(format!("Cannot assign to read only property '{name}'")))
    }

    pub fn define(&mut self, o: Obj, key: Key, wanted: Wanted) -> Res<bool> {
        if self.is_unfinished(o) {
            self.finish_function(o);
        }
        if matches!(self.obj(o).kind, Kind::Proxy(_)) && !self.names.is_private(key) {
            return crate::proxy::define(self, o, key, wanted);
        }
        if let (Kind::Host(Host { exotic: Some(e), .. }), Some(value)) = (&self.obj(o).kind, &wanted.value) {
            if (e.set)(self, o, key, value)? {
                return Ok(true);
            }
        }
        if let (Kind::Typed(t), Some(i)) = (&self.obj(o).kind, key.as_index()) {
            let t = *t;
            if let Some(v) = &wanted.value {
                crate::binary::write(self, &t, i as usize, v)?;
            }
            return Ok((i as usize) < t.length);
        }
        let old = self.own(o, key)?;
        let is_accessor = wanted.get.is_some() || wanted.set.is_some();
        let Some(old) = old else {
            if !self.obj(o).extensible {
                return Ok(false);
            }
            self.check_index(o, key)?;
            let flag = |w: Option<bool>, f: u8| if w == Some(true) { f } else { 0 };
            let flags = flag(wanted.writable, WRITABLE) | flag(wanted.listed, LISTED) | flag(wanted.changeable, CHANGEABLE);
            let value = if is_accessor {
                Value::Accessor(Rc::new((wanted.get.unwrap_or(Value::Undefined), wanted.set.unwrap_or(Value::Undefined))))
            } else {
                wanted.value.unwrap_or(Value::Undefined)
            };
            self.put(o, key, value, flags);
            return Ok(true);
        };
        let was_accessor = matches!(old.value, Value::Accessor(_));
        if old.flags & CHANGEABLE == 0 {
            // Hardly anything is still possible.
            let same = |vm: &Self, a: &Value, b: &Option<Value>| b.as_ref().is_none_or(|b| vm.is_same(a, b));
            let fine = wanted.changeable != Some(true)
                && wanted.listed.is_none_or(|l| l == (old.flags & LISTED != 0))
                && match &old.value {
                    Value::Accessor(pair) => wanted.value.is_none() && wanted.writable.is_none() && same(self, &pair.0, &wanted.get) && same(self, &pair.1, &wanted.set),
                    v => !is_accessor && (old.flags & WRITABLE != 0 || wanted.writable != Some(true) && same(self, v, &wanted.value)),
                };
            if !fine {
                return Ok(false);
            }
        }
        if key == n::length && matches!(self.obj(o).kind, Kind::Array(_)) {
            if let Some(v) = &wanted.value {
                if !self.set_length(o, v)? {
                    return Ok(false);
                }
            }
            if wanted.writable == Some(false) {
                self.obj_mut(o).lock = 2;
            }
            return Ok(true);
        }
        let pick = |w: Option<bool>, f: u8, old: u8| match w {
            Some(true) => f,
            Some(false) => 0,
            None => old & f,
        };
        let writable_before = if is_accessor != was_accessor { 0 } else { old.flags };
        let flags = pick(wanted.writable, WRITABLE, writable_before) | pick(wanted.listed, LISTED, old.flags) | pick(wanted.changeable, CHANGEABLE, old.flags);
        let value = if is_accessor {
            let (get, set) = if let Value::Accessor(pair) = &old.value { (pair.0.clone(), pair.1.clone()) } else { (Value::Undefined, Value::Undefined) };
            Value::Accessor(Rc::new((wanted.get.unwrap_or(get), wanted.set.unwrap_or(set))))
        } else if let Some(v) = wanted.value {
            v
        } else if was_accessor && wanted.writable.is_some() {
            Value::Undefined
        } else {
            old.value
        };
        self.put(o, key, value, flags);
        Ok(true)
    }

    pub fn has(&mut self, start: Obj, key: Key) -> Res<bool> {
        let mut at = Some(start);
        while let Some(o) = at {
            if matches!(self.obj(o).kind, Kind::Proxy(_)) {
                return crate::proxy::has(self, o, key);
            }
            if self.own(o, key)?.is_some() {
                return Ok(true);
            }
            at = self.obj(o).proto;
        }
        Ok(false)
    }

    pub fn delete(&mut self, o: Obj, key: Key) -> Res<bool> {
        if self.is_unfinished(o) {
            self.finish_function(o);
        }
        if matches!(self.obj(o).kind, Kind::Proxy(_)) {
            return crate::proxy::delete(self, o, key);
        }
        if let Kind::Host(Host { exotic: Some(e), .. }) = &self.obj(o).kind {
            if (e.delete)(self, o, key)? {
                return Ok(true);
            }
        }
        let Some(slot) = self.own(o, key)? else { return Ok(true) };
        if slot.flags & CHANGEABLE == 0 {
            return Ok(false);
        }
        let object = self.obj_mut(o);
        if let (Kind::Array(list) | Kind::Arguments(list), Some(i)) = (&mut object.kind, key.as_index()) {
            list[i as usize] = Value::Empty;
        } else {
            object.props.remove(key);
        }
        Ok(true)
    }

    pub fn own_keys(&mut self, o: Obj) -> Res<Vec<Key>> {
        if self.is_unfinished(o) {
            self.finish_function(o);
        }
        let object = self.obj(o);
        let count = |len: usize| (0..len as u32).filter_map(Key::index);
        let mut first: Vec<Key> = match &object.kind {
            Kind::Array(list) | Kind::Arguments(list) => count(list.len()).filter(|k| !list[k.as_index().unwrap() as usize].is_empty()).collect(),
            Kind::Boxed(Value::Str(s)) => count(s.len()).collect(),
            Kind::Typed(t) if t.element != Element::Raw => count(t.length).collect(),
            Kind::Host(Host { exotic: Some(e), .. }) => (e.keys)(self, o),
            Kind::Proxy(_) => return crate::proxy::keys(self, o),
            _ => Vec::new(),
        };
        let object = self.obj(o);
        if matches!(object.kind, Kind::Array(_) | Kind::Boxed(Value::Str(_))) {
            first.push(n::length);
        }
        let more = object.props.keys();
        first.extend(more.into_iter().filter(|k| !self.names.is_private(*k)));
        Ok(first)
    }

    pub fn is_listed(&mut self, o: Obj, key: Key) -> Res<bool> {
        if let Kind::Plain = self.obj(o).kind {
            return Ok(self.obj(o).props.get(key).is_some_and(|(_, f)| f & LISTED != 0));
        }
        Ok(self.own(o, key)?.is_some_and(|s| s.flags & LISTED != 0))
    }

    /// The names of the own properties that are listed.
    pub fn listed_keys(&mut self, o: Obj) -> Res<Vec<Key>> {
        let mut out = Vec::new();
        for key in self.own_keys(o)? {
            if !key.is_symbol() && self.is_listed(o, key)? {
                out.push(key);
            }
        }
        Ok(out)
    }

    pub fn proto(&mut self, o: Obj) -> Res<Option<Obj>> {
        if matches!(self.obj(o).kind, Kind::Proxy(_)) { crate::proxy::proto(self, o) } else { Ok(self.obj(o).proto) }
    }

    pub fn set_proto(&mut self, o: Obj, proto: Option<Obj>) -> Res<bool> {
        if self.obj(o).proto == proto {
            return Ok(true);
        }
        if matches!(self.obj(o).kind, Kind::Proxy(_)) {
            return crate::proxy::set_proto(self, o, proto);
        }
        if !self.obj(o).extensible {
            return Ok(false);
        }
        let mut at = proto;
        while let Some(p) = at {
            if p == o {
                return Ok(false);
            }
            at = self.obj(p).proto;
        }
        self.obj_mut(o).proto = proto;
        Ok(true)
    }

    // Calling

    pub fn is_callable(&self, v: &Value) -> bool {
        let Some(o) = v.as_obj() else { return false };
        match &self.obj(o).kind {
            Kind::Func(_) | Kind::Native(_) | Kind::Bound(_) => true,
            Kind::Proxy(Some((target, _))) => self.is_callable(&Value::Obj(*target)),
            _ => false,
        }
    }

    pub fn is_constructor(&self, v: &Value) -> bool {
        let Some(o) = v.as_obj() else { return false };
        match &self.obj(o).kind {
            Kind::Func(c) => matches!(c.func.kind, FuncKind::Normal | FuncKind::Constructor | FuncKind::DerivedConstructor) && !c.func.is_async && !c.func.is_generator,
            Kind::Native(n) => n.can_construct,
            Kind::Bound(b) => self.is_constructor(&b.0),
            Kind::Proxy(Some((target, _))) => self.is_constructor(&Value::Obj(*target)),
            _ => false,
        }
    }

    pub fn call(&mut self, f: &Value, this: &Value, args: &[Value]) -> Res {
        self.check_depth()?;
        let kept = self.heap.kept.len();
        self.stack.push(f.clone());
        self.stack.push(this.clone());
        self.stack.extend_from_slice(args);
        let (depth, pc) = (self.frames.len(), self.pc);
        let result = match self.enter(args.len()) {
            Ok(Entered::Done) => Ok(self.stack.pop().unwrap_or(Value::Undefined)),
            Ok(Entered::Frame) => self.run(depth),
            Err(e) => Err(e),
        };
        self.pc = pc;
        self.settle(kept, result)
    }

    /// Only the result of a call is still to be kept.
    fn settle(&mut self, kept: usize, result: Res) -> Res {
        self.heap.kept.truncate(kept);
        if let Ok(Value::Obj(o)) | Err(Value::Obj(o)) = &result {
            self.heap.kept.push(*o);
        }
        result
    }

    pub fn call_method(&mut self, base: &Value, key: Key, args: &[Value]) -> Res {
        let f = self.get(base, key)?;
        self.call(&f, base, args)
    }

    pub fn construct(&mut self, f: &Value, args: &[Value], new_target: &Value) -> Res {
        self.check_depth()?;
        let kept = self.heap.kept.len();
        self.stack.push(f.clone());
        self.stack.push(Value::Undefined);
        self.stack.extend_from_slice(args);
        let (depth, pc) = (self.frames.len(), self.pc);
        let result = match self.enter_new(args.len(), new_target.clone()) {
            Ok(Entered::Done) => Ok(self.stack.pop().unwrap_or(Value::Undefined)),
            Ok(Entered::Frame) => self.run(depth),
            Err(e) => Err(e),
        };
        self.pc = pc;
        self.settle(kept, result)
    }

    /// What the source has where a call fails, for the message.
    fn called(&mut self) -> String {
        let text = (|| {
            let f = self.frames.last()?;
            let Kind::Func(c) = &self.obj(f.func).kind else { return None };
            let pos = f.code.place(self.pc.saturating_sub(1))? as usize;
            let before = c.func.source.text.get(..pos)?;
            let part = |c: char| c.is_alphanumeric() || "_$.?#".contains(c);
            let start = before.rfind(|c: char| !part(c)).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
            Some(before[start..].trim_matches(['.', '?']).to_string()).filter(|t| !t.is_empty())
        })();
        text.unwrap_or_else(|| "This value".into())
    }

    fn fail_call(&mut self, start: usize, constructs: bool) -> Value {
        let value = self.stack[start].clone();
        self.stack.truncate(start);
        let mut what = self.called();
        if what == "This value" && !matches!(value, Value::Obj(_)) {
            what = self.show(&value);
        }
        self.type_error(format!("{what} is not a {}", if constructs { "constructor" } else { "function" }))
    }

    /// Calls what lies on the stack with so many arguments.
    #[inline(never)]
    fn enter(&mut self, mut count: usize) -> Res<Entered> {
        loop {
            let start = self.stack.len() - count - 2;
            let Value::Obj(f) = self.stack[start] else { return Err(self.fail_call(start, false)) };
            match &self.heap.objects[f.0 as usize].kind {
                Kind::Func(c) => {
                    let func = &c.func;
                    let Some(code) = func.code.get().cloned() else {
                        let func = func.clone();
                        code_of(&func).map_err(|e| self.syntax_error(e, &func.source))?;
                        continue;
                    };
                    let (loose, pauses) = (!func.strict && !matches!(func.kind, FuncKind::Module), func.is_generator || func.is_async);
                    if matches!(func.kind, FuncKind::Constructor | FuncKind::DerivedConstructor) {
                        let name = self.names.text(c.name);
                        self.stack.truncate(start);
                        return Err(self.type_error(format!("Class constructor {name} cannot be invoked without 'new'")));
                    }
                    let this = std::mem::replace(&mut self.stack[start + 1], Value::Undefined);
                    let this = if !loose {
                        this
                    } else {
                        match this {
                            Value::Undefined | Value::Null => self.global.into(),
                            Value::Obj(_) => this,
                            v => self.to_object(&v)?.into(),
                        }
                    };
                    self.push_frame(f, code, start, count, this, None)?;
                    if pauses {
                        return self.begin_coroutine(f);
                    }
                    return Ok(Entered::Frame);
                }
                Kind::Native(native) => {
                    match native.special {
                        Special::No => {}
                        Special::Call => {
                            // `f.call(this, a)` is `f(a)`: everything moves by one.
                            self.stack.remove(start);
                            if count == 0 {
                                self.stack.push(Value::Undefined);
                            } else {
                                count -= 1;
                            }
                            continue;
                        }
                        Special::Apply => {
                            let list = if count > 1 { self.stack[start + 3].clone() } else { Value::Undefined };
                            let this = if count > 0 { self.stack[start + 2].clone() } else { Value::Undefined };
                            let args = self.list_from(&list)?;
                            self.stack.truncate(start + 2);
                            self.stack.remove(start);
                            self.stack.push(this);
                            count = args.len();
                            self.stack.extend(args);
                            continue;
                        }
                        Special::CodeAt => {
                            if let [Value::Str(s), Value::Num(i), ..] = &self.stack[start + 1..]
                                && *i >= 0.0
                                && let Some(&unit) = s.units().get(*i as usize)
                            {
                                self.stack.truncate(start);
                                self.stack.push(Value::Num(unit as f64));
                                return Ok(Entered::Done);
                            }
                        }
                        Special::Resume(mode) => {
                            let value = if count > 0 { self.stack[start + 2].clone() } else { Value::Undefined };
                            let this = self.stack[start + 1].clone();
                            self.stack.truncate(start);
                            return self.resume_generator(&this, mode, value);
                        }
                    }
                    let run = native.run;
                    let args = Args { this: self.stack[start + 1].clone(), new_target: None, callee: f, start: start + 2, count };
                    return self.run_native(run, args, start);
                }
                Kind::Bound(b) => {
                    let (target, this, first) = (b.0.clone(), b.1.clone(), b.2.clone());
                    self.stack[start] = target;
                    self.stack[start + 1] = this;
                    count += first.len();
                    self.stack.splice(start + 2..start + 2, first);
                }
                Kind::Proxy(_) => {
                    let args = self.stack[start + 2..].to_vec();
                    let this = self.stack[start + 1].clone();
                    let result = crate::proxy::call(self, f, &this, args);
                    self.stack.truncate(start);
                    self.stack.push(result?);
                    return Ok(Entered::Done);
                }
                _ => return Err(self.fail_call(start, false)),
            }
        }
    }

    #[inline(never)]
    fn run_native(&mut self, run: NativeFn, args: Args, start: usize) -> Res<Entered> {
        let kept = self.heap.kept.len();
        let result = run(self, &args);
        self.stack.truncate(start);
        self.stack.push(result?);
        self.heap.kept.truncate(kept);
        // One call can make a great deal, so it is not left for later to look at that.
        if self.heap.is_full() && (self.nested < 2 || self.heap.used() > self.limits.memory) {
            self.fuel = 1;
            self.check_room(0)?;
        }
        Ok(Entered::Done)
    }

    fn enter_new(&mut self, mut count: usize, mut new_target: Value) -> Res<Entered> {
        loop {
            let start = self.stack.len() - count - 2;
            let Value::Obj(f) = self.stack[start] else { return Err(self.fail_call(start, true)) };
            if !self.is_constructor(&Value::Obj(f)) {
                return Err(self.fail_call(start, true));
            }
            match &self.heap.objects[f.0 as usize].kind {
                Kind::Func(c) => {
                    let func = &c.func;
                    let Some(code) = func.code.get().cloned() else {
                        let func = func.clone();
                        code_of(&func).map_err(|e| self.syntax_error(e, &func.source))?;
                        continue;
                    };
                    let this = if func.kind == FuncKind::DerivedConstructor {
                        Value::Empty
                    } else {
                        let proto = self.proto_for(&new_target, self.protos.object)?;
                        self.heap.alloc(Some(proto), Kind::Plain).into()
                    };
                    self.push_frame(f, code, start, count, this, new_target.as_obj())?;
                    return Ok(Entered::Frame);
                }
                Kind::Native(native) => {
                    let run = native.run;
                    let args = Args { this: Value::Undefined, new_target: Some(new_target), callee: f, start: start + 2, count };
                    return self.run_native(run, args, start);
                }
                Kind::Bound(b) => {
                    let (target, first) = (b.0.clone(), b.2.clone());
                    if new_target.as_obj() == Some(f) {
                        new_target = target.clone();
                    }
                    self.stack[start] = target;
                    count += first.len();
                    self.stack.splice(start + 2..start + 2, first);
                }
                Kind::Proxy(_) => {
                    let args = self.stack[start + 2..].to_vec();
                    let result = crate::proxy::construct(self, f, args, &new_target);
                    self.stack.truncate(start);
                    self.stack.push(result?);
                    return Ok(Entered::Done);
                }
                _ => return Err(self.fail_call(start, true)),
            }
        }
    }

    /// What objects made for `new_target` inherit from.
    pub fn proto_for(&mut self, new_target: &Value, usual: Obj) -> Res<Obj> {
        match new_target {
            Value::Obj(o) => Ok(self.get_obj(*o, n::prototype)?.as_obj().unwrap_or(usual)),
            _ => Ok(usual),
        }
    }

    #[inline]
    fn push_frame(&mut self, func: Obj, code: Rc<Code>, start: usize, count: usize, this: Value, new_target: Option<Obj>) -> Res<()> {
        if self.fuel == 1 {
            // These are no longer on the stack, and what is not used may be freed now.
            self.heap.kept.extend(this.as_obj().into_iter().chain(new_target));
        }
        self.burn()?;
        if self.frames.len() > MAX_FRAMES {
            self.stack.truncate(start);
            return Err(self.range_error("Maximum call stack size exceeded"));
        }
        let rare = code.needs_arguments.then(|| Box::new(Rare { arguments: self.stack[start + 2..].to_vec(), ..Rare::default() }));
        if count > code.params {
            self.stack.truncate(start + 2 + code.params);
        }
        for _ in self.stack.len()..start + 2 + code.locals {
            self.stack.push(Value::Undefined);
        }
        if let Some(f) = self.frames.last_mut() {
            f.pc = self.pc as u32;
        }
        self.pc = 0;
        self.frames.push(Frame { code, this, rare, pc: 0, start: start as u32, func, new_target, constructs: new_target.is_some(), mode: Mode::Next });
        Ok(())
    }

    // Functions that pause

    fn begin_coroutine(&mut self, f: Obj) -> Res<Entered> {
        let Kind::Func(c) = &self.obj(f).kind else { unreachable!("it was entered") };
        let func = c.func.clone();
        let (kind, proto) = match (func.is_generator, func.is_async) {
            (true, false) => (CoroutineKind::Generator, self.protos.generator),
            (true, true) => (CoroutineKind::AsyncGenerator, self.protos.async_generator),
            _ => (CoroutineKind::Async, self.protos.object),
        };
        let proto = if func.is_generator { self.proto_for(&f.into(), proto)? } else { proto };
        let promise = (kind == CoroutineKind::Async).then(|| self.new_promise());
        let c = Coroutine { kind, frame: None, stack: Vec::new(), started: false, done: false, promise, queue: VecDeque::new() };
        let co = self.heap.alloc(Some(proto), Kind::Coroutine(Box::new(c)));
        self.frames.last_mut().unwrap().rare().coroutine = Some(co);
        if kind == CoroutineKind::Async {
            return Ok(Entered::Frame);
        }
        // Generators wait for the first `next()`.
        self.suspend();
        self.stack.push(co.into());
        Ok(Entered::Done)
    }

    pub(crate) fn coroutine(&mut self, co: Obj) -> &mut Coroutine {
        match &mut self.obj_mut(co).kind {
            Kind::Coroutine(c) => c,
            _ => unreachable!("only coroutines are resumed"),
        }
    }

    /// Takes the running function and its part of the stack away.
    fn suspend(&mut self) -> Obj {
        let mut frame = self.frames.pop().unwrap();
        frame.pc = self.pc as u32;
        let stack = self.stack.split_off(frame.start as usize);
        let co = frame.coroutine().unwrap();
        let c = self.coroutine(co);
        c.stack = stack;
        c.frame = Some(Box::new(frame));
        self.back();
        co
    }

    /// Goes on in the frame that is now the last.
    fn back(&mut self) {
        if let Some(f) = self.frames.last() {
            self.pc = f.pc as usize;
        }
    }

    /// Puts a paused function back to work. It must be paused.
    fn resume(&mut self, co: Obj, mode: Mode, value: Value) {
        let c = self.coroutine(co);
        let started = std::mem::replace(&mut c.started, true);
        let mut frame = *c.frame.take().expect("a paused function");
        let stack = std::mem::take(&mut c.stack);
        frame.start = self.stack.len() as u32;
        self.stack.extend(stack);
        if let Some(f) = self.frames.last_mut() {
            f.pc = self.pc as u32;
        }
        self.pc = frame.pc as usize;
        if started {
            let op = frame.code.ops.get(self.pc).copied();
            match (mode, op) {
                (_, Some(Op::YieldAll)) => {
                    frame.mode = mode;
                    self.stack.push(value);
                }
                (Mode::Next, Some(Op::Resume(target))) => {
                    self.pc = target as usize;
                    self.stack.push(value);
                }
                (Mode::Return, Some(Op::Resume(_))) => {
                    self.pc += 1;
                    self.stack.push(value);
                }
                (Mode::Throw, _) => self.pending = Some(value),
                _ => self.stack.push(value),
            }
        }
        self.frames.push(frame);
    }

    /// Resumes and runs until it pauses again.
    pub(crate) fn resume_now(&mut self, co: Obj, mode: Mode, value: Value) -> Res {
        self.check_depth()?;
        let kept = self.heap.kept.len();
        let (depth, pc) = (self.frames.len(), self.pc);
        self.resume(co, mode, value);
        let result = self.run(depth);
        self.pc = pc;
        self.settle(kept, result)
    }

    fn resume_generator(&mut self, this: &Value, mode: Mode, value: Value) -> Res<Entered> {
        let co = match this.as_obj().map(|o| (o, &self.obj(o).kind)) {
            Some((o, Kind::Coroutine(c))) if c.kind == CoroutineKind::Generator => o,
            _ => return Err(self.type_error("next method called on incompatible receiver")),
        };
        let c = self.coroutine(co);
        if c.done || !c.started && mode != Mode::Next {
            c.done = true;
            (c.frame, c.stack) = (None, Vec::new());
            if mode == Mode::Throw {
                return Err(value);
            }
            let value = if mode == Mode::Return { value } else { Value::Undefined };
            let result = self.iter_result(value, true);
            self.stack.push(result);
            return Ok(Entered::Done);
        }
        if c.frame.is_none() {
            return Err(self.type_error("Generator is already running"));
        }
        self.resume(co, mode, value);
        Ok(Entered::Frame)
    }

    pub fn iter_result(&mut self, value: Value, done: bool) -> Value {
        let o = self.object();
        self.put(o, n::value, value, ALL);
        self.put(o, n::done, Value::Bool(done), ALL);
        o.into()
    }

    /// What the caller of a paused or finished function gets.
    fn hand_out(&mut self, co: Obj, value: Value, done: bool) -> Value {
        let c = self.coroutine(co);
        c.done |= done;
        match c.kind {
            CoroutineKind::Generator => self.iter_result(value, done),
            // The one who called has the promise from the first time.
            CoroutineKind::Async => {
                let first = !std::mem::replace(&mut c.started, true);
                let promise = c.promise.unwrap();
                if done {
                    self.resolve_promise(promise, value);
                }
                if first { promise.into() } else { Value::Undefined }
            }
            CoroutineKind::AsyncGenerator => {
                crate::promise::answer_request(self, co, Ok(value), done);
                Value::Undefined
            }
        }
    }

    /// The running function ends with a value. Says whether that was the last one to run.
    #[inline(never)]
    fn finish(&mut self, value: Value, depth: usize) -> Option<Value> {
        let f = self.frames.pop().unwrap();
        self.stack.truncate(f.start as usize);
        self.back();
        let result = if f.constructs && !matches!(value, Value::Obj(_)) {
            f.this
        } else if let Some(co) = f.coroutine() {
            self.hand_out(co, value, true)
        } else {
            value
        };
        if self.frames.len() == depth {
            return Some(result);
        }
        self.stack.push(result);
        None
    }

    /// Looks for the nearest `catch`. Some when an async function ended the last frame.
    fn unwind(&mut self, error: Value, depth: usize) -> Res<Option<Value>> {
        let mut error = error;
        while self.frames.len() > depth {
            let f = self.frames.last_mut().unwrap();
            if self.stopped.is_none() {
                if let Some(target) = f.rare.as_mut().and_then(|r| r.tries.pop()) {
                    self.pc = target as usize;
                    let floor = f.start as usize + 2 + f.code.locals;
                    self.stack.truncate(floor);
                    self.stack.push(error);
                    return Ok(None);
                }
            }
            let f = self.frames.pop().unwrap();
            self.stack.truncate(f.start as usize);
            self.back();
            let Some(co) = f.coroutine() else { continue };
            let c = self.coroutine(co);
            c.done = true;
            if self.stopped.is_some() {
                continue;
            }
            let c = self.coroutine(co);
            let result = match c.kind {
                CoroutineKind::Generator => continue,
                CoroutineKind::Async => {
                    let first = !std::mem::replace(&mut c.started, true);
                    let promise = c.promise.unwrap();
                    self.reject_promise(promise, std::mem::replace(&mut error, Value::Undefined));
                    if first { promise.into() } else { Value::Undefined }
                }
                CoroutineKind::AsyncGenerator => {
                    crate::promise::answer_request(self, co, Err(std::mem::replace(&mut error, Value::Undefined)), true);
                    Value::Undefined
                }
            };
            if self.frames.len() == depth {
                return Ok(Some(result));
            }
            self.stack.push(result);
            return Ok(None);
        }
        Err(error)
    }

    fn run(&mut self, depth: usize) -> Res {
        let kept = self.heap.kept.len();
        self.nested += 1;
        let result = loop {
            match self.steps(depth, kept) {
                Ok(v) => break Ok(v),
                Err(e) => match self.unwind(e, depth) {
                    Ok(None) => {}
                    Ok(Some(v)) => break Ok(v),
                    Err(e) => break Err(e),
                },
            }
        };
        self.nested -= 1;
        result
    }

    pub(crate) fn closure(&mut self, func: &Rc<Func>, cells: Rc<[u32]>) -> Obj {
        let proto = match (func.is_async, func.is_generator) {
            (false, false) => self.protos.function,
            (true, false) => self.protos.async_function,
            (false, true) => self.protos.generator_function,
            (true, true) => self.protos.async_generator_function,
        };
        self.heap.alloc(Some(proto), Kind::Func(Box::new(Closure { func: func.clone(), cells, name: func.name, fresh: true, home: None, fields: None })))
    }

    #[inline(never)]
    fn no_value(&mut self) -> Value {
        self.reference_error("Cannot access a variable before initialization")
    }

    #[inline(never)]
    fn get_global(&mut self, key: Key) -> Res<Option<Value>> {
        if let Some((v, _)) = self.lexicals.get(key) {
            if v.is_empty() {
                return Err(self.no_value());
            }
            return Ok(Some(v.clone()));
        }
        let global = self.global;
        if let Some((v, _)) = self.obj(global).props.get(key) {
            let v = v.clone();
            return self.read(v, &global.into()).map(Some);
        }
        if self.has(global, key)? { self.get_obj(global, key).map(Some) } else { Ok(None) }
    }

    /// Runs until the frame at `depth` is done.
    fn steps(&mut self, depth: usize, kept: usize) -> Res {
        'frame: loop {
            if self.pending.is_some() {
                return Err(self.pending.take().unwrap());
            }
            let frame = self.frames.last().unwrap();
            let code = frame.code.clone();
            let ops = &code.ops[..];
            let base = frame.start as usize + 2;
            let cells = match &self.heap.objects[frame.func.0 as usize].kind {
                Kind::Func(c) => c.cells.clone(),
                _ => unreachable!("only functions with code run"),
            };
            // The same as `self.pc`, which is for the others to see.
            let mut pc = self.pc;
            macro_rules! up {
                ($i:expr) => {
                    cells[$i as usize] as usize
                };
            }
            macro_rules! pop {
                () => {
                    self.stack.pop().unwrap_or(Value::Undefined)
                };
            }
            macro_rules! push {
                ($v:expr) => {{
                    let v = $v;
                    self.stack.push(v)
                }};
            }
            // Copies a value to the top. The usual kinds go straight there; by way of a temporary
            // place, the processor has to wait for them.
            macro_rules! copy {
                ($v:expr) => {
                    match $v {
                        Value::Num(v) => {
                            let v = *v;
                            self.stack.push(Value::Num(v))
                        }
                        Value::Obj(o) => {
                            let o = *o;
                            self.stack.push(Value::Obj(o))
                        }
                        v => {
                            let v = v.clone();
                            self.stack.push(v)
                        }
                    }
                };
            }
            // Takes the last value away. Most kinds have nothing to free.
            macro_rules! drop_top {
                () => {
                    match self.stack.last() {
                        Some(Value::Num(_) | Value::Obj(_) | Value::Bool(_) | Value::Undefined) => std::mem::forget(self.stack.pop()),
                        _ => drop(self.stack.pop()),
                    }
                };
            }
            // What comes out of a calculation mostly goes to a variable or decides a jump.
            macro_rules! number {
                ($v:expr) => {{
                    let v = $v;
                    if let Op::Set(to) = ops[pc] {
                        pc += 1;
                        match &mut self.stack[base + to as usize] {
                            Value::Num(old) => *old = v,
                            old => *old = Value::Num(v),
                        }
                    } else {
                        self.stack.push(Value::Num(v));
                    }
                }};
            }
            macro_rules! yes_no {
                ($v:expr) => {{
                    let yes = $v;
                    if let Op::JumpIfNot(t) = ops[pc] {
                        pc += 1;
                        if !yes {
                            jump!(t);
                        }
                    } else {
                        self.stack.push(Value::Bool(yes));
                    }
                }};
            }
            // The element of an array, if that is what these two values stand for.
            macro_rules! element {
                ($object:expr, $key:expr) => {
                    match ($object, $key) {
                        (Value::Obj(o), Value::Num(i)) => match &self.heap.objects[o.0 as usize].kind {
                            Kind::Array(list) if *i as usize as f64 == *i => list.get(*i as usize).filter(|v| !v.is_empty()),
                            _ => None,
                        },
                        _ => None,
                    }
                };
            }
            macro_rules! top {
                () => {
                    self.stack.last_mut().unwrap()
                };
            }
            macro_rules! jump {
                ($t:expr) => {{
                    let t = $t as usize;
                    if t < pc {
                        (pc, self.pc) = (t, t);
                        self.fuel -= 1;
                        // Strings can grow large within few rounds.
                        if self.fuel & 7 == 0 && (self.fuel == 0 || crate::string::bytes_in_use() > self.limits.memory) {
                            self.heap.kept.truncate(kept);
                            self.refuel()?;
                        }
                    } else {
                        pc = t;
                    }
                }};
            }
            macro_rules! entered {
                ($e:expr) => {
                    match $e? {
                        Entered::Frame => continue 'frame,
                        Entered::Done => pc = self.pc,
                    }
                };
            }
            loop {
                let op = ops[pc];
                pc += 1;
                self.pc = pc;
                match op {
                    Op::Undefined => push!(Value::Undefined),
                    Op::Null => push!(Value::Null),
                    Op::True => push!(Value::Bool(true)),
                    Op::False => push!(Value::Bool(false)),
                    Op::Int(i) => push!(Value::Num(i as f64)),
                    Op::Const(i) => push!(match &code.constants[i as usize] {
                        Const::Num(v) => Value::Num(*v),
                        Const::Str(s) => Value::Str(s.clone()),
                        Const::Big(b) => Value::Big(b.clone()),
                        _ => Value::Undefined,
                    }),
                    Op::Pop => drop_top!(),
                    Op::Dup => copy!(self.stack.last().unwrap()),
                    Op::Dup2 => {
                        let len = self.stack.len();
                        copy!(&self.stack[len - 2]);
                        copy!(&self.stack[len - 1]);
                    }
                    Op::GetChecked(s) => {
                        let v = &self.stack[base + s as usize];
                        if v.is_empty() {
                            return Err(self.no_value());
                        }
                        copy!(v);
                    }
                    Op::Swap => {
                        let len = self.stack.len();
                        self.stack.swap(len - 1, len - 2);
                    }
                    Op::This => push!(self.frames.last().unwrap().this.clone()),
                    Op::Get(s) => copy!(&self.stack[base + s as usize]),
                    Op::GetBinary(s) => {
                        let first = &self.stack[base + s as usize];
                        let second = match ops[pc] {
                            Op::Get(s) => match &self.stack[base + s as usize] {
                                Value::Num(v) => Some(*v),
                                _ => None,
                            },
                            Op::Int(v) => Some(v as f64),
                            _ => None,
                        };
                        if let (Value::Num(x), Some(y), Op::Binary(op)) = (first, second, ops[pc + 1]) {
                            let x = *x;
                            pc += 2;
                            if op.compares() { yes_no!(compare(op, x, y)) } else { number!(calculate(op, x, y)) }
                        } else {
                            copy!(first);
                        }
                    }
                    Op::GetCount(s) => {
                        let by = if ops[pc + 1] == Op::Inc { 1.0 } else { -1.0 };
                        match &mut self.stack[base + s as usize] {
                            Value::Num(v) => {
                                *v += by;
                                pc += 3;
                            }
                            v => push!(v.clone()),
                        }
                    }
                    Op::GetGetProp(s) => {
                        let Op::GetProp(key) = ops[pc] else { unreachable!("a property follows") };
                        pc += 1;
                        self.pc = pc;
                        let object = &self.stack[base + s as usize];
                        if key == n::length
                            && let Some(length) = self.length_of(object)
                        {
                            number!(length);
                            continue;
                        }
                        match Self::look(&self.heap, self.protos.string, object, key, &code.hints[pc - 1]) {
                            Some(v) if v.is_plain() => copy!(v),
                            _ => {
                                let object = object.clone();
                                push!(self.get(&object, key)?);
                            }
                        }
                    }
                    Op::GetGetElem(s) => {
                        let Op::Get(key) = ops[pc] else { unreachable!("a variable follows") };
                        pc += 2;
                        self.pc = pc;
                        let (object, key) = (&self.stack[base + s as usize], &self.stack[base + key as usize]);
                        if let Some(v) = element!(object, key) {
                            copy!(v);
                        } else {
                            let (object, key) = (object.clone(), key.clone());
                            push!(self.get_elem(&object, &key)?);
                        }
                    }
                    Op::Set(s) => {
                        if let (Some(&Value::Num(v)), true) = (self.stack.last(), matches!(self.stack[base + s as usize], Value::Num(_) | Value::Undefined)) {
                            self.stack[base + s as usize] = Value::Num(v);
                            std::mem::forget(self.stack.pop());
                        } else {
                            let v = pop!();
                            self.stack[base + s as usize] = v;
                        }
                    }
                    Op::GetCell(s) | Op::GetCellChecked(s) => {
                        let Value::Cell(c) = self.stack[base + s as usize] else { unreachable!("the variable has a cell") };
                        let v = self.heap.cells[c as usize].clone();
                        if v.is_empty() && matches!(op, Op::GetCellChecked(_)) {
                            return Err(self.no_value());
                        }
                        push!(v);
                    }
                    Op::SetCell(s) | Op::SetCellChecked(s) => {
                        let Value::Cell(c) = self.stack[base + s as usize] else { unreachable!("the variable has a cell") };
                        let v = pop!();
                        let cell = &mut self.heap.cells[c as usize];
                        if cell.is_empty() && matches!(op, Op::SetCellChecked(_)) {
                            return Err(self.no_value());
                        }
                        *cell = v;
                    }
                    Op::GetUp(i) => copy!(&self.heap.cells[up!(i)]),
                    Op::GetUpChecked(i) => {
                        let v = self.heap.cells[up!(i)].clone();
                        if v.is_empty() {
                            return Err(self.no_value());
                        }
                        push!(v);
                    }
                    Op::SetUp(i) => {
                        let (at, v) = (up!(i), pop!());
                        self.heap.cells[at] = v;
                    }
                    Op::SetUpChecked(i) => {
                        let (at, v) = (up!(i), pop!());
                        if self.heap.cells[at].is_empty() {
                            return Err(self.no_value());
                        }
                        self.heap.cells[at] = v;
                    }
                    Op::GetGlobal(key) => {
                        let hint = &code.hints[pc - 1];
                        let found = match self.lexicals.get_at(key, hint) {
                            Some(v) => Some(v).filter(|v| !v.is_empty()),
                            None => self.heap.objects[self.global.0 as usize].props.get_at(key, hint).filter(|v| v.is_plain()),
                        };
                        if let Some(v) = found {
                            copy!(v);
                            continue;
                        }
                        match self.get_global(key)? {
                        Some(v) => push!(v),
                        None => {
                            let name = self.names.text(key);
                            return Err(self.reference_error(&format!("{name} is not defined")));
                        }
                        }
                    }
                    Op::GetProp(key) => {
                        let object = self.stack.last().unwrap();
                        if key == n::length
                            && let Some(length) = self.length_of(object)
                        {
                            drop_top!();
                            number!(length);
                            continue;
                        }
                        match Self::look(&self.heap, self.protos.string, object, key, &code.hints[pc - 1]) {
                            Some(v) if v.is_plain() => {
                                drop_top!();
                                copy!(v);
                            }
                            _ => {
                                let object = pop!();
                                push!(self.get(&object, key)?);
                            }
                        }
                    }
                    Op::SetProp(key) => {
                        // Only its value is of use to most.
                        let unused = ops[pc] == Op::Pop;
                        let value = pop!();
                        let object = pop!();
                        if let Value::Obj(o) = object {
                            let o = &mut self.heap.objects[o.0 as usize];
                            if o.kind.is_simple_for(key) {
                                if let Some((old, flags)) = o.props.set_at(key, &code.hints[pc - 1]) {
                                    if flags & WRITABLE != 0 && old.is_plain() {
                                        if unused {
                                            pc += 1;
                                            *old = value;
                                        } else {
                                            *old = value.clone();
                                            push!(value);
                                        }
                                        continue;
                                    }
                                }
                            }
                        }
                        if !self.set(&object, key, value.clone())? && code.strict {
                            let name = self.names.text(key);
                            return Err(self.type_error(format!("Cannot assign to read only property '{name}' of object")));
                        }
                        push!(value);
                    }
                    Op::GetElem => {
                        let len = self.stack.len();
                        if let Some(v) = element!(&self.stack[len - 2], &self.stack[len - 1]) {
                            std::mem::forget(self.stack.pop());
                            std::mem::forget(self.stack.pop());
                            copy!(v);
                            continue;
                        }
                        let key = pop!();
                        let object = pop!();
                        push!(self.get_elem(&object, &key)?);
                    }
                    Op::SetElem => {
                        let value = pop!();
                        let key = pop!();
                        let object = pop!();
                        self.set_elem(&object, &key, value.clone(), code.strict)?;
                        push!(value);
                    }
                    Op::GetMethod(key) => {
                        let object = self.stack.last().unwrap();
                        let found = Self::look(&self.heap, self.protos.string, object, key, &code.hints[pc - 1]);
                        if let (&Value::Obj(o), Some(&Value::Obj(f))) = (object, found) {
                            *top!() = Value::Obj(f);
                            self.stack.push(Value::Obj(o));
                            continue;
                        }
                        let object = pop!();
                        push!(self.get(&object, key)?);
                        push!(object);
                    }
                    Op::Binary(op) => {
                        if let ([.., Value::Num(x), Value::Num(y)], true) = (&self.stack[..], op.is_for_numbers()) {
                            let (x, y) = (*x, *y);
                            std::mem::forget(self.stack.pop());
                            std::mem::forget(self.stack.pop());
                            if op.compares() { yes_no!(compare(op, x, y)) } else { number!(calculate(op, x, y)) }
                        } else if let (Binary::StrictEq | Binary::StrictNe, [.., x, y]) = (op, &self.stack[..]) {
                            let same = self.strict_equals(x, y);
                            drop_top!();
                            drop_top!();
                            yes_no!(same == (op == Binary::StrictEq));
                        } else if let (Binary::In, [.., i, list]) = (op, &self.stack[..])
                            && element!(list, i).is_some()
                        {
                            drop_top!();
                            drop_top!();
                            yes_no!(true);
                        } else {
                            let b = pop!();
                            let a = pop!();
                            push!(self.binary(op, &a, &b)?);
                        }
                    }
                    Op::Not => {
                        let yes = self.truthy(self.stack.last().unwrap());
                        drop_top!();
                        yes_no!(!yes);
                    }
                    Op::Jump(t) => jump!(t),
                    Op::JumpIf(t) => {
                        let yes = self.truthy(self.stack.last().unwrap());
                        drop_top!();
                        if yes {
                            jump!(t);
                        }
                    }
                    Op::JumpIfNot(t) => {
                        let yes = self.truthy(self.stack.last().unwrap());
                        drop_top!();
                        if !yes {
                            jump!(t);
                        }
                    }
                    Op::JumpAnd(t) | Op::JumpOr(t) => {
                        let v = self.stack.last().unwrap();
                        if self.truthy(v) == matches!(op, Op::JumpOr(_)) { jump!(t) } else { drop_top!() }
                    }
                    Op::JumpNullish(t) => {
                        if top!().is_nothing() { drop(pop!()) } else { jump!(t) }
                    }
                    Op::JumpDefined(t) => {
                        if top!().is_undefined() { drop(pop!()) } else { jump!(t) }
                    }
                    Op::JumpNotNullish(t) => {
                        if !top!().is_nothing() {
                            jump!(t);
                        }
                    }
                    Op::Call(count) => entered!(self.enter(count as usize)),
                    Op::Return => {
                        let value = pop!();
                        match self.finish(value, depth) {
                            Some(v) => return Ok(v),
                            None => continue 'frame,
                        }
                    }
                    Op::Next(s, t) => {
                        let iter = self.stack[base + s as usize].clone();
                        match self.advance(&iter)? {
                            Some(v) => push!(v),
                            None => jump!(t),
                        }
                    }
                    _ => match self.other_step(op, &code, base, depth)? {
                        Flow::On(to) => pc = to,
                        Flow::Frame => continue 'frame,
                        Flow::Done(v) => return Ok(v),
                    },
                }
            }
        }
    }

    /// The steps that are rare, or that do so much that one call more makes no difference. In the
    /// loop of the others they would only be in the way: with fewer steps in it, the compiler
    /// keeps what they all need in registers.
    #[inline(never)]
    fn other_step(&mut self, op: Op, code: &Rc<Code>, base: usize, depth: usize) -> Res<Flow> {
        let mut pc = self.pc;
        macro_rules! pop {
            () => {
                self.stack.pop().unwrap_or(Value::Undefined)
            };
        }
        macro_rules! push {
            ($v:expr) => {{
                let v = $v;
                self.stack.push(v)
            }};
        }
        macro_rules! top {
            () => {
                self.stack.last_mut().unwrap()
            };
        }
        macro_rules! entered {
            ($e:expr) => {
                match $e? {
                    Entered::Frame => return Ok(Flow::Frame),
                    Entered::Done => {}
                }
            };
        }
        match op {
            Op::NewTarget => push!(self.frames.last().unwrap().new_target.map_or(Value::Undefined, Value::Obj)),
            Op::Func => push!(self.frames.last().unwrap().func.into()),
            Op::NewCell(s) => self.stack[base + s as usize] = Value::Cell(self.heap.cell(Value::Empty)),
            Op::WrapCell(s) => {
                let v = std::mem::replace(&mut self.stack[base + s as usize], Value::Undefined);
                self.stack[base + s as usize] = Value::Cell(self.heap.cell(v));
            }
            Op::CopyCell(s) => {
                if let Value::Cell(c) = self.stack[base + s as usize] {
                    let v = self.heap.cells[c as usize].clone();
                    self.stack[base + s as usize] = Value::Cell(self.heap.cell(v));
                }
            }
            Op::TypeOfGlobal(key) => {
                let v = self.get_global(key)?.unwrap_or(Value::Undefined);
                let name = self.type_of(&v);
                push!(self.names.text(name).into());
            }
            Op::SetGlobal(key) => {
                let v = pop!();
                match self.lexicals.get_mut(key) {
                    Some((old, _)) if old.is_empty() => return Err(self.no_value()),
                    Some((_, flags)) if *flags & WRITABLE == 0 => return Err(self.type_error("Assignment to constant variable.")),
                    Some((old, _)) => *old = v,
                    None => {
                        let global = self.global;
                        if code.strict && !self.has(global, key)? {
                            let name = self.names.text(key);
                            return Err(self.reference_error(&format!("{name} is not defined")));
                        }
                        if !self.set(&global.into(), key, v)? && code.strict {
                            return Err(self.type_error("Cannot assign to read only property"));
                        }
                    }
                }
            }
            Op::DeclareVar(key) => {
                let global = self.global;
                if self.lexicals.get(key).is_some() {
                    return Err(self.declared_twice(key));
                }
                if self.own(global, key)?.is_none() {
                    self.put(global, key, Value::Undefined, WRITABLE | LISTED);
                }
            }
            Op::DeclareLexical(key) | Op::DeclareConst(key) => {
                let global = self.global;
                let is_var = self.obj(global).props.get(key).is_some_and(|(_, f)| f & CHANGEABLE == 0);
                if self.lexicals.get(key).is_some() || is_var {
                    return Err(self.declared_twice(key));
                }
                self.lexicals.put(key, Value::Empty, if matches!(op, Op::DeclareConst(_)) { 0 } else { WRITABLE });
            }
            Op::InitLexical(key) => {
                let v = pop!();
                if let Some((old, _)) = self.lexicals.get_mut(key) {
                    *old = v;
                }
            }
            Op::ThrowConst(_) => return Err(self.type_error("Assignment to constant variable.")),
            Op::GetMethodElem => {
                let key = pop!();
                let object = pop!();
                let f = self.get_elem(&object, &key)?;
                push!(f);
                push!(object);
            }
            Op::GetPrivate => {
                let key = pop!();
                let object = pop!();
                let (Value::Sym(key), Some(slot)) = (&key, self.private(&object, &key)) else { return Err(self.no_private(&key)) };
                let _ = key;
                push!(self.read(slot.value, &object)?);
            }
            Op::SetPrivate => {
                let value = pop!();
                let key = pop!();
                let object = pop!();
                let Some(slot) = self.private(&object, &key) else { return Err(self.no_private(&key)) };
                match slot.value {
                    Value::Accessor(pair) if !pair.1.is_undefined() => drop(self.call(&pair.1, &object, std::slice::from_ref(&value))?),
                    Value::Accessor(_) => return Err(self.type_error("This private member has no setter")),
                    _ if slot.flags & WRITABLE == 0 => return Err(self.type_error("Private methods can't be assigned to")),
                    _ => {
                        if let (Value::Obj(o), Value::Sym(key)) = (&object, &key) {
                            self.put(*o, *key, value.clone(), slot.flags);
                        }
                    }
                }
                push!(value);
            }
            Op::DefinePrivate(part) => {
                let value = pop!();
                let key = pop!();
                let (Value::Obj(o), Value::Sym(k)) = (top!().clone(), &key) else { return Err(self.type_error("Private members need an object")) };
                let old = self.private(&Value::Obj(o), &key);
                if let (Part::Method | Part::Get | Part::Set, Value::Obj(f)) = (part, &value) {
                    let home = self.home();
                    if let Kind::Func(c) = &mut self.obj_mut(*f).kind {
                        c.home = home;
                    }
                }
                let (value, flags) = match (part, old.map(|s| s.value)) {
                    (Part::Get, Some(Value::Accessor(pair))) => (Value::Accessor(Rc::new((value, pair.1.clone()))), 0),
                    (Part::Set, Some(Value::Accessor(pair))) => (Value::Accessor(Rc::new((pair.0.clone(), value))), 0),
                    (Part::Get, None) => (Value::Accessor(Rc::new((value, Value::Undefined))), 0),
                    (Part::Set, None) => (Value::Accessor(Rc::new((Value::Undefined, value))), 0),
                    (Part::Method, None) => (value, 0),
                    (Part::Value, None) => (value, WRITABLE),
                    _ => return Err(self.type_error("Cannot initialize the same private members twice on the same object")),
                };
                self.obj_mut(o).props.put(*k, value, flags);
            }
            Op::HasPrivate => {
                let object = pop!();
                let key = pop!();
                if !matches!(object, Value::Obj(_)) {
                    return Err(self.type_error("Cannot use 'in' operator to search for a private member in this value"));
                }
                push!(Value::Bool(self.private(&object, &key).is_some()));
            }
            Op::PrivateName(key) => {
                let text = self.names.text(key);
                push!(Value::Sym(self.names.symbol(Some(text), true)));
            }
            Op::KeyValue(key) => push!(self.key_value(key)),
            Op::SuperGet => {
                let key = pop!();
                let this = pop!();
                let key = self.to_key(&key)?;
                let start = match self.home() {
                    Some(home) => self.proto(home)?,
                    None => None,
                };
                push!(match start {
                    Some(start) => self.get_from(start, &this, key)?,
                    None => Value::Undefined,
                });
            }
            Op::SuperSet => {
                let value = pop!();
                let key = pop!();
                let this = pop!();
                let key = self.to_key(&key)?;
                let start = match self.home() {
                    Some(home) => self.proto(home)?,
                    None => None,
                };
                match start {
                    Some(start) => drop(self.set_on(start, key, value.clone(), &this)?),
                    None => drop(self.set(&this, key, value.clone())?),
                }
                push!(value);
            }
            Op::Delete => {
                let key = pop!();
                let object = pop!();
                let key = self.to_key(&key)?;
                let o = self.to_object(&object)?;
                let gone = self.delete(o, key)?;
                if !gone && code.strict {
                    let name = self.names.text(key);
                    return Err(self.type_error(format!("Cannot delete property '{name}'")));
                }
                push!(Value::Bool(gone));
            }
            Op::DeleteGlobal(key) => {
                let global = self.global;
                push!(Value::Bool(self.lexicals.get(key).is_none() && self.delete(global, key)?));
            }
            Op::Minus => {
                let v = pop!();
                push!(match self.to_numeric(&v)? {
                    Value::Big(b) => Value::Big(Rc::new(b.negate())),
                    v => Value::Num(-self.to_number(&v)?),
                });
            }
            Op::ToNumber => {
                let v = pop!();
                push!(Value::Num(self.to_number(&v)?));
            }
            Op::ToNumeric => {
                if !matches!(top!(), Value::Num(_)) {
                    let v = pop!();
                    push!(self.to_numeric(&v)?);
                }
            }
            Op::BitNot => {
                let v = pop!();
                push!(match self.to_numeric(&v)? {
                    Value::Big(b) => Value::Big(Rc::new(b.bitwise(&crate::big::Big::from_i64(-1), |a, b| a ^ b))),
                    v => Value::Num(!crate::number::to_int32(self.to_number(&v)?) as f64),
                });
            }
            Op::TypeOf => {
                let v = pop!();
                let name = self.type_of(&v);
                push!(self.names.text(name).into());
            }
            Op::Inc | Op::Dec => {
                let by = if op == Op::Inc { 1.0 } else { -1.0 };
                match top!() {
                    Value::Num(v) => *v += by,
                    other => {
                        let v = other.clone();
                        let one = Value::Big(Rc::new(crate::big::Big::from_i64(by as i64)));
                        let v = self.binary(Binary::Add, &v, &one)?;
                        *top!() = v;
                    }
                }
            }
            Op::Concat(count) => {
                let start = self.stack.len() - count as usize;
                let mut out = JsStr::from("");
                for i in start..self.stack.len() {
                    let v = self.stack[i].clone();
                    let s = self.to_str(&v)?;
                    out = self.join(&out, &s)?;
                }
                self.stack.truncate(start);
                push!(out.into());
            }
            Op::Object => push!(self.object().into()),
            Op::Array => push!(self.array(Vec::new()).into()),
            Op::Push | Op::PushHole => {
                let v = if op == Op::Push { pop!() } else { Value::Empty };
                self.heap.bytes += 16;
                if let Value::Obj(o) = *top!() {
                    if let Kind::Array(list) = &mut self.obj_mut(o).kind {
                        list.push(v);
                    }
                }
            }
            Op::PushAll => {
                let v = pop!();
                let more = self.iterate_all(&v)?;
                self.heap.bytes += more.len() * 16;
                if let Value::Obj(o) = *top!() {
                    if let Kind::Array(list) = &mut self.obj_mut(o).kind {
                        list.extend(more);
                    }
                }
            }
            Op::Define(key) => {
                let value = pop!();
                if let Value::Obj(o) = *top!() {
                    if matches!(self.obj(o).kind, Kind::Plain) && self.obj(o).extensible {
                        self.put(o, key, value, ALL);
                    } else {
                        self.create(o, key, value)?;
                    }
                }
            }
            Op::DefineElem => {
                let value = pop!();
                let key = pop!();
                let key = self.to_key(&key)?;
                if let Value::Obj(o) = *top!() {
                    self.create(o, key, value)?;
                }
            }
            Op::DefineMethod(part, listed) => {
                let value = pop!();
                let key = pop!();
                let key = self.to_key(&key)?;
                let (Value::Obj(o), Value::Obj(f)) = (top!().clone(), &value) else { return Ok(Flow::On(pc)) };
                if let Kind::Func(c) = &mut self.obj_mut(*f).kind {
                    c.home = Some(o);
                    c.name = key;
                }
                if part != Part::Method {
                    let prefix = if part == Part::Get { "get " } else { "set " };
                    let name = format!("{prefix}{}", self.names.text(key));
                    self.finish_function(*f);
                    self.put(*f, n::name, name.into(), CHANGEABLE);
                }
                let mut wanted = Wanted { listed: Some(listed), changeable: Some(true), ..Wanted::default() };
                match part {
                    Part::Get => wanted.get = Some(value),
                    Part::Set => wanted.set = Some(value),
                    _ => (wanted.value, wanted.writable) = (Some(value), Some(true)),
                }
                self.define(o, key, wanted)?;
            }
            Op::SetProto => {
                let proto = pop!();
                if let Value::Obj(o) = *top!() {
                    if matches!(proto, Value::Obj(_) | Value::Null) {
                        self.obj_mut(o).proto = proto.as_obj();
                    }
                }
            }
            Op::CopyAll => {
                let source = pop!();
                if let Value::Obj(o) = *top!() {
                    self.copy_all(o, &source, &[])?;
                }
            }
            Op::Rest(count) => {
                let start = self.stack.len() - count as usize;
                let mut skip = Vec::new();
                for i in start..self.stack.len() {
                    let v = self.stack[i].clone();
                    skip.push(self.to_key(&v)?);
                }
                self.stack.truncate(start);
                let source = top!().clone();
                let o = self.object();
                self.copy_all(o, &source, &skip)?;
                push!(o.into());
            }
            Op::ToKey => {
                let v = pop!();
                let key = self.to_key(&v)?;
                push!(self.key_value(key));
            }
            Op::RequireObject => {
                if top!().is_nothing() {
                    let what = top!().clone();
                    let what = self.show(&what);
                    return Err(self.type_error(format!("Cannot destructure '{what}' as it is {what}.")));
                }
            }
            Op::Closure(i) => {
                let func = &code.functions[i as usize];
                let captures = func.captures.get().map_or(&[][..], |c| c.as_slice());
                let cells = captures.iter().map(|(_, c)| match c.from {
                    From::Cell(s) => match self.stack[base + s as usize] {
                        Value::Cell(c) => c,
                        _ => unreachable!("shared variables have a cell"),
                    },
                    From::Up(i) => self.up(i) as u32,
                });
                let cells = if captures.is_empty() { self.no_cells.clone() } else { cells.collect() };
                let o = self.closure(func, cells);
                if func.kind == FuncKind::Arrow {
                    let home = self.home();
                    if let Kind::Func(c) = &mut self.obj_mut(o).kind {
                        c.home = home;
                    }
                }
                push!(o.into());
            }
            Op::Named(name) => {
                if let Value::Obj(o) = *top!() {
                    if let Kind::Func(c) = &mut self.obj_mut(o).kind {
                        c.name = name;
                    }
                }
            }
            Op::NamedByKey => {
                let len = self.stack.len();
                let key = self.stack[len - 2].clone();
                let name = self.to_key(&key)?;
                if let Value::Obj(o) = *top!() {
                    // Classes have their properties by now, and maybe a name of their own choice.
                    let class = !self.is_unfinished(o);
                    if let Kind::Func(c) = &mut self.obj_mut(o).kind {
                        c.name = name;
                    }
                    if class && matches!(self.own(o, n::name)?, Some(Slot { value: Value::Str(s), .. }) if s.is_empty()) {
                        let text = if name.is_symbol() { format!("[{}]", self.names.text(name)).into() } else { self.names.text(name) };
                        self.put(o, n::name, text.into(), CHANGEABLE);
                    }
                }
            }
            Op::Class(has_parent) => {
                let constructor = pop!();
                let parent = if has_parent { pop!() } else { Value::Empty };
                let proto = self.class(&constructor, &parent)?;
                push!(constructor);
                push!(proto.into());
            }
            Op::SetFields => {
                let fields = pop!();
                let len = self.stack.len();
                if let (Value::Obj(f), Value::Obj(proto), Value::Obj(constructor)) = (fields, &self.stack[len - 1], &self.stack[len - 2]) {
                    let (proto, constructor) = (*proto, *constructor);
                    if let Kind::Func(c) = &mut self.obj_mut(f).kind {
                        c.home = Some(proto);
                    }
                    if let Kind::Func(c) = &mut self.obj_mut(constructor).kind {
                        c.fields = Some(f);
                    }
                }
            }
            Op::RunStatic => {
                let f = pop!();
                let class = top!().clone();
                if let (Value::Obj(f), Value::Obj(class)) = (&f, &class) {
                    let class = *class;
                    if let Kind::Func(c) = &mut self.obj_mut(*f).kind {
                        c.home = Some(class);
                    }
                }
                self.call(&f, &class, &[])?;
            }
            Op::InitFields => {
                let this = pop!();
                let constructor = pop!();
                let fields = match constructor.as_obj().map(|o| &self.obj(o).kind) {
                    Some(Kind::Func(c)) => c.fields,
                    _ => None,
                };
                if let Some(f) = fields {
                    self.call(&f.into(), &this, &[])?;
                }
            }
            Op::Regex(i) => {
                let Const::Regex(pattern, flags) = &code.constants[i as usize] else { unreachable!("it was made for this") };
                push!(crate::regex::create(self, pattern, flags, None)?);
            }
            Op::TemplateObject(i) => push!(self.template_object(&code, i).into()),
            Op::Arguments => {
                let list = self.frames.last().unwrap().arguments().to_vec();
                let len = list.len();
                let o = self.heap.alloc(Some(self.protos.object), Kind::Arguments(list));
                self.put(o, n::length, Value::Num(len as f64), HIDDEN);
                let values = self.obj(self.protos.array).props.get(n::sym_iterator).map(|(v, _)| v.clone());
                self.put(o, n::sym_iterator, values.unwrap_or(Value::Undefined), HIDDEN);
                if !code.strict {
                    let func = self.frames.last().unwrap().func;
                    self.put(o, n::callee, func.into(), HIDDEN);
                }
                push!(o.into());
            }
            Op::RestArguments(from) => {
                let list = self.frames.last().unwrap().arguments().get(from as usize..).map_or(Vec::new(), <[Value]>::to_vec);
                push!(self.array(list).into());
            }
            Op::CallAll | Op::NewAll => {
                let list = pop!();
                let args = self.list_from(&list)?;
                let count = args.len();
                if op == Op::NewAll {
                    let f = top!().clone();
                    push!(Value::Undefined);
                    self.stack.extend(args);
                    entered!(self.enter_new(count, f))
                } else {
                    self.stack.extend(args);
                    entered!(self.enter(count))
                }
            }
            Op::New(count) => {
                let at = self.stack.len() - count as usize;
                let f = self.stack[at - 1].clone();
                self.stack.insert(at, Value::Undefined);
                entered!(self.enter_new(count as usize, f))
            }
            Op::SuperCall => {
                let list = pop!();
                let new_target = pop!();
                let f = pop!();
                let args = self.list_from(&list)?;
                let parent = match f {
                    Value::Obj(o) => self.proto(o)?,
                    _ => None,
                };
                if new_target.is_undefined() {
                    return Err(self.type_error("Class constructors cannot be invoked without 'new'"));
                }
                let count = args.len();
                push!(parent.into());
                push!(Value::Undefined);
                self.stack.extend(args);
                entered!(self.enter_new(count, new_target))
            }
            Op::PickThis => {
                let this = pop!();
                let value = pop!();
                match (&value, &this) {
                    (Value::Obj(_), _) => push!(value),
                    (Value::Undefined, Value::Empty) => {
                        return Err(self.reference_error("Must call super constructor in derived class before accessing 'this' or returning from derived constructor"));
                    }
                    (Value::Undefined, _) => push!(this),
                    _ => return Err(self.type_error("Derived constructors may only return object or undefined")),
                }
            }
            Op::Throw => return Err(pop!()),
            Op::PushTry(t) => self.frames.last_mut().unwrap().rare().tries.push(t),
            Op::PopTry => drop(self.frames.last_mut().unwrap().rare().tries.pop()),
            Op::Iterate(s) | Op::IterateAsync(s) => {
                let v = pop!();
                let iter = if matches!(op, Op::IterateAsync(_)) { self.iterate_async(&v)? } else { self.iterate(&v)? };
                self.stack[base + s as usize] = iter;
            }
            Op::IterateKeys(s) => {
                let v = pop!();
                let iter = if v.is_nothing() {
                    Iter::Done
                } else {
                    let object = self.to_object(&v)?;
                    Iter::Keys { object, keys: self.keys_for_in(object)?, at: 0 }
                };
                self.stack[base + s as usize] = self.heap.alloc(None, Kind::Iter(Box::new(iter))).into();
            }
            Op::NextOrNothing(s) => {
                let iter = self.stack[base + s as usize].clone();
                push!(self.advance(&iter)?.unwrap_or(Value::Undefined));
            }
            Op::NextAll(s) => {
                let iter = self.stack[base + s as usize].clone();
                let mut list = Vec::new();
                while let Some(v) = self.advance(&iter)? {
                    list.push(v);
                }
                push!(self.array(list).into());
            }
            Op::CloseIterator(s) => {
                let iter = self.stack[base + s as usize].clone();
                if let Some(result) = self.close_iterator(&iter)? {
                    if !matches!(result, Value::Obj(_)) {
                        return Err(self.type_error("The result of an iterator's return is not an object"));
                    }
                }
            }
            Op::CloseQuietly(s) => {
                let iter = self.stack[base + s as usize].clone();
                let _ = self.close_iterator(&iter);
                if self.stopped.is_some() {
                    return Err(Value::Undefined);
                }
            }
            Op::AsyncNext(s) => {
                let iter = self.stack[base + s as usize].clone();
                let (iterator, next) = match iter.as_obj().map(|o| &self.obj(o).kind) {
                    Some(Kind::Iter(i)) => match &**i {
                        Iter::Generic { iterator, next } => (Value::Obj(*iterator), next.clone()),
                        _ => (Value::Undefined, Value::Undefined),
                    },
                    _ => (Value::Undefined, Value::Undefined),
                };
                push!(self.call(&next, &iterator, &[])?);
            }
            Op::Unpack(s, t) => {
                let result = pop!();
                let Value::Obj(o) = result else { return Err(self.type_error("The result of an iterator is not an object")) };
                let done = self.get_obj(o, n::done)?;
                if self.truthy(&done) {
                    if let Value::Obj(i) = self.stack[base + s as usize] {
                        self.obj_mut(i).kind = Kind::Iter(Box::new(Iter::Done));
                    }
                    pc = t as usize;
                } else {
                    push!(self.get_obj(o, n::value)?);
                }
            }
            Op::AsyncClose(s) => {
                let iter = self.stack[base + s as usize].clone();
                push!(self.close_iterator(&iter)?.unwrap_or(Value::Undefined));
            }
            Op::Await => {
                let v = pop!();
                let promise = self.promise_from(&v)?;
                if self.frames.last().unwrap().coroutine().is_none() {
                    return Err(self.type_error("Nothing here can wait"));
                }
                let co = self.suspend();
                let c = self.coroutine(co);
                let result = match c.kind {
                    CoroutineKind::Async if !c.started => c.promise.unwrap().into(),
                    _ => Value::Undefined,
                };
                self.coroutine(co).started = true;
                self.react(promise, Reaction::Resume(co));
                if self.frames.len() == depth {
                    return Ok(Flow::Done(result));
                }
                push!(result);
                return Ok(Flow::Frame);
            }
            Op::Yield => {
                let v = pop!();
                let co = self.suspend();
                let result = self.hand_out(co, v, false);
                if self.frames.len() == depth {
                    return Ok(Flow::Done(result));
                }
                push!(result);
                return Ok(Flow::Frame);
            }
            Op::Resume(t) => pc = t as usize,
            Op::YieldAll => {
                let sent = pop!();
                let iter = top!().clone();
                let mode = std::mem::replace(&mut self.frames.last_mut().unwrap().mode, Mode::Next);
                match self.pass_on(&iter, mode, sent)? {
                    (true, value) => {
                        *top!() = value;
                        if mode != Mode::Return {
                            if let Op::Resume(t) = code.ops[pc] {
                                pc = t as usize;
                            }
                        } else {
                            pc += 1;
                        }
                    }
                    (false, result) => {
                        self.pc -= 1;
                        self.suspend();
                        if self.frames.len() == depth {
                            return Ok(Flow::Done(result));
                        }
                        push!(result);
                        return Ok(Flow::Frame);
                    }
                }
            }
            Op::Import => {
                let v = pop!();
                push!(self.import(&v)?);
            }
            Op::ImportMeta => {
                let func = self.frames.last().unwrap().func;
                let Kind::Func(c) = &self.obj(func).kind else { unreachable!("only functions with code run") };
                let url = c.func.source.url.clone();
                push!(self.import_meta(&url));
            }
            Op::WithHas(s, key) => {
                let v = self.stack[base + s as usize].clone();
                let o = self.to_object(&v)?;
                push!(Value::Bool(self.has(o, key)?));
            }
            _ => unreachable!("the others are done in the loop"),
        }
        Ok(Flow::On(pc))
    }

    fn up(&self, i: u32) -> usize {
        match &self.heap.objects[self.frames.last().unwrap().func.0 as usize].kind {
            Kind::Func(c) => c.cells[i as usize] as usize,
            _ => unreachable!("only functions with code run"),
        }
    }

    fn declared_twice(&mut self, key: Key) -> Value {
        let name = self.names.text(key);
        self.error(self.protos.syntax_error, &format!("Identifier '{name}' has already been declared"))
    }

    fn home(&self) -> Option<Obj> {
        match &self.obj(self.frames.last()?.func).kind {
            Kind::Func(c) => c.home,
            _ => None,
        }
    }

    fn private(&self, object: &Value, key: &Value) -> Option<Slot> {
        let (Value::Obj(o), Value::Sym(key)) = (object, key) else { return None };
        self.obj(*o).props.get(*key).map(|(v, flags)| Slot { value: v.clone(), flags })
    }

    fn no_private(&mut self, key: &Value) -> Value {
        let name = if let Value::Sym(k) = key { self.names.text(*k).to_string() } else { String::new() };
        self.type_error(format!("Cannot access private member {name} of an object whose class did not declare it"))
    }

    #[inline(never)]
    fn get_elem(&mut self, object: &Value, key: &Value) -> Res {
        if let (Value::Obj(o), Value::Num(i)) = (object, key) {
            let at = *i as usize;
            if at as f64 == *i {
                match &self.heap.objects[o.0 as usize].kind {
                    Kind::Array(list) | Kind::Arguments(list) => {
                        if let Some(v) = list.get(at).filter(|v| !v.is_empty()) {
                            return Ok(v.clone());
                        }
                    }
                    Kind::Typed(t) if t.element != Element::Raw => {
                        let t = *t;
                        return Ok(crate::binary::read(self, &t, at).unwrap_or(Value::Undefined));
                    }
                    _ => {}
                }
            }
        }
        if object.is_nothing() {
            let (what, name) = (self.show(object), self.show(key));
            return Err(self.type_error(format!("Cannot read properties of {what} (reading '{name}')")));
        }
        let key = self.to_key(key)?;
        self.get(object, key)
    }

    #[inline(never)]
    fn set_elem(&mut self, object: &Value, key: &Value, value: Value, strict: bool) -> Res<()> {
        if let (Value::Obj(o), Value::Num(i)) = (object, key) {
            let at = *i as usize;
            let object = &mut self.heap.objects[o.0 as usize];
            if at as f64 == *i && object.extensible && object.lock == 0 {
                if let Kind::Array(list) = &mut object.kind {
                    if at < list.len() {
                        list[at] = value;
                        return Ok(());
                    }
                    if at == list.len() {
                        list.push(value);
                        self.heap.bytes += 16;
                        return Ok(());
                    }
                }
            }
        }
        if object.is_nothing() {
            let (what, name) = (self.show(object), self.show(key));
            return Err(self.type_error(format!("Cannot set properties of {what} (setting '{name}')")));
        }
        let key = self.to_key(key)?;
        if !self.set(object, key, value)? && strict {
            let name = self.names.text(key);
            return Err(self.type_error(format!("Cannot assign to read only property '{name}' of object")));
        }
        Ok(())
    }

    /// A new property as assigning would make it, whatever is inherited.
    pub fn create(&mut self, o: Obj, key: Key, value: Value) -> Res<()> {
        let wanted = Wanted { value: Some(value), writable: Some(true), listed: Some(true), changeable: Some(true), ..Wanted::default() };
        if self.define(o, key, wanted)? {
            return Ok(());
        }
        let name = self.names.text(key);
        Err(self.type_error(format!("Cannot define property {name}, object is not extensible")))
    }

    pub(crate) fn copy_all(&mut self, to: Obj, source: &Value, skip: &[Key]) -> Res<()> {
        if source.is_nothing() {
            return Ok(());
        }
        let from = self.to_object(source)?;
        for key in self.own_keys(from)? {
            if !skip.contains(&key) && self.is_listed(from, key)? {
                let v = self.get_obj(from, key)?;
                self.create(to, key, v)?;
            }
        }
        Ok(())
    }

    fn class(&mut self, constructor: &Value, parent: &Value) -> Res<Obj> {
        let Value::Obj(f) = *constructor else { unreachable!("it was just made") };
        let (base, own_base) = match parent {
            Value::Empty => (Some(self.protos.object), Some(self.protos.function)),
            Value::Null => (None, Some(self.protos.function)),
            Value::Obj(p) if self.is_constructor(parent) => match self.get_obj(*p, n::prototype)? {
                Value::Obj(base) => (Some(base), Some(*p)),
                Value::Null => (None, Some(*p)),
                _ => return Err(self.type_error("Class extends value does not have valid prototype property")),
            },
            other => {
                let what = self.show(other);
                return Err(self.type_error(format!("Class extends value {what} is not a constructor or null")));
            }
        };
        let proto = self.heap.alloc(base, Kind::Plain);
        self.obj_mut(f).proto = own_base;
        self.finish_function(f);
        self.put(f, n::prototype, proto.into(), 0);
        self.put(proto, n::constructor, f.into(), HIDDEN);
        if let Kind::Func(c) = &mut self.obj_mut(f).kind {
            c.home = Some(proto);
        }
        Ok(proto)
    }

    fn template_object(&mut self, code: &Rc<Code>, i: u32) -> Obj {
        let place = (Rc::as_ptr(code) as usize, i);
        if let Some((_, o)) = self.templates.get(&place) {
            return *o;
        }
        let Const::Template(parts) = &code.constants[i as usize] else { unreachable!("it was made for this") };
        let cooked = parts.iter().map(|(c, _)| c.clone().map_or(Value::Undefined, Value::Str)).collect();
        let raw = parts.iter().map(|(_, r)| Value::Str(r.clone())).collect();
        let (o, raw) = (self.array(cooked), self.array(raw));
        self.put(o, n::raw, raw.into(), 0);
        for o in [o, raw] {
            (self.obj_mut(o).extensible, self.obj_mut(o).lock) = (false, 2);
        }
        self.templates.insert(place, (code.clone(), o));
        o
    }

    // Going through things

    /// Whether going through an array needs nobody else.
    fn is_plain_array(&self, o: Obj) -> bool {
        matches!(self.obj(o).kind, Kind::Array(_)) && self.obj(o).proto == Some(self.protos.array) && self.obj(o).props.get(n::sym_iterator).is_none()
    }

    pub fn iterate(&mut self, v: &Value) -> Res {
        let iter = match v {
            Value::Obj(o) if self.is_plain_array(*o) => Iter::Array { array: *o, at: 0 },
            Value::Str(s) => Iter::Text { text: s.clone(), at: 0 },
            _ => {
                let f = if v.is_nothing() { Value::Undefined } else { self.get(v, n::sym_iterator)? };
                if !self.is_callable(&f) {
                    let what = self.show(v);
                    return Err(self.type_error(format!("{what} is not iterable")));
                }
                return self.iterate_with(&f, v);
            }
        };
        Ok(self.heap.alloc(None, Kind::Iter(Box::new(iter))).into())
    }

    fn iterate_with(&mut self, f: &Value, v: &Value) -> Res {
        let Value::Obj(iterator) = self.call(f, v, &[])? else { return Err(self.type_error("Result of the Symbol.iterator method is not an object")) };
        // The iterators of the language itself are asked directly.
        if let Kind::Iter(_) = self.obj(iterator).kind {
            return Ok(iterator.into());
        }
        let next = self.get_obj(iterator, n::next)?;
        Ok(self.heap.alloc(None, Kind::Iter(Box::new(Iter::Generic { iterator, next }))).into())
    }

    fn iterate_async(&mut self, v: &Value) -> Res {
        let f = self.get(v, n::sym_async_iterator)?;
        let iter = if f.is_nothing() {
            // An ordinary one, whose values are waited for.
            let inner = self.iterate(v)?;
            let iterator = self.heap.alloc(Some(self.protos.async_iterator), Kind::Boxed(inner));
            let next = self.native(n::next, 0, crate::promise::next_of_sync);
            let close = self.native(n::return_, 0, crate::promise::close_sync);
            self.put(iterator, n::return_, close.into(), HIDDEN);
            Iter::Generic { iterator, next: next.into() }
        } else {
            return self.iterate_with(&f, v);
        };
        Ok(self.heap.alloc(None, Kind::Iter(Box::new(iter))).into())
    }

    fn iter(&mut self, iter: &Value) -> &mut Iter {
        match iter.as_obj().map(|o| &mut self.heap.objects[o.0 as usize].kind) {
            Some(Kind::Iter(i)) => i,
            _ => unreachable!("loops keep their state in an iterator"),
        }
    }

    /// The next value of something that `iterate` gave.
    #[inline(never)]
    pub fn advance(&mut self, iter: &Value) -> Res<Option<Value>> {
        match self.iter(iter) {
            Iter::Done => Ok(None),
            Iter::Array { array, at } => {
                let (array, i) = (*array, *at);
                *at += 1;
                let found = match &self.obj(array).kind {
                    Kind::Array(list) => list.get(i).cloned(),
                    // Something like one.
                    _ => {
                        let length = self.get_obj(array, n::length)?;
                        match Key::index(i as u32) {
                            Some(key) if i < self.to_length(&length)? => Some(self.get_obj(array, key)?),
                            _ => None,
                        }
                    }
                };
                if found.is_none() {
                    *self.iter(iter) = Iter::Done;
                }
                Ok(found.map(Value::or_undefined))
            }
            Iter::Text { text, at } => {
                let units = text.units();
                let Some(&first) = units.get(*at) else { return Ok(None) };
                let pair = (0xd800..0xdc00).contains(&first) && units.get(*at + 1).is_some_and(|u| (0xdc00..0xe000).contains(u));
                let part = units[*at..*at + 1 + pair as usize].to_vec();
                *at += part.len();
                Ok(Some(JsStr::new(part).into()))
            }
            Iter::Table { table, at, what } => {
                let (table, number, what) = (*table, *at, *what);
                let (Kind::Map(t) | Kind::Set(t)) = &self.obj(table).kind else { return Ok(None) };
                let found = t.from(number).map(|(next, k, v)| (next, k.clone(), v.clone()));
                let Some((next, k, v)) = found else {
                    *self.iter(iter) = Iter::Done;
                    return Ok(None);
                };
                if let Iter::Table { at, .. } = self.iter(iter) {
                    *at = next;
                }
                Ok(Some(match what {
                    What::Keys => k,
                    What::Values => v,
                    What::Both => self.array(vec![k, v]).into(),
                }))
            }
            Iter::Keys { object, .. } => {
                let object = *object;
                loop {
                    let Iter::Keys { keys, at, .. } = self.iter(iter) else { return Ok(None) };
                    let Some(&key) = keys.get(*at) else { return Ok(None) };
                    *at += 1;
                    // It may have gone in the meantime.
                    if self.has(object, key)? {
                        return Ok(Some(self.names.text(key).into()));
                    }
                }
            }
            Iter::Generic { iterator, next } => {
                let (iterator, next) = (*iterator, next.clone());
                // Unless all goes well, there is nothing to close any more.
                let result = self.call(&next, &iterator.into(), &[]).and_then(|r| match r {
                    Value::Obj(o) => {
                        let done = self.get_obj(o, n::done)?;
                        if self.truthy(&done) { Ok(None) } else { self.get_obj(o, n::value).map(Some) }
                    }
                    other => {
                        let what = self.show(&other);
                        Err(self.type_error(format!("Iterator result {what} is not an object")))
                    }
                });
                if !matches!(result, Ok(Some(_))) {
                    *self.iter(iter) = Iter::Done;
                }
                result
            }
        }
    }

    /// Tells an iterator that nobody wants more of it. Gives what it answers.
    pub fn close_iterator(&mut self, iter: &Value) -> Res<Option<Value>> {
        let Iter::Generic { iterator, .. } = self.iter(iter) else { return Ok(None) };
        let iterator = *iterator;
        *self.iter(iter) = Iter::Done;
        let f = self.get_obj(iterator, n::return_)?;
        if f.is_nothing() { Ok(None) } else { self.call(&f, &iterator.into(), &[]).map(Some) }
    }

    pub fn iterate_all(&mut self, v: &Value) -> Res<Vec<Value>> {
        if let Value::Obj(o) = v {
            if self.is_plain_array(*o) {
                if let Kind::Array(list) = &self.obj(*o).kind {
                    return Ok(list.iter().map(|v| v.clone().or_undefined()).collect());
                }
            }
        }
        let iter = self.iterate(v)?;
        let place = self.hold(iter.clone());
        let mut out = Vec::new();
        let result = loop {
            match self.advance(&iter) {
                Ok(Some(v)) => {
                    // The list is not seen by the collector.
                    if let Value::Obj(o) = v {
                        self.heap.kept.push(o);
                    }
                    out.push(v);
                    if let Err(e) = self.check_room(out.len() * 16) {
                        break Err(e);
                    }
                }
                Ok(None) => break Ok(out),
                Err(e) => break Err(e),
            }
        };
        self.release(place);
        result
    }

    /// All elements of something like an array.
    pub fn list_from(&mut self, v: &Value) -> Res<Vec<Value>> {
        let Value::Obj(o) = v else {
            return if v.is_nothing() { Ok(Vec::new()) } else { Err(self.type_error("CreateListFromArrayLike called on non-object")) };
        };
        if let Kind::Array(list) | Kind::Arguments(list) = &self.obj(*o).kind {
            return Ok(list.iter().map(|v| v.clone().or_undefined()).collect());
        }
        let length = self.get_obj(*o, n::length)?;
        let length = self.to_length(&length)?;
        if length > 1 << 20 {
            return Err(self.range_error("Too many arguments"));
        }
        (0..length as u32).map(|i| self.get_obj(*o, Key::index(i).unwrap())).collect()
    }

    fn keys_for_in(&mut self, o: Obj) -> Res<Vec<Key>> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut at = Some(o);
        while let Some(o) = at {
            for key in self.own_keys(o)? {
                if !key.is_symbol() && seen.insert(key) && self.is_listed(o, key)? {
                    out.push(key);
                }
            }
            at = self.proto(o)?;
        }
        Ok(out)
    }

    /// One step of `yield*`: whether the inner one is done, and its value, or else its result.
    fn pass_on(&mut self, iter: &Value, mode: Mode, sent: Value) -> Res<(bool, Value)> {
        let Iter::Generic { iterator, next } = self.iter(iter) else {
            if mode != Mode::Next {
                *self.iter(iter) = Iter::Done;
                return if mode == Mode::Return { Ok((true, sent)) } else { Err(sent) };
            }
            return match self.advance(iter)? {
                Some(v) => Ok((false, self.iter_result(v, false))),
                None => Ok((true, Value::Undefined)),
            };
        };
        let (iterator, next) = (Value::Obj(*iterator), next.clone());
        let f = match mode {
            Mode::Next => next,
            Mode::Throw => self.get(&iterator, n::throw_)?,
            Mode::Return => self.get(&iterator, n::return_)?,
        };
        if f.is_nothing() {
            if mode == Mode::Return {
                return Ok((true, sent));
            }
            let _ = self.close_iterator(iter);
            return Err(self.type_error("The iterator does not provide a 'throw' method"));
        }
        let result = self.call(&f, &iterator, &[sent])?;
        let Value::Obj(o) = result else { return Err(self.type_error("Iterator result is not an object")) };
        let done = self.get_obj(o, n::done)?;
        if self.truthy(&done) { Ok((true, self.get_obj(o, n::value)?)) } else { Ok((false, result)) }
    }
}

/// Two numbers and what is between them.
/// They are apart so that results can stay in registers.
#[inline(always)]
fn calculate(op: Binary, x: f64, y: f64) -> f64 {
    use crate::number::{to_int32, to_uint32};
    match op {
        Binary::Add => x + y,
        Binary::Sub => x - y,
        Binary::Mul => x * y,
        Binary::Div => x / y,
        Binary::Rem => {
            // Whole numbers are common, and the general way is slow.
            let (a, b) = (x as i32, y as i32);
            if a as f64 == x && b as f64 == y && a > 0 && b > 0 { (a % b) as f64 } else { x % y }
        }
        Binary::Pow => crate::convert::power(x, y),
        Binary::And => (to_int32(x) & to_int32(y)) as f64,
        Binary::Or => (to_int32(x) | to_int32(y)) as f64,
        Binary::Xor => (to_int32(x) ^ to_int32(y)) as f64,
        Binary::Shl => to_int32(x).wrapping_shl(to_uint32(y) & 31) as f64,
        Binary::Shr => (to_int32(x) >> (to_uint32(y) & 31)) as f64,
        Binary::UShr => (to_uint32(x) >> (to_uint32(y) & 31)) as f64,
        _ => unreachable!("not a calculation"),
    }
}

#[inline(always)]
fn compare(op: Binary, x: f64, y: f64) -> bool {
    match op {
        Binary::Lt => x < y,
        Binary::Gt => x > y,
        Binary::Le => x <= y,
        Binary::Ge => x >= y,
        Binary::Eq | Binary::StrictEq => x == y,
        _ => x != y,
    }
}
