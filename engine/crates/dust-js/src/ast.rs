//! Programs as trees, the way the parser leaves them.

use std::cell::OnceCell;
use std::rc::Rc;

use crate::code::{Capture, Code};
use crate::names::Key;
use crate::string::JsStr;

/// Where something is in the source, in bytes.
pub type Pos = u32;

#[derive(Debug)]
pub enum Expr {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Big(String),
    Str(JsStr),
    Template(Vec<JsStr>, Vec<Expr>),
    /// The text as it came out (None if that is not possible) and as it was written.
    Tagged(Box<Expr>, Vec<(Option<JsStr>, JsStr)>, Vec<Expr>, Pos),
    Regex(JsStr, JsStr),
    Ident(Key, Pos),
    This,
    NewTarget,
    ImportMeta,
    Array(Vec<Item>),
    Object(Vec<Prop>),
    Func(Rc<Func>),
    Class(Box<Class>),
    Unary(Unary, Box<Expr>),
    /// `++` or `--`, and whether it stands before.
    Update(Box<Expr>, bool, bool),
    Binary(Binary, Box<Expr>, Box<Expr>),
    Logical(Logical, Box<Expr>, Box<Expr>),
    Assign(Box<Pattern>, Box<Expr>),
    AssignOp(Box<Expr>, Binary, Box<Expr>),
    AssignLogical(Box<Expr>, Logical, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    /// The last says whether `?.` stands before.
    Call(Box<Expr>, Vec<Item>, Pos, bool),
    New(Box<Expr>, Vec<Item>, Pos),
    Member(Box<Expr>, Key, Pos, bool),
    Index(Box<Expr>, Box<Expr>, Pos, bool),
    Private(Box<Expr>, Key, Pos, bool),
    /// `#x in object`
    PrivateIn(Key, Box<Expr>),
    SuperMember(Box<Expr>, Pos),
    SuperCall(Vec<Item>, Pos),
    /// As far as a `?.` in it leads.
    Chain(Box<Expr>),
    Seq(Vec<Expr>),
    Yield(Option<Box<Expr>>),
    YieldAll(Box<Expr>),
    Await(Box<Expr>),
    Import(Box<Expr>, Pos),
    /// `{ a = 1 }`, which only makes sense as a pattern.
    Cover(Key, Box<Expr>),
}

#[derive(Debug)]
pub enum Item {
    Hole,
    One(Expr),
    Spread(Expr),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unary {
    Not,
    Minus,
    Plus,
    BitNot,
    TypeOf,
    Void,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Shl,
    Shr,
    UShr,
    And,
    Or,
    Xor,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Gt,
    Le,
    Ge,
    In,
    InstanceOf,
}

impl Binary {
    pub fn is_for_numbers(self) -> bool {
        !matches!(self, Self::In | Self::InstanceOf)
    }

