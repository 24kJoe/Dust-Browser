//! What functions are compiled to: small steps for a machine with a stack.

use std::cell::Cell;
use std::rc::Rc;

use crate::ast::{Binary, Func, Pos};
use crate::names::Key;
use crate::string::JsStr;

/// Steps say what they take from the stack and what they leave there: `[taken → left]`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Undefined,
    Null,
    True,
    False,
    Int(i32),
    Const(u32),
    Pop,
    /// `[a → a a]`
    Dup,
    /// `[a b → a b a b]`
    Dup2,
    /// `[a b → b a]`
    Swap,
    This,
    NewTarget,
    /// The function that runs.
    Func,

    // Variables: in the call itself, in a cell that functions share, or global.
    Get(u16),
    /// Like `Get`, but where one of the common orders of steps begins, which may be done as one.
    /// The others still follow, for when it is not that simple.
    GetBinary(u16),
    GetCount(u16),
    GetGetProp(u16),
    GetGetElem(u16),
    Set(u16),
    /// Fails if it has no value yet.
    GetChecked(u16),
    GetCell(u16),
    SetCell(u16),
    GetCellChecked(u16),
    SetCellChecked(u16),
    NewCell(u16),
    /// Puts the value of the variable into a new cell.
    WrapCell(u16),
    /// Another cell with the same value, for the next round of a loop.
    CopyCell(u16),
    GetUp(u32),
    SetUp(u32),
    GetUpChecked(u32),
    SetUpChecked(u32),
    GetGlobal(Key),
    TypeOfGlobal(Key),
    SetGlobal(Key),
    DeclareVar(Key),
    DeclareLexical(Key),
    DeclareConst(Key),
    InitLexical(Key),
    ThrowConst(Key),

    // Properties
    GetProp(Key),
    /// `[object value → value]`
    SetProp(Key),
    GetElem,
    /// `[object key value → value]`
    SetElem,
    /// `[object → function object]`
    GetMethod(Key),
    GetMethodElem,
    GetPrivate,
    SetPrivate,
    /// `[object symbol value → object]`
    DefinePrivate(Part),
    /// `[symbol object → bool]`
    HasPrivate,
    /// A new private name.
    PrivateName(Key),
    /// The key itself as a value.
    KeyValue(Key),
    /// `[this key → value]`
    SuperGet,
    SuperSet,
    Delete,
    DeleteGlobal(Key),

    Binary(Binary),
    Not,
    Minus,
    ToNumber,
    ToNumeric,
    BitNot,
    TypeOf,
    Inc,
    Dec,
    /// Joins so many values as text.
    Concat(u32),

    Jump(u32),
    JumpIf(u32),
    JumpIfNot(u32),
    /// Leave the value there when they jump, and take it when not.
    JumpAnd(u32),
    JumpOr(u32),
    JumpNullish(u32),
    JumpDefined(u32),
    /// Leaves the value in any case.
    JumpNotNullish(u32),

    Object,
    Array,
    /// `[array value → array]`
    Push,
    PushHole,
    PushAll,
    /// `[object value → object]`
    Define(Key),
    /// `[object key value → object]`
    DefineElem,
    /// `[object key function → object]`, and whether it is listed.
    DefineMethod(Part, bool),
    SetProto,
    /// `[object source → object]`
    CopyAll,
    /// `[source key… → source rest]`
    Rest(u32),
    ToKey,
    RequireObject,
    Closure(u32),
    /// Gives a function without a name one.
    Named(Key),
    /// `[key function → key function]`
    NamedByKey,
    /// `[parent constructor → constructor prototype]`; the parent is empty if there is none.
    Class(bool),
    /// `[constructor prototype function → constructor prototype]`
    SetFields,
    /// `[constructor function → constructor]`: runs it with the class as `this`.
    RunStatic,
    /// `[constructor this →]`
    InitFields,
    Regex(u32),
    TemplateObject(u32),
    Arguments,
    RestArguments(u32),

    /// `[function this argument… → result]`
    Call(u32),
    /// `[function this array → result]`
    CallAll,
    New(u32),
    NewAll,
    /// `[function newtarget array → this]`
    SuperCall,
    Return,
    /// `[value this → result]`, at the end of the constructor of a class with a parent.
    PickThis,
    Throw,
    PushTry(u32),
    PopTry,

    // Going through things. The state is in a variable.
    Iterate(u16),
    IterateAsync(u16),
    IterateKeys(u16),
    /// Leaves the next value, or jumps when there is none.
    Next(u16, u32),
    /// Leaves the next value or undefined.
    NextOrNothing(u16),
    NextAll(u16),
    CloseIterator(u16),
    /// The same after an error, which counts more than one from closing.
    CloseQuietly(u16),
    /// Leaves what `next()` gives.
    AsyncNext(u16),
    /// `[result → value]`, or jumps when it is the end.
    Unpack(u16, u32),
    /// Leaves what `return()` gives.
    AsyncClose(u16),

    Await,
    Yield,
    /// Jumps if the generator goes on normally, and not when it was told to return.
    Resume(u32),
    /// `[iterator next sent → result]`
    YieldAll,
    Import,
    ImportMeta,
    /// Whether the object of a `with` has this name.
    WithHas(u16, Key),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Value,
    Method,
    Get,
    Set,
}

/// Where a closure finds a variable when it is made.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Capture {
    pub from: From,
    pub is_const: bool,
    /// May be used before it has a value.
    pub checked: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum From {
    Cell(u16),
    Up(u32),
}

#[derive(Debug, Clone)]
pub enum Const {
    Num(f64),
    Str(JsStr),
    Big(Rc<crate::big::Big>),
    Regex(JsStr, JsStr),
    Template(Vec<(Option<JsStr>, JsStr)>),
}

#[derive(Debug, Default)]
pub struct Code {
    pub ops: Vec<Op>,
    /// For each step where a property was found the last time.
    pub hints: Vec<Cell<u32>>,
    pub constants: Vec<Const>,
    pub functions: Vec<Rc<Func>>,
    pub locals: usize,
    pub params: usize,
    pub needs_arguments: bool,
    pub strict: bool,
    /// From which step on which place in the source.
    pub places: Vec<(u32, Pos)>,
}

impl Code {
    /// Marks the common orders of steps.
    pub fn shorten(&mut self) {
        for i in 0..self.ops.len().saturating_sub(2) {
            let Op::Get(s) = self.ops[i] else { continue };
            self.ops[i] = match self.ops[i + 1..] {
                [Op::Get(_) | Op::Int(_), Op::Binary(op), ..] if op.is_for_numbers() => Op::GetBinary(s),
                [Op::ToNumeric, Op::Inc | Op::Dec, Op::Set(to), ..] if to == s => Op::GetCount(s),
                [Op::GetProp(_), ..] => Op::GetGetProp(s),
                [Op::Get(_), Op::GetElem, ..] => Op::GetGetElem(s),
                _ => continue,
            };
        }
    }

    pub fn place(&self, pc: usize) -> Option<Pos> {
        let at = self.places.partition_point(|&(p, _)| p as usize <= pc);
        self.places[..at].last().map(|&(_, pos)| pos)
    }
}
