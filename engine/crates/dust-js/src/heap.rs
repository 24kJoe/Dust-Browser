//! Values, objects, and finding out which of them are still needed.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use crate::ast::Func;
use crate::big::Big;
use crate::names::{Key, QuickMap, n};
use crate::string::JsStr;
use crate::vm::{Args, Frame, Res, Vm};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Obj(pub(crate) u32);

#[derive(Clone, Debug)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(JsStr),
    Sym(Key),
    Big(Rc<Big>),
    Obj(Obj),
    /// A variable or an element without a value. Never seen from outside.
    #[doc(hidden)]
    Empty,
    #[doc(hidden)]
    Cell(u32),
    #[doc(hidden)]
    Accessor(Rc<(Value, Value)>),
}

impl Value {
    /// Whether it stands for itself, and not for a call or a variable.
    pub(crate) fn is_plain(&self) -> bool {
        !matches!(self, Self::Accessor(_) | Self::Cell(_))
    }

    pub fn is_nothing(&self) -> bool {
        matches!(self, Value::Undefined | Value::Null)
    }

    pub fn is_undefined(&self) -> bool {
        matches!(self, Value::Undefined)
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Value::Empty)
    }

    pub fn as_obj(&self) -> Option<Obj> {
        if let Value::Obj(o) = self { Some(*o) } else { None }
    }

    pub fn or_undefined(self) -> Value {
        if self.is_empty() { Value::Undefined } else { self }
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Num(v)
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Str(v.into())
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Str(v.into())
    }
}

impl From<JsStr> for Value {
    fn from(v: JsStr) -> Self {
        Value::Str(v)
    }
}

impl From<Obj> for Value {
    fn from(v: Obj) -> Self {
        Value::Obj(v)
    }
}

impl From<Option<Obj>> for Value {
    fn from(v: Option<Obj>) -> Self {
        v.map_or(Value::Null, Value::Obj)
    }
}

pub const WRITABLE: u8 = 1;
pub const LISTED: u8 = 2;
pub const CHANGEABLE: u8 = 4;
/// What assigning makes.
pub const ALL: u8 = 7;
/// What methods that come with the language are.
pub const HIDDEN: u8 = WRITABLE | CHANGEABLE;

#[derive(Clone, Debug)]
pub struct Slot {
    pub value: Value,
    pub flags: u8,
}

struct Entry {
    key: Key,
    flags: u8,
    value: Value,
}

/// The properties of an object in the order they came.
#[derive(Default)]
pub struct Props {
    entries: Vec<Entry>,
    /// Only when there are many.
    index: Option<Box<QuickMap<Key, u32>>>,
    gone: u32,
    /// A bit for each key that was ever here, which keys can share. Mostly tells at once that
    /// something is not here.
    seen: u64,
}

const FEW: usize = 8;

impl Props {
    fn bit(key: Key) -> u64 {
        1 << (key.0.wrapping_mul(0x9E37_79B1) >> 26)
    }

    fn find(&self, key: Key) -> Option<usize> {
        if self.seen & Self::bit(key) == 0 {
            return None;
        }
        match &self.index {
            Some(index) => index.get(&key).map(|&i| i as usize),
            None => self.entries.iter().position(|e| e.key == key),
        }
    }

    pub fn get(&self, key: Key) -> Option<(&Value, u8)> {
        self.find(key).map(|i| (&self.entries[i].value, self.entries[i].flags))
    }

    /// The same, with the place where it was the last time at this step of the code.
    pub(crate) fn get_at(&self, key: Key, hint: &Cell<u32>) -> Option<&Value> {
        if self.seen & Self::bit(key) == 0 {
            return None;
        }
        if let Some(e) = self.entries.get(hint.get() as usize).filter(|e| e.key == key) {
            return Some(&e.value);
        }
        let i = self.find(key)?;
        hint.set(i as u32);
        Some(&self.entries[i].value)
    }