    /// Whether the result is yes or no.
    pub fn compares(self) -> bool {
        matches!(self, Self::Lt | Self::Gt | Self::Le | Self::Ge | Self::Eq | Self::Ne | Self::StrictEq | Self::StrictNe)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Logical {
    And,
    Or,
    Nullish,
}

#[derive(Debug)]
pub enum Name {
    Fixed(Key),
    Computed(Expr),
    Private(Key),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Value,
    Method,
    Get,
    Set,
}

#[derive(Debug)]
pub enum Prop {
    Named(Name, Role, Expr),
    Spread(Expr),
}

#[derive(Debug)]
pub enum Pattern {
    Var(Key, Pos),
    /// A property.
    Place(Expr),
    Array(Vec<Option<Target>>, Option<Box<Pattern>>),
    Object(Vec<(Name, Target)>, Option<Box<Pattern>>),
}

#[derive(Debug)]
pub struct Target {
    pub pattern: Pattern,
    pub default: Option<Expr>,
}

#[derive(Debug)]
pub struct Class {
    pub name: Option<Key>,
    pub parent: Option<Expr>,
    pub constructor: Rc<Func>,
    pub members: Vec<Member>,
    /// Sets up what every new object has, if there is anything.
    pub fields: Option<Rc<Func>>,
    pub scope: Scope,
}

#[derive(Debug)]
pub enum Member {
    /// Whether it is static.
    Method(Name, Role, Rc<Func>, bool),
    /// Works out the name of a field that `fields` needs later.
    FieldName(Key, Expr),
    /// Run with the class as `this`: static fields and blocks.
    Static(Rc<Func>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum VarKind {
    Var,
    Let,
    Const,
    Class,
    Param,
    /// The name of a function expression inside itself.
    Own,
}

#[derive(Debug, Clone)]
pub struct Var {
    pub name: Key,
    pub kind: VarKind,
    /// Functions inside use it, so that it outlives the call.
    pub captured: bool,
}

#[derive(Debug, Default)]
pub struct Scope {
    pub vars: Vec<Var>,
    /// Functions that are there from the start.
    pub functions: Vec<Rc<Func>>,
}

#[derive(Debug)]
pub enum Stmt {
    Expr(Expr, Pos),
    Var(VarKind, Vec<(Pattern, Option<Expr>)>),
    /// A function in a block, which in old code is also seen outside of it.
    BlockFunction(Key),
    Class(Key, Box<Class>),
    Return(Option<Expr>, Pos),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    For(Box<For>),
    ForIn(Box<ForEach>),
    ForOf(Box<ForEach>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    Block(Scope, Vec<Stmt>),
    Break(Option<Key>),
    Continue(Option<Key>),
    Throw(Expr, Pos),
    Try(Box<Try>),
    Switch(Box<Switch>),
    Labeled(Key, Box<Stmt>),
    With(Expr, Box<Stmt>),
    /// `this.name = value` without setters, in the functions of [`Class`].
    Field(Name, Option<Expr>),
    /// A private method or accessor for `this`.
    PrivateMethod(Key, Role, Rc<Func>),
    ExportDefault(Expr),
    Empty,
}

#[derive(Debug)]
pub struct For {
    pub scope: Scope,
    pub init: Option<Stmt>,
    pub test: Option<Expr>,
    pub update: Option<Expr>,
    pub body: Stmt,
}

#[derive(Debug)]
pub struct ForEach {
    pub scope: Scope,
    /// None when it assigns to something that exists.
    pub kind: Option<VarKind>,
    pub pattern: Pattern,
    pub object: Expr,
    pub body: Stmt,
    pub waits: bool,
    pub pos: Pos,
}

#[derive(Debug)]
pub struct Try {
    pub block: Stmt,
    pub catch: Option<(Scope, Option<Pattern>, Stmt)>,
    pub finally: Option<Stmt>,
}

#[derive(Debug)]
pub struct Switch {
    pub value: Expr,
    pub scope: Scope,
    pub cases: Vec<(Option<Expr>, Vec<Stmt>)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FuncKind {
    Normal,
    Arrow,
    Method,
    Constructor,
    DerivedConstructor,
    /// The whole of a script or a module.
    Script,
    Module,
}

#[derive(Debug)]
pub struct Func {
    pub name: Key,
    pub kind: FuncKind,
    pub is_async: bool,
    pub is_generator: bool,
    pub strict: bool,
    pub params: Vec<Target>,
    pub rest: Option<Pattern>,
    pub scope: Scope,
    pub body: Vec<Stmt>,
    /// Names it uses from around it.
    pub free: Vec<Key>,
    pub uses_arguments: bool,
    pub source: Rc<Source>,
    pub start: Pos,
    pub end: Pos,
    /// Which of `free` are variables of functions around it. Known once those are compiled.
    pub captures: OnceCell<Vec<(Key, Capture)>>,
    /// Compiled when it is first called.
    pub code: OnceCell<Rc<Code>>,
}

impl Func {
    /// How many arguments it wants.
    pub fn length(&self) -> usize {
        self.params.iter().take_while(|p| p.default.is_none()).count()
    }

    pub fn is_simple(&self) -> bool {
        self.rest.is_none() && self.params.iter().all(|p| p.default.is_none() && matches!(p.pattern, Pattern::Var(..)))
    }
}

#[derive(Debug)]
pub struct Source {
    /// Where it comes from, for messages.
    pub url: String,
    pub text: String,
    /// The first line, when it is part of a page.
    pub line: u32,
    pub line_starts: OnceCell<Vec<u32>>,
}

impl Source {
    pub fn line_of(&self, pos: Pos) -> u32 {
        let starts = self.line_starts.get_or_init(|| self.text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i as u32).collect());
        self.line + starts.partition_point(|&s| s < pos) as u32
    }
}

/// What a module takes from others and gives to them.
#[derive(Debug, Default)]
pub struct Links {
    /// Addresses in the order they are written.
    pub requests: Vec<JsStr>,
    /// The variable here, which module, and which of its exports; None is all of them.
    pub imports: Vec<(Key, usize, Option<Key>)>,
    /// The name outside and the variable here.
    pub exports: Vec<(Key, Key)>,
    /// The name outside, which module, and which of its exports.
    pub passed_on: Vec<(Key, usize, Option<Key>)>,
    pub all_from: Vec<usize>,
}