    pub(crate) fn set_at(&mut self, key: Key, hint: &Cell<u32>) -> Option<(&mut Value, u8)> {
        let mut i = hint.get() as usize;
        if self.entries.get(i).is_none_or(|e| e.key != key) {
            i = self.find(key)?;
            hint.set(i as u32);
        }
        let e = &mut self.entries[i];
        Some((&mut e.value, e.flags))
    }

    pub fn get_mut(&mut self, key: Key) -> Option<(&mut Value, &mut u8)> {
        self.find(key).map(|i| {
            let e = &mut self.entries[i];
            (&mut e.value, &mut e.flags)
        })
    }

    pub fn put(&mut self, key: Key, value: Value, flags: u8) {
        if let Some(i) = self.find(key) {
            let e = &mut self.entries[i];
            (e.value, e.flags) = (value, flags);
            return;
        }
        self.add(key, value, flags);
    }

    /// Puts something there that surely is not there yet.
    pub(crate) fn add(&mut self, key: Key, value: Value, flags: u8) {
        self.seen |= Self::bit(key);
        let at = self.entries.len();
        self.entries.push(Entry { key, flags, value });
        if let Some(index) = &mut self.index {
            index.insert(key, at as u32);
        } else if at >= FEW {
            self.rebuild();
        }
    }

    fn rebuild(&mut self) {
        self.entries.retain(|e| e.key != Key::NONE);
        self.gone = 0;
        self.index = (self.entries.len() > FEW).then(|| Box::new(self.entries.iter().enumerate().map(|(i, e)| (e.key, i as u32)).collect()));
    }

    pub fn remove(&mut self, key: Key) {
        let Some(i) = self.find(key) else { return };
        if self.index.is_none() {
            self.entries.remove(i);
            return;
        }
        // The others keep their places until it is worth moving them.
        self.entries[i] = Entry { key: Key::NONE, flags: 0, value: Value::Empty };
        self.index.as_mut().unwrap().remove(&key);
        self.gone += 1;
        if self.gone as usize * 2 > self.entries.len() {
            self.rebuild();
        }
    }

    /// Whole numbers first and in order, then texts, then symbols.
    pub fn keys(&self) -> Vec<Key> {
        let all = || self.entries.iter().map(|e| e.key).filter(|k| *k != Key::NONE);
        let mut out: Vec<Key> = all().filter(|k| k.as_index().is_some()).collect();
        out.sort_by_key(|k| k.as_index());
        out.extend(all().filter(|k| k.as_index().is_none() && !k.is_symbol()));
        out.extend(all().filter(|k| k.is_symbol()));
        out
    }

    pub fn len(&self) -> usize {
        self.entries.len() - self.gone as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn each_flags(&mut self, mut change: impl FnMut(&Value, &mut u8)) {
        self.entries.iter_mut().filter(|e| e.key != Key::NONE).for_each(|e| change(&e.value, &mut e.flags));
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().map(|e| &e.value)
    }
}

pub struct Object {
    pub proto: Option<Obj>,
    pub props: Props,
    pub kind: Kind,
    pub extensible: bool,
    /// The elements of an array can be: 1 not deleted, 2 not changed either.
    pub lock: u8,
}

pub type NativeFn = fn(&mut Vm, &Args) -> Res;

#[derive(Clone)]
pub struct Native {
    pub run: NativeFn,
    pub can_construct: bool,
    /// What the function keeps for itself.
    pub data: Value,
    pub special: Special,
}

/// Functions that only prepare a call of something else, which then needs no nesting.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Special {
    No,
    Call,
    Apply,
    /// `charCodeAt`, which some scripts call for every letter they have.
    CodeAt,
    /// `next`, `throw` and `return` of generators.
    Resume(Mode),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Next,
    Throw,
    Return,
}

pub struct Closure {
    pub func: Rc<Func>,
    pub cells: Rc<[u32]>,
    pub name: Key,
    /// `prototype`, `name` and `length` are only made when someone looks.
    pub fresh: bool,
    /// Where `super` begins to look.
    pub home: Option<Obj>,
    /// Sets up the fields of new objects, for constructors.
    pub fields: Option<Obj>,
}

/// An object of the program around the scripts, such as an element of a page.
#[derive(Clone, Copy)]
pub struct Host {
    pub class: u32,
    pub id: u32,
    /// Has properties that are worked out by the program.
    pub exotic: Option<&'static Exotic>,
}

/// How properties of a [`Host`] object are looked up that it has besides its own.
pub struct Exotic {
    pub get: fn(&mut Vm, Obj, Key) -> Res<Option<Value>>,
    /// False when it is a property like any other.
    pub set: fn(&mut Vm, Obj, Key, &Value) -> Res<bool>,
    pub delete: fn(&mut Vm, Obj, Key) -> Res<bool>,
    pub keys: fn(&mut Vm, Obj) -> Vec<Key>,
}

pub enum Kind {
    Plain,
    Array(Vec<Value>),
    Arguments(Vec<Value>),
    Func(Box<Closure>),
    Native(Box<Native>),
    Bound(Box<(Value, Value, Vec<Value>)>),
    Error,
    /// `Object("text")` and the like.
    Boxed(Value),
    Date(f64),
    Regex(Box<crate::regex::Regex>),
    Map(Box<Table>),
    Set(Box<Table>),
    Weak(Box<QuickMap<u32, Value>>),
    WeakRef(Option<Obj>),
    Promise(Box<Promise>),
    /// The target and the handler; none once it is revoked.
    Proxy(Option<(Obj, Obj)>),
    Coroutine(Box<Coroutine>),
    Iter(Box<Iter>),
    Buffer(Vec<u8>),
    Typed(Typed),
    Host(Host),
    Free,
}

/// A view on the bytes of a buffer.
#[derive(Clone, Copy)]
pub struct Typed {
    pub buffer: Obj,
    pub element: Element,
    pub offset: usize,
    pub length: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Element {
    I8,
    U8,
    Clamped,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
    BigI64,
    BigU64,
    /// `DataView`
    Raw,
}

impl Element {
    pub fn size(self) -> usize {
        match self {
            Element::I8 | Element::U8 | Element::Clamped | Element::Raw => 1,
            Element::I16 | Element::U16 => 2,
            Element::I32 | Element::U32 | Element::F32 => 4,
            Element::F64 | Element::BigI64 | Element::BigU64 => 8,
        }
    }
}

/// A key of a `Map`, so that values which count as the same are equal.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum TableKey {
    Undefined,
    Null,
    Bool(bool),
    Num(u64),
    Str(JsStr),
    Sym(Key),
    Big(String),
    Obj(u32),
}

impl TableKey {
    pub fn of(value: &Value) -> Self {
        match value {
            Value::Null => TableKey::Null,
            Value::Bool(b) => TableKey::Bool(*b),
            Value::Num(v) if v.is_nan() => TableKey::Num(f64::NAN.to_bits()),
            Value::Num(v) => TableKey::Num((v + 0.0).to_bits()),
            Value::Str(s) => TableKey::Str(s.clone()),
            Value::Sym(k) => TableKey::Sym(*k),
            Value::Big(b) => TableKey::Big(b.to_text(36)),
            Value::Obj(o) => TableKey::Obj(o.0),
            _ => TableKey::Undefined,
        }
    }
}

/// The entries of a `Map` or `Set`. Each has a number that only grows, by which those who go
/// through them remember where they are while entries come and go.
#[derive(Default)]
pub struct Table {
    entries: VecDeque<(u64, Value, Value)>,
    index: QuickMap<TableKey, u64>,
    next: u64,
}

impl Table {
    fn at(&self, number: u64) -> Option<usize> {
        self.entries.binary_search_by_key(&number, |e| e.0).ok()
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn has(&self, key: &Value) -> bool {
        self.index.contains_key(&TableKey::of(key))
    }

    pub fn get(&self, key: &Value) -> Option<&Value> {
        let at = self.at(*self.index.get(&TableKey::of(key))?)?;
        Some(&self.entries[at].2)
    }

    pub fn put(&mut self, key: Value, value: Value) {
        let known = TableKey::of(&key);
        if let Some(at) = self.index.get(&known).and_then(|&n| self.at(n)) {
            self.entries[at].2 = value;
            return;
        }
        self.index.insert(known, self.next);
        let key = if let Value::Num(v) = key { Value::Num(v + 0.0) } else { key };
        self.entries.push_back((self.next, key, value));
        self.next += 1;
    }

    pub fn remove(&mut self, key: &Value) -> bool {
        let Some(at) = self.index.remove(&TableKey::of(key)).and_then(|n| self.at(n)) else { return false };
        self.entries[at].1 = Value::Empty;
        self.entries[at].2 = Value::Undefined;
        while self.entries.front().is_some_and(|e| e.1.is_empty()) {
            self.entries.pop_front();
        }
        if self.entries.len() > 32 && self.entries.len() > self.index.len() * 2 {
            self.entries.retain(|e| !e.1.is_empty());
        }
        true
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
    }

    /// The first entry from a number on, and the number to go on with.
    pub fn from(&self, number: u64) -> Option<(u64, &Value, &Value)> {
        let start = self.entries.partition_point(|e| e.0 < number);
        self.entries.range(start..).find(|e| !e.1.is_empty()).map(|e| (e.0 + 1, &e.1, &e.2))
    }
}

pub enum State {
    Waiting(Vec<Reaction>),
    Done(Value),
    Failed(Value),
}

pub struct Promise {
    pub state: State,
    /// Someone wants to know about it failing.
    pub handled: bool,
}

#[derive(Clone)]
pub enum Reaction {
    /// A function goes on after `await`.
    Resume(Obj),
    Then { done: Value, failed: Value, next: Option<Next> },
}

/// What is told about the outcome of a reaction.
#[derive(Clone)]
pub enum Next {
    Promise(Obj),
    /// `resolve` and `reject` of something that only behaves like a promise.
    Other(Value, Value),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CoroutineKind {
    Generator,
    Async,
    AsyncGenerator,
}

pub struct Coroutine {
    pub kind: CoroutineKind,
    /// None while it runs, and once it is done.
    pub frame: Option<Box<Frame>>,
    pub stack: Vec<Value>,
    pub started: bool,
    pub done: bool,
    /// What an async function gives, or the one a request to an async generator waits for.
    pub promise: Option<Obj>,
    pub queue: VecDeque<(Mode, Value, Obj)>,
}

/// Where a loop is.
pub enum Iter {
    Array { array: Obj, at: usize },
    Text { text: JsStr, at: usize },
    Table { table: Obj, at: u64, what: What },
    Generic { iterator: Obj, next: Value },
    Keys { object: Obj, keys: Vec<Key>, at: usize },
    Done,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Keys,
    Values,
    Both,
}

pub struct Heap {
    pub objects: Vec<Object>,
    free: Vec<u32>,
    pub cells: Vec<Value>,
    free_cells: Vec<u32>,
    /// Made since the last safe moment, by code that keeps them where the collector can't see.
    pub kept: Vec<Obj>,
    /// Roughly how many bytes are in use, not counting strings.
    pub bytes: usize,
    /// What the scripts use up elsewhere, as the program says.
    pub elsewhere: usize,
    pub limit: usize,
}

const OBJECT_SIZE: usize = std::mem::size_of::<Object>() + 48;

impl Default for Heap {
    fn default() -> Self {
        Self { objects: Vec::new(), free: Vec::new(), cells: Vec::new(), free_cells: Vec::new(), kept: Vec::new(), bytes: 0, elsewhere: 0, limit: 8 << 20 }
    }
}

impl Kind {
    /// Whether a property with this key can only be among the ordinary ones.
    pub(crate) fn is_simple_for(&self, key: Key) -> bool {
        match self {
            Kind::Plain | Kind::Native(_) | Kind::Error | Kind::Map(_) | Kind::Set(_) | Kind::Promise(_) | Kind::Regex(_) | Kind::Date(_) => true,
            Kind::Host(host) => host.exotic.is_none(),
            Kind::Func(c) => !c.fresh || !matches!(key, n::prototype | n::name | n::length),
            Kind::Array(_) | Kind::Boxed(_) => key != n::length && key.as_index().is_none(),
            _ => false,
        }
    }
}

impl Heap {
    pub fn alloc(&mut self, proto: Option<Obj>, kind: Kind) -> Obj {
        self.bytes += OBJECT_SIZE + size(&kind);
        let object = Object { proto, props: Props::default(), kind, extensible: true, lock: 0 };
        let at = match self.free.pop() {
            Some(at) => {
                self.objects[at as usize] = object;
                at
            }
            None => {
                self.objects.push(object);
                self.objects.len() as u32 - 1
            }
        };
        self.kept.push(Obj(at));
        Obj(at)
    }

    pub fn cell(&mut self, value: Value) -> u32 {
        self.bytes += 16;
        match self.free_cells.pop() {
            Some(at) => {
                self.cells[at as usize] = value;
                at
            }
            None => {
                self.cells.push(value);
                self.cells.len() as u32 - 1
            }
        }
    }

    pub fn used(&self) -> usize {
        self.bytes + self.elsewhere + crate::string::bytes_in_use()
    }

    pub fn is_full(&self) -> bool {
        self.used() > self.limit
    }

    /// Frees all that can't be reached from the given values.
    pub fn collect(&mut self, roots: impl FnOnce(&mut Marker)) {
        let mut m = Marker { objects: vec![false; self.objects.len()], cells: vec![false; self.cells.len()], waiting: Vec::new(), waiting_cells: Vec::new() };
        roots(&mut m);
        self.kept.iter().for_each(|&o| m.object(o));
        loop {
            self.follow(&mut m);
            // What a WeakMap holds lives as long as its key does.
            let mut found = Vec::new();
            for (i, o) in self.objects.iter().enumerate() {
                if let (true, Kind::Weak(entries)) = (m.objects[i], &o.kind) {
                    entries.iter().filter(|(k, _)| m.objects[**k as usize]).for_each(|(_, v)| found.push(v.clone()));
                }
            }
            m.values(&found);
            if m.waiting.is_empty() && m.waiting_cells.is_empty() {
                break;
            }
        }
        self.bytes = 0;
        for i in 0..self.objects.len() {
            let o = &mut self.objects[i];
            if m.objects[i] {
                self.bytes += OBJECT_SIZE + o.props.entries.capacity() * std::mem::size_of::<Entry>() + size(&o.kind);
                match &mut o.kind {
                    Kind::Weak(entries) => entries.retain(|k, _| m.objects[*k as usize]),
                    Kind::WeakRef(target) => *target = target.filter(|t| m.objects[t.0 as usize]),
                    _ => {}
                }
            } else if !matches!(o.kind, Kind::Free) {
                *o = Object { proto: None, props: Props::default(), kind: Kind::Free, extensible: false, lock: 0 };
                self.free.push(i as u32);
            }
        }
        self.free_cells.clear();
        for i in 0..self.cells.len() {
            if m.cells[i] {
                self.bytes += 16;
            } else {
                self.cells[i] = Value::Undefined;
                self.free_cells.push(i as u32);
            }
        }
        self.limit = (self.used() * 2).max(8 << 20);
    }

    fn follow(&self, m: &mut Marker) {
        loop {
            while let Some(at) = m.waiting_cells.pop() {
                m.value(&self.cells[at as usize]);
            }
            let Some(at) = m.waiting.pop() else { return };
            let o = &self.objects[at as usize];
            if let Some(proto) = o.proto {
                m.object(proto);
            }
            o.props.values().for_each(|v| m.value(v));
            match &o.kind {
                Kind::Array(list) | Kind::Arguments(list) => m.values(list),
                Kind::Func(c) => {
                    c.cells.iter().for_each(|&c| m.cell(c));
                    c.home.iter().chain(&c.fields).for_each(|&o| m.object(o));
                }
                Kind::Native(n) => m.value(&n.data),
                Kind::Bound(b) => {
                    m.value(&b.0);
                    m.value(&b.1);
                    m.values(&b.2);
                }
                Kind::Map(t) | Kind::Set(t) => t.entries.iter().for_each(|(_, k, v)| {
                    m.value(k);
                    m.value(v);
                }),
                Kind::Promise(p) => match &p.state {
                    State::Waiting(list) => list.iter().for_each(|r| m.reaction(r)),
                    State::Done(v) | State::Failed(v) => m.value(v),
                },
                Kind::Proxy(Some((a, b))) => {
                    m.object(*a);
                    m.object(*b);
                }
                Kind::Coroutine(c) => {
                    m.values(&c.stack);
                    if let Some(f) = &c.frame {
                        m.frame(f);
                    }
                    c.promise.iter().for_each(|&p| m.object(p));
                    c.queue.iter().for_each(|(_, v, p)| {
                        m.value(v);
                        m.object(*p);
                    });
                }
                Kind::Iter(i) => match &**i {
                    Iter::Array { array: o, .. } | Iter::Table { table: o, .. } | Iter::Keys { object: o, .. } => m.object(*o),
                    Iter::Generic { iterator, next } => {
                        m.object(*iterator);
                        m.value(next);
                    }
                    Iter::Text { .. } | Iter::Done => {}
                },
                Kind::Typed(t) => m.object(t.buffer),
                Kind::Boxed(v) => m.value(v),
                _ => {}
            }
        }
    }
}

fn size(kind: &Kind) -> usize {
    match kind {
        Kind::Array(list) | Kind::Arguments(list) => list.capacity() * 16,
        Kind::Func(c) => 96 + c.cells.len() * 4,
        Kind::Map(t) | Kind::Set(t) => t.entries.capacity() * 40 + t.index.capacity() * 40,
        Kind::Weak(t) => t.capacity() * 24,
        Kind::Buffer(b) => b.capacity(),
        Kind::Coroutine(c) => 300 + c.stack.capacity() * 16,
        Kind::Regex(_) => 500,
        _ => 0,
    }
}

pub struct Marker {
    objects: Vec<bool>,
    cells: Vec<bool>,
    waiting: Vec<u32>,
    waiting_cells: Vec<u32>,
}

impl Marker {
    pub fn object(&mut self, o: Obj) {
        if let Some(seen) = self.objects.get_mut(o.0 as usize) {
            if !std::mem::replace(seen, true) {
                self.waiting.push(o.0);
            }
        }
    }

    pub fn cell(&mut self, at: u32) {
        if !std::mem::replace(&mut self.cells[at as usize], true) {
            self.waiting_cells.push(at);
        }
    }

    pub fn value(&mut self, v: &Value) {
        match v {
            Value::Obj(o) => self.object(*o),
            Value::Cell(c) => self.cell(*c),
            Value::Accessor(pair) => {
                self.value(&pair.0);
                self.value(&pair.1);
            }
            _ => {}
        }
    }

    pub fn values(&mut self, list: &[Value]) {
        list.iter().for_each(|v| self.value(v));
    }

    pub fn reaction(&mut self, r: &Reaction) {
        match r {
            Reaction::Resume(o) => self.object(*o),
            Reaction::Then { done, failed, next } => {
                self.value(done);
                self.value(failed);
                match next {
                    Some(Next::Promise(o)) => self.object(*o),
                    Some(Next::Other(a, b)) => {
                        self.value(a);
                        self.value(b);
                    }
                    None => {}
                }
            }
        }
    }

    pub fn frame(&mut self, f: &Frame) {
        self.object(f.func);
        self.value(&f.this);
        self.values(f.arguments());
        f.new_target.into_iter().chain(f.coroutine()).for_each(|o| self.object(o));
    }
}
