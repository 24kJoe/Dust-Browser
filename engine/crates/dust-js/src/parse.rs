//! Turns source text into a tree, and finds out which variables functions share.

use std::cell::OnceCell;
use std::rc::Rc;

use crate::ast::*;
use crate::names::{Key, Names, QuickMap, n};
use crate::scan::{Scanner, SyntaxError, Tok, Token, fail, is_reserved, sign};
use crate::string::JsStr;

type Res<T> = Result<T, SyntaxError>;

/// How much of the stack nested code may use.
const STACK: usize = 380 * 1024;
/// How long `a + b + c …` and `a.b().c() …` may go on.
const MAX_CHAIN: usize = 2500;

pub(crate) fn stack_place() -> usize {
    let here = 0u8;
    std::ptr::from_ref(std::hint::black_box(&here)) as usize
}

/// A scope that is still being read.
struct Open {
    vars: Vec<Var>,
    known: QuickMap<Key, usize>,
    functions: Vec<Rc<Func>>,
    /// Names used in it, and whether by a function inside.
    uses: QuickMap<Key, bool>,
    is_function: bool,
}

impl Open {
    fn new(is_function: bool) -> Self {
        Self { vars: Vec::new(), known: QuickMap::default(), functions: Vec::new(), uses: QuickMap::default(), is_function }
    }

    fn add(&mut self, name: Key, kind: VarKind) {
        self.known.insert(name, self.vars.len());
        self.vars.push(Var { name, kind, captured: false });
    }
}

pub struct Parser<'a> {
    scan: Scanner<'a>,
    names: &'a mut Names,
    source: Rc<Source>,
    tok: Token,
    /// Where the last token ended.
    end: usize,
    scopes: Vec<Open>,
    strict: bool,
    in_async: bool,
    in_generator: bool,
    in_function: bool,
    is_module: bool,
    waits: bool,
    no_in: bool,
    pairs: QuickMap<u32, u32>,
    base: usize,
    hidden: u32,
    links: Links,
}

const fn s(text: &str) -> Tok {
    Tok::Sign(sign(text))
}

/// Reads a script, or a module with what it takes and gives.
pub fn parse(source: Rc<Source>, names: &mut Names, module: bool) -> Res<(Rc<Func>, Links)> {
    let text = source.clone();
    let mut p = Parser {
        scan: Scanner::new(&text.text),
        names,
        source,
        tok: Token { tok: Tok::End, start: 0, end: 0, first: true, escaped: false },
        end: 0,
        scopes: vec![Open::new(true)],
        strict: module,
        in_async: module,
        in_generator: false,
        in_function: false,
        is_module: module,
        waits: false,
        no_in: false,
        pairs: QuickMap::default(),
        base: stack_place(),
        hidden: 0,
        links: Links::default(),
    };
    p.next()?;
    p.directives()?;
    let mut body = Vec::new();
    while p.tok.tok != Tok::End {
        body.push(p.statement(true)?);
    }
    let kind = if module { FuncKind::Module } else { FuncKind::Script };
    if module {
        // They come from elsewhere, and so do not count as declared here.
        for (name, ..) in &p.links.imports {
            p.scopes[0].uses.insert(*name, true);
        }
    }
    let func = p.close_function(kind, Shape { name: n::empty, start: 0, params: Vec::new(), rest: None, body, is_async: p.waits, is_generator: false, strict: p.strict })?;
    Ok((Rc::new(func), p.links))
}

/// The function `new Function(params, body)` makes, as a script whose value it is.
pub fn is_expression_of_one_function(text: &str, names: &mut Names) -> bool {
    let source = Rc::new(Source { url: String::new(), text: text.to_string(), line: 1, line_starts: OnceCell::new() });
    parse(source, names, false).is_ok_and(|(f, _)| matches!(f.body.as_slice(), [Stmt::Expr(Expr::Func(_), _)]))
}

struct Shape {
    name: Key,
    start: usize,
    params: Vec<Target>,
    rest: Option<Pattern>,
    body: Vec<Stmt>,
    is_async: bool,
    is_generator: bool,
    strict: bool,
}

impl Parser<'_> {
    // Words and signs

    fn next(&mut self) -> Res<()> {
        self.end = self.tok.end;
        self.tok = self.scan.next(self.names)?;
        Ok(())
    }

    fn is(&self, text: &str) -> bool {
        self.tok.tok == Tok::Sign(sign(text))
    }

    fn is_word(&self, word: Key) -> bool {
        self.tok.tok == Tok::Name(word) && !self.tok.escaped
    }

    fn eat(&mut self, text: &str) -> Res<bool> {
        let found = self.is(text);
        if found {
            self.next()?;
        }
        Ok(found)
    }

    fn eat_word(&mut self, word: Key) -> Res<bool> {
        let found = self.is_word(word);
        if found {
            self.next()?;
        }
        Ok(found)
    }

    fn unexpected<T>(&self) -> Res<T> {
        let what = match &self.tok.tok {
            Tok::End => "the end of the script".to_string(),
            _ => format!("\"{}\"", self.scan.text[self.tok.start..self.tok.end].chars().take(40).collect::<String>()),
        };
        fail(format!("unexpected {what}"), self.tok.start)
    }

    fn expect(&mut self, text: &str) -> Res<()> {
        if self.eat(text)? { Ok(()) } else { fail(format!("\"{text}\" was expected"), self.tok.start) }
    }

    fn semicolon(&mut self) -> Res<()> {
        if self.eat(";")? || self.is("}") || self.tok.tok == Tok::End || self.tok.first { Ok(()) } else { self.unexpected() }
    }

    fn peek(&mut self) -> Res<Token> {
        let pos = self.scan.pos;
        let token = self.scan.next(self.names);
        self.scan.pos = pos;
        token
    }

    fn deep(&self) -> Res<()> {
        if self.base.abs_diff(stack_place()) > STACK { fail("the code is nested too deeply", self.tok.start) } else { Ok(()) }
    }

    /// Any word, as after a dot.
    fn word(&mut self) -> Res<Key> {
        let Tok::Name(name) = self.tok.tok else { return self.unexpected() };
        self.next()?;
        Ok(name)
    }

    fn is_name(&self) -> bool {
        let Tok::Name(name) = self.tok.tok else { return false };
        !(is_reserved(name) || name == n::await_ && (self.in_async || self.is_module) || name == n::yield_ && (self.in_generator || self.strict) || name == n::let_ && self.strict)
    }

    /// The name of a variable.
    fn name(&mut self) -> Res<(Key, Pos)> {
        if !self.is_name() {
            return self.unexpected();
        }
        let pos = self.tok.start as Pos;
        Ok((self.word()?, pos))
    }

    // Scopes

    fn uses(&mut self, name: Key) {
        self.scopes.last_mut().unwrap().uses.entry(name).or_insert(false);
    }

    fn declare(&mut self, name: Key, kind: VarKind, pos: usize) -> Res<()> {
        let at = if kind == VarKind::Var { self.scopes.iter().rposition(|s| s.is_function).unwrap() } else { self.scopes.len() - 1 };
        let scope = &mut self.scopes[at];
        match scope.known.get(&name).map(|&i| scope.vars[i].kind) {
            None => scope.add(name, kind),
            Some(VarKind::Var | VarKind::Param) if matches!(kind, VarKind::Var | VarKind::Param) => {}
            Some(VarKind::Own) => {
                let i = scope.known[&name];
                scope.vars[i].kind = kind;
            }
            Some(_) => {
                let name = self.names.text(name);
                return fail(format!("\"{name}\" has already been declared"), pos);
            }
        }
        Ok(())
    }

    fn hidden_name(&mut self) -> Key {
        self.hidden += 1;
        self.names.of(&format!("%{}", self.hidden))
    }

    fn close(&mut self) -> Scope {
        let mut scope = self.scopes.pop().unwrap();
        let uses = std::mem::take(&mut scope.uses);
        let outer = self.scopes.last_mut().unwrap();
        for (name, inside) in uses {
            match scope.known.get(&name) {
                Some(&at) => scope.vars[at].captured |= inside,
                None => *outer.uses.entry(name).or_insert(false) |= inside,
            }
        }
        Scope { vars: scope.vars, functions: scope.functions }
    }

    fn close_function(&mut self, kind: FuncKind, shape: Shape) -> Res<Func> {
        let mut scope = self.scopes.pop().unwrap();
        let mut uses = std::mem::take(&mut scope.uses);
        let mut uses_arguments = false;
        if kind != FuncKind::Arrow {
            if kind == FuncKind::DerivedConstructor {
                uses.entry(n::this).or_insert(false);
            }
            for name in [n::this, n::new_target, n::func] {
                match uses.get(&name) {
                    Some(true) => scope.add(name, VarKind::Let),
                    Some(false) if name == n::this && kind == FuncKind::DerivedConstructor => scope.add(name, VarKind::Let),
                    // The call itself knows it.
                    _ => drop(uses.remove(&name)),
                }
            }
            if uses.contains_key(&n::arguments) && !scope.known.contains_key(&n::arguments) && !matches!(kind, FuncKind::Script | FuncKind::Module) {
                scope.add(n::arguments, VarKind::Var);
                uses_arguments = true;
            }
        }
        let mut free = Vec::new();
        for (name, inside) in uses {
            match scope.known.get(&name) {
                Some(&at) => scope.vars[at].captured |= inside,
                None => free.push(name),
            }
        }
        if let Some(outer) = self.scopes.last_mut() {
            free.iter().for_each(|&name| _ = outer.uses.insert(name, true));
        }
        Ok(Func {
            name: shape.name,
            kind,
            is_async: shape.is_async,
            is_generator: shape.is_generator,
            strict: shape.strict,
            params: shape.params,
            rest: shape.rest,
            scope: Scope { vars: scope.vars, functions: scope.functions },
            body: shape.body,
            free,
            uses_arguments,
            source: self.source.clone(),
            start: shape.start as Pos,
            end: self.end as Pos,
            captures: OnceCell::new(),
            code: OnceCell::new(),
        })
    }

    // Functions

    fn directives(&mut self) -> Res<()> {
        while let Tok::Str(_) = &self.tok.tok {
            let written = &self.scan.text[self.tok.start + 1..self.tok.end - 1];
            let after = self.peek()?;
            // Only if the string is all there is to the statement.
            if !(after.first || after.tok == Tok::End || matches!(after.tok, Tok::Sign(c) if c == sign(";") || c == sign("}"))) {
                break;
            }
            if written == "use strict" {
                self.strict = true;
            } else if self.scopes.len() == 1 && !self.in_function {
                // It may be the value of the script.
                break;
            }
            self.next()?;
            self.eat(";")?;
        }
        Ok(())
    }

    /// From the parameters on.
    fn function(&mut self, kind: FuncKind, name: Option<Key>, own: bool, start: usize, is_async: bool, is_generator: bool) -> Res<Rc<Func>> {
        self.deep()?;
        let before = (self.strict, self.in_async, self.in_generator, self.in_function, self.no_in);
        (self.in_async, self.in_generator, self.in_function, self.no_in) = (is_async, is_generator, true, false);
        self.scopes.push(Open::new(true));
        if let Some(name) = name.filter(|_| own) {
            self.scopes.last_mut().unwrap().add(name, VarKind::Own);
        }
        self.expect("(")?;
        let (params, rest) = self.params()?;
        self.expect("{")?;
        self.directives()?;
        let body = self.block_body()?;
        let strict = self.strict;
        (self.strict, self.in_async, self.in_generator, self.in_function, self.no_in) = before;
        let shape = Shape { name: name.unwrap_or(n::empty), start, params, rest, body, is_async, is_generator, strict };
        Ok(Rc::new(self.close_function(kind, shape)?))
    }

    /// Up to and with the closing bracket.
    fn params(&mut self) -> Res<(Vec<Target>, Option<Pattern>)> {
        let mut params = Vec::new();
        let mut rest = None;
        while !self.is(")") {
            if self.eat("...")? {
                rest = Some(self.binding(VarKind::Param)?);
                break;
            }
            params.push(self.binding_with_default(VarKind::Param)?);
            if !self.eat(",")? {
                break;
            }
        }
        self.expect(")")?;
        Ok((params, rest))
    }

    /// Whether the bracket here opens the parameters of an arrow function.
    fn is_arrow(&mut self, open: usize) -> bool {
        if !self.pairs.contains_key(&(open as u32)) {
            self.scan.pairs(open, &mut self.pairs);
            self.pairs.entry(open as u32).or_insert(0);
        }
        let close = self.pairs[&(open as u32)] as usize;
        let mut ahead = Scanner { text: self.scan.text, pos: close + 1 };
        close != 0 && ahead.next(self.names).is_ok_and(|t| t.tok == s("=>") && !t.first)
    }

    fn arrow(&mut self, start: usize, is_async: bool) -> Res<Expr> {
        self.deep()?;
        let before = (self.strict, self.in_async, self.in_generator, self.in_function);
        // `await` still means the same when it does around the arrow.
        (self.in_async, self.in_generator) = (is_async, false);
        self.scopes.push(Open::new(true));
        let (params, rest) = if self.eat("(")? {
            let no_in = std::mem::take(&mut self.no_in);
            let params = self.params()?;
            self.no_in = no_in;
            params
        } else {
            let (name, pos) = self.name()?;
            self.declare(name, VarKind::Param, pos as usize)?;
            (vec![Target { pattern: Pattern::Var(name, pos), default: None }], None)
        };
        if self.tok.first {
            return self.unexpected();
        }
        self.expect("=>")?;
        let body = if self.is("{") {
            self.in_function = true;
            let no_in = std::mem::take(&mut self.no_in);
            self.next()?;
            self.directives()?;
            let body = self.block_body()?;
            self.no_in = no_in;
            body
        } else {
            let pos = self.tok.start as Pos;
            vec![Stmt::Return(Some(self.assignment()?), pos)]
        };
        let strict = self.strict;
        (self.strict, self.in_async, self.in_generator, self.in_function) = before;
        let shape = Shape { name: n::empty, start, params, rest, body, is_async, is_generator: false, strict };
        Ok(Expr::Func(Rc::new(self.close_function(FuncKind::Arrow, shape)?)))
    }

    fn function_expression(&mut self, start: usize, is_async: bool) -> Res<Expr> {
        self.next()?;
        let is_generator = self.eat("*")?;
        let before = (self.in_async, self.in_generator);
        (self.in_async, self.in_generator) = (is_async, is_generator);
        let name = if self.is("(") { None } else { Some(self.name()?.0) };
        (self.in_async, self.in_generator) = before;
        Ok(Expr::Func(self.function(FuncKind::Normal, name, true, start, is_async, is_generator)?))
    }

    // Names that are being declared

    fn binding(&mut self, kind: VarKind) -> Res<Pattern> {
        self.deep()?;
        if self.eat("[")? {
            let mut items = Vec::new();
            let mut rest = None;
            while !self.is("]") {
                if self.eat(",")? {
                    items.push(None);
                    continue;
                }
                if self.eat("...")? {
                    rest = Some(Box::new(self.binding(kind)?));
                    break;
                }
                items.push(Some(self.binding_with_default(kind)?));
                if !self.eat(",")? {
                    break;
                }
            }
            self.expect("]")?;
            return Ok(Pattern::Array(items, rest));
        }
        if self.eat("{")? {
            let mut items = Vec::new();
            let mut rest = None;
            while !self.is("}") {
                if self.eat("...")? {
                    rest = Some(Box::new(self.binding(kind)?));
                    break;
                }
                let short = self.is_name();
                let pos = self.tok.start;
                let name = self.property_name()?;
                if self.eat(":")? {
                    items.push((name, self.binding_with_default(kind)?));
                } else {
                    let Name::Fixed(key) = name else { return self.unexpected() };
                    if !short {
                        return fail("this word can't be the name of a variable", pos);
                    }
                    self.declare(key, kind, pos)?;
                    let default = if self.eat("=")? { Some(self.with_in()?) } else { None };
                    items.push((Name::Fixed(key), Target { pattern: Pattern::Var(key, pos as Pos), default }));
                }
                if !self.eat(",")? {
                    break;
                }
            }
            self.expect("}")?;
            return Ok(Pattern::Object(items, rest));
        }
        let (name, pos) = self.name()?;
        self.declare(name, kind, pos as usize)?;
        if kind == VarKind::Var {
            // Between here and the function may be something with the same name.
            self.uses(name);
        }
        Ok(Pattern::Var(name, pos))
    }

    fn binding_with_default(&mut self, kind: VarKind) -> Res<Target> {
        let pattern = self.binding(kind)?;
        let default = if self.eat("=")? { Some(self.with_in()?) } else { None };
        Ok(Target { pattern, default })
    }

    fn with_in(&mut self) -> Res<Expr> {
        let before = std::mem::take(&mut self.no_in);
        let result = self.assignment();
        self.no_in = before;
        result
    }

    /// An expression turns out to be something to assign to.
    fn pattern(&self, expr: Expr, at: usize) -> Res<Pattern> {
        Ok(match expr {
            Expr::Ident(name, pos) => Pattern::Var(name, pos),
            Expr::Member(_, _, _, false) | Expr::Index(_, _, _, false) | Expr::Private(_, _, _, false) | Expr::SuperMember(..) => Pattern::Place(expr),
            Expr::Array(items) => {
                let mut out = Vec::new();
                let mut rest = None;
                for item in items {
                    match item {
                        _ if rest.is_some() => return fail("nothing can follow the rest", at),
                        Item::Hole => out.push(None),
                        Item::One(e) => out.push(Some(self.target(e, at)?)),
                        Item::Spread(e) => rest = Some(Box::new(self.pattern(e, at)?)),
                    }
                }
                Pattern::Array(out, rest)
            }
            Expr::Object(props) => {
                let mut out = Vec::new();
                let mut rest = None;
                for prop in props {
                    match prop {
                        _ if rest.is_some() => return fail("nothing can follow the rest", at),
                        Prop::Named(name, Role::Value, e) => out.push((name, self.target(e, at)?)),
                        Prop::Spread(e) => rest = Some(Box::new(self.pattern(e, at)?)),
                        _ => return fail("this can't be assigned to", at),
                    }
                }
                Pattern::Object(out, rest)
            }
            _ => return fail("this can't be assigned to", at),
        })
    }

    fn target(&self, expr: Expr, at: usize) -> Res<Target> {
        match expr {
            Expr::Assign(pattern, default) => Ok(Target { pattern: *pattern, default: Some(*default) }),
            Expr::Cover(name, default) => Ok(Target { pattern: Pattern::Var(name, at as Pos), default: Some(*default) }),
            other => Ok(Target { pattern: self.pattern(other, at)?, default: None }),
        }
    }

    // Statements

    fn block_body(&mut self) -> Res<Vec<Stmt>> {
        let mut body = Vec::new();
        while !self.is("}") {
            if self.tok.tok == Tok::End {
                return self.unexpected();
            }
            body.push(self.statement(false)?);
        }
        self.next()?;
        Ok(body)
    }

    fn block(&mut self) -> Res<Stmt> {
        self.expect("{")?;
        self.scopes.push(Open::new(false));
        let body = self.block_body()?;
        Ok(Stmt::Block(self.close(), body))
    }

    /// The body of `if` or a loop. Old code has functions right there.
    fn body(&mut self) -> Res<Stmt> {
        if self.is_word(n::function) {
            self.scopes.push(Open::new(false));
            let body = vec![self.statement(false)?];
            return Ok(Stmt::Block(self.close(), body));
        }
        self.statement(false)
    }

    fn is_let(&mut self) -> Res<bool> {
        if !self.is_word(n::let_) {
            return Ok(false);
        }
        let after = self.peek()?;
        Ok(match after.tok {
            Tok::Name(name) => !is_reserved(name) && name != n::in_ && name != n::instanceof && !(name == n::of && self.no_in),
            Tok::Sign(c) => c == sign("[") || c == sign("{"),
            _ => false,
        })
    }

    fn statement(&mut self, top: bool) -> Res<Stmt> {
        self.deep()?;
        let start = self.tok.start;
        let pos = start as Pos;
        match self.tok.tok {
            Tok::Sign(c) if c == sign("{") => return self.block(),
            Tok::Sign(c) if c == sign(";") => {
                self.next()?;
                return Ok(Stmt::Empty);
            }
            Tok::Name(word) if !self.tok.escaped => match word {
                n::var | n::const_ => return self.variables(),
                n::let_ if self.is_let()? => return self.variables(),
                n::function => return self.function_declaration(start, false),
                n::async_ => {
                    let after = self.peek()?;
                    if after.tok == Tok::Name(n::function) && !after.first {
                        self.next()?;
                        return self.function_declaration(start, true);
                    }
                }
                n::class => {
                    let class = self.class(true)?;
                    let name = class.name.unwrap();
                    self.declare(name, VarKind::Class, start)?;
                    return Ok(Stmt::Class(name, Box::new(class)));
                }
                n::if_ => {
                    self.next()?;
                    return self.condition();
                }
                n::for_ => return self.for_loop(),
                n::while_ => {
                    self.next()?;
                    let test = self.in_brackets()?;
                    return Ok(Stmt::While(test, Box::new(self.body()?)));
                }
                n::do_ => {
                    self.next()?;
                    let body = self.body()?;
                    if !self.eat_word(n::while_)? {
                        return self.unexpected();
                    }
                    let test = self.in_brackets()?;
                    self.eat(";")?;
                    return Ok(Stmt::DoWhile(Box::new(body), test));
                }
                n::return_ => {
                    if !self.in_function {
                        return fail("\"return\" outside of a function", start);
                    }
                    self.next()?;
                    let value = if self.is(";") || self.is("}") || self.tok.tok == Tok::End || self.tok.first { None } else { Some(self.expression()?) };
                    self.semicolon()?;
                    return Ok(Stmt::Return(value, pos));
                }
                n::break_ | n::continue_ => {
                    self.next()?;
                    let label = if !self.tok.first && self.is_name() { Some(self.name()?.0) } else { None };
                    self.semicolon()?;
                    return Ok(if word == n::break_ { Stmt::Break(label) } else { Stmt::Continue(label) });
                }
                n::throw_ => {
                    self.next()?;
                    if self.tok.first {
                        return self.unexpected();
                    }
                    let value = self.expression()?;
                    self.semicolon()?;
                    return Ok(Stmt::Throw(value, pos));
                }
                n::try_ => return self.try_statement(),
                n::switch => return self.switch(),
                n::with => {
                    if self.strict {
                        return fail("\"with\" is not allowed in strict code", start);
                    }
                    self.next()?;
                    let object = self.in_brackets()?;
                    return Ok(Stmt::With(object, Box::new(self.body()?)));
                }
                n::debugger => {
                    self.next()?;
                    self.semicolon()?;
                    return Ok(Stmt::Empty);
                }
                n::import => {
                    let after = self.peek()?.tok;
                    if after != s("(") && after != s(".") {
                        if !self.is_module || !top {
                            return fail("\"import\" is only allowed at the top of a module", start);
                        }
                        return self.import();
                    }
                }
                n::export => {
                    if !self.is_module || !top {
                        return fail("\"export\" is only allowed at the top of a module", start);
                    }
                    return self.export();
                }
                _ => {
                    if self.is_name() && self.peek()?.tok == s(":") {
                        self.next()?;
                        self.next()?;
                        return Ok(Stmt::Labeled(word, Box::new(self.body()?)));
                    }
                }
            },
            _ => {}
        }
        let expr = self.expression()?;
        self.semicolon()?;
        Ok(Stmt::Expr(expr, pos))
    }

    fn in_brackets(&mut self) -> Res<Expr> {
        self.expect("(")?;
        let e = self.expression()?;
        self.expect(")")?;
        Ok(e)
    }

    /// `if`, with long rows of `else if` read one after the other.
    fn condition(&mut self) -> Res<Stmt> {
        let mut arms = vec![(self.in_brackets()?, self.body()?)];
        let mut last = None;
        while self.eat_word(n::else_)? {
            if self.eat_word(n::if_)? {
                if arms.len() > MAX_CHAIN {
                    return fail("too many conditions in a row", self.tok.start);
                }
                arms.push((self.in_brackets()?, self.body()?));
            } else {
                last = Some(Box::new(self.body()?));
                break;
            }
        }
        while let Some((test, body)) = arms.pop() {
            last = Some(Box::new(Stmt::If(test, Box::new(body), last)));
        }
        Ok(*last.unwrap())
    }

    fn declaration_kind(&mut self) -> Res<VarKind> {
        let kind = match self.word()? {
            n::var => VarKind::Var,
            n::const_ => VarKind::Const,
            _ => VarKind::Let,
        };
        Ok(kind)
    }

    fn variables(&mut self) -> Res<Stmt> {
        let kind = self.declaration_kind()?;
        let mut list = Vec::new();
        loop {
            let pattern = self.binding(kind)?;
            list.push(self.initial(pattern, kind)?);
            if !self.eat(",")? {
                break;
            }
        }
        self.semicolon()?;
        Ok(Stmt::Var(kind, list))
    }

    fn initial(&mut self, pattern: Pattern, kind: VarKind) -> Res<(Pattern, Option<Expr>)> {
        let value = if self.eat("=")? { Some(self.assignment()?) } else { None };
        if value.is_none() && (kind == VarKind::Const || !matches!(pattern, Pattern::Var(..))) {
            return fail("a value was expected", self.tok.start);
        }
        Ok((pattern, value))
    }

    fn function_declaration(&mut self, start: usize, is_async: bool) -> Res<Stmt> {
        self.next()?;
        let is_generator = self.eat("*")?;
        let (name, at) = self.name()?;
        let in_function_scope = self.scopes.last().unwrap().is_function;
        // Functions replace each other, and in old code are visible in all of the function around.
        let scope = self.scopes.last_mut().unwrap();
        if let Some(&i) = scope.known.get(&name) {
            let fine = matches!(scope.vars[i].kind, VarKind::Var | VarKind::Param | VarKind::Own) || !in_function_scope && scope.functions.iter().any(|f| f.name == name);
            if !fine {
                return fail(format!("\"{}\" has already been declared", self.names.text(name)), at as usize);
            }
            if scope.vars[i].kind == VarKind::Own {
                scope.vars[i].kind = VarKind::Var;
            }
        } else if in_function_scope {
            scope.add(name, VarKind::Var);
        } else {
            scope.add(name, VarKind::Let);
        }
        let outside = !in_function_scope && !self.strict && !is_async && !is_generator && {
            let at = self.scopes.iter().rposition(|s| s.is_function).unwrap();
            !self.scopes[at..self.scopes.len() - 1].iter().any(|s| s.known.get(&name).is_some_and(|&i| !matches!(s.vars[i].kind, VarKind::Var | VarKind::Own)))
        };
        if outside {
            self.declare(name, VarKind::Var, start)?;
        }
        let func = self.function(FuncKind::Normal, Some(name), false, start, is_async, is_generator)?;
        self.scopes.last_mut().unwrap().functions.push(func);
        Ok(if outside { Stmt::BlockFunction(name) } else { Stmt::Empty })
    }

    fn for_loop(&mut self) -> Res<Stmt> {
        let pos = self.tok.start as Pos;
        self.next()?;
        let waits = self.is_word(n::await_);
        if waits {
            self.next()?;
            self.waits |= !self.in_function;
        }
        self.expect("(")?;
        self.scopes.push(Open::new(false));
        self.no_in = true;
        let mut init = None;
        let mut each = None;
        if self.is(";") {
        } else if self.is_word(n::var) || self.is_word(n::const_) || self.is_let()? {
            let kind = self.declaration_kind()?;
            let pattern = self.binding(kind)?;
            if self.is_word(n::of) || self.is_word(n::in_) {
                each = Some((Some(kind), pattern));
            } else {
                let mut list = vec![self.initial_or_in(pattern, kind)?];
                if self.is_word(n::in_) {
                    each = Some((Some(kind), list.pop().unwrap().0));
                } else {
                    while self.eat(",")? {
                        let pattern = self.binding(kind)?;
                        list.push(self.initial(pattern, kind)?);
                    }
                    init = Some(Stmt::Var(kind, list));
                }
            }
        } else {
            let at = self.tok.start;
            let expr = self.expression()?;
            if self.is_word(n::of) || self.is_word(n::in_) {
                each = Some((None, self.pattern(expr, at)?));
            } else {
                init = Some(Stmt::Expr(expr, at as Pos));
            }
        }
        self.no_in = false;
        if let Some((kind, pattern)) = each {
            let of = self.word()? == n::of;
            let object = if of { self.assignment()? } else { self.expression()? };
            self.expect(")")?;
            let body = self.body()?;
            let each = Box::new(ForEach { scope: self.close(), kind, pattern, object, body, waits, pos });
            return Ok(if of { Stmt::ForOf(each) } else { Stmt::ForIn(each) });
        }
        self.expect(";")?;
        let test = if self.is(";") { None } else { Some(self.expression()?) };
        self.expect(";")?;
        let update = if self.is(")") { None } else { Some(self.expression()?) };
        self.expect(")")?;
        let body = self.body()?;
        Ok(Stmt::For(Box::new(For { scope: self.close(), init, test, update, body })))
    }

    fn initial_or_in(&mut self, pattern: Pattern, kind: VarKind) -> Res<(Pattern, Option<Expr>)> {
        self.initial(pattern, kind)
    }

    fn try_statement(&mut self) -> Res<Stmt> {
        self.next()?;
        let block = self.block()?;
        let mut catch = None;
        if self.eat_word(n::catch)? {
            self.scopes.push(Open::new(false));
            let mut pattern = None;
            if self.eat("(")? {
                pattern = Some(self.binding(VarKind::Let)?);
                self.expect(")")?;
            }
            let body = self.block()?;
            catch = Some((self.close(), pattern, body));
        }
        let finally = if self.eat_word(n::finally)? { Some(self.block()?) } else { None };
        if catch.is_none() && finally.is_none() {
            return self.unexpected();
        }
        Ok(Stmt::Try(Box::new(Try { block, catch, finally })))
    }

    fn switch(&mut self) -> Res<Stmt> {
        self.next()?;
        let value = self.in_brackets()?;
        self.expect("{")?;
        self.scopes.push(Open::new(false));
        let mut cases = Vec::new();
        while !self.eat("}")? {
            let test = if self.eat_word(n::default)? {
                None
            } else if self.eat_word(n::case)? {
                Some(self.expression()?)
            } else {
                return self.unexpected();
            };
            self.expect(":")?;
            let mut body = Vec::new();
            while !self.is_word(n::case) && !self.is_word(n::default) && !self.is("}") {
                body.push(self.statement(false)?);
            }
            cases.push((test, body));
        }
        Ok(Stmt::Switch(Box::new(Switch { value, scope: self.close(), cases })))
    }

    // Modules

    fn request(&mut self) -> Res<usize> {
        let Tok::Str(address) = self.tok.tok.clone() else { return self.unexpected() };
        self.next()?;
        // What kind of thing it is supposed to be.
        if self.is_word(n::with) {
            self.next()?;
            self.primary()?;
        }
        if let Some(at) = self.links.requests.iter().position(|r| *r == address) {
            return Ok(at);
        }
        self.links.requests.push(address);
        Ok(self.links.requests.len() - 1)
    }

    /// The name of an export, which can be any text.
    fn outer_name(&mut self) -> Res<Key> {
        if let Tok::Str(text) = self.tok.tok.clone() {
            self.next()?;
            return Ok(self.names.key(&text));
        }
        self.word()
    }

    fn from(&mut self) -> Res<usize> {
        if !self.eat_word(n::from)? {
            return self.unexpected();
        }
        self.request()
    }

    fn import(&mut self) -> Res<Stmt> {
        self.next()?;
        if matches!(self.tok.tok, Tok::Str(_)) {
            self.request()?;
            self.semicolon()?;
            return Ok(Stmt::Empty);
        }
        let mut found: Vec<(Key, Option<Key>)> = Vec::new();
        if self.is_name() {
            found.push((self.name()?.0, Some(n::default)));
            if !self.eat(",")? {
                return self.finish_import(found);
            }
        }
        if self.eat("*")? {
            if !self.eat_word(n::as_)? {
                return self.unexpected();
            }
            found.push((self.name()?.0, None));
        } else {
            self.expect("{")?;
            while !self.is("}") {
                let is_name = self.is_name();
                let outer = self.outer_name()?;
                let inner = if self.eat_word(n::as_)? {
                    self.name()?.0
                } else if is_name {
                    outer
                } else {
                    return self.unexpected();
                };
                found.push((inner, Some(outer)));
                if !self.eat(",")? {
                    break;
                }
            }
            self.expect("}")?;
        }
        self.finish_import(found)
    }

    fn finish_import(&mut self, found: Vec<(Key, Option<Key>)>) -> Res<Stmt> {
        let from = self.from()?;
        self.semicolon()?;
        self.links.imports.extend(found.into_iter().map(|(inner, outer)| (inner, from, outer)));
        Ok(Stmt::Empty)
    }

    fn export(&mut self) -> Res<Stmt> {
        self.next()?;
        if self.eat_word(n::default)? {
            let start = self.tok.start;
            let is_async = self.is_word(n::async_) && self.peek()?.tok == Tok::Name(n::function);
            if self.is_word(n::function) || is_async {
                if is_async {
                    self.next()?;
                }
                let ahead = Scanner { text: self.scan.text, pos: self.tok.end };
                let named = {
                    let mut ahead = ahead;
                    let mut t = ahead.next(self.names)?;
                    if t.tok == s("*") {
                        t = ahead.next(self.names)?;
                    }
                    matches!(t.tok, Tok::Name(_))
                };
                if named {
                    let before = self.scopes.last().unwrap().functions.len();
                    let stmt = self.function_declaration(start, is_async)?;
                    let name = self.scopes.last().unwrap().functions[before].name;
                    self.links.exports.push((n::default, name));
                    return Ok(stmt);
                }
                let func = self.function_expression(start, is_async)?;
                return self.export_default(func);
            }
            if self.is_word(n::class) {
                let class = self.class(false)?;
                if let Some(name) = class.name {
                    self.declare(name, VarKind::Class, start)?;
                    self.links.exports.push((n::default, name));
                    return Ok(Stmt::Class(name, Box::new(class)));
                }
                return self.export_default(Expr::Class(Box::new(class)));
            }
            let value = self.assignment()?;
            self.semicolon()?;
            return self.export_default(value);
        }
        if self.eat("*")? {
            let name = if self.eat_word(n::as_)? { Some(self.outer_name()?) } else { None };
            let from = self.from()?;
            self.semicolon()?;
            match name {
                Some(name) => self.links.passed_on.push((name, from, None)),
                None => self.links.all_from.push(from),
            }
            return Ok(Stmt::Empty);
        }
        if self.eat("{")? {
            let mut list = Vec::new();
            while !self.is("}") {
                let inner = self.outer_name()?;
                let outer = if self.eat_word(n::as_)? { self.outer_name()? } else { inner };
                list.push((outer, inner));
                if !self.eat(",")? {
                    break;
                }
            }
            self.expect("}")?;
            if self.is_word(n::from) {
                let from = self.from()?;
                self.links.passed_on.extend(list.into_iter().map(|(outer, inner)| (outer, from, Some(inner))));
            } else {
                list.iter().for_each(|&(_, inner)| self.uses(inner));
                self.links.exports.extend(list);
            }
            self.semicolon()?;
            return Ok(Stmt::Empty);
        }
        // A declaration: everything new in this scope is exported.
        let (vars, functions) = (self.scopes[0].vars.len(), self.scopes[0].functions.len());
        let stmt = self.statement(false)?;
        let mut new: Vec<Key> = self.scopes[0].vars[vars..].iter().map(|v| v.name).collect();
        new.extend(self.scopes[0].functions[functions..].iter().map(|f| f.name));
        new.sort();
        new.dedup();
        self.links.exports.extend(new.into_iter().map(|name| (name, name)));
        Ok(stmt)
    }

    fn export_default(&mut self, value: Expr) -> Res<Stmt> {
        self.scopes[0].add(n::star, VarKind::Let);
        self.links.exports.push((n::default, n::star));
        Ok(Stmt::ExportDefault(value))
    }

    // Classes

    fn class(&mut self, named: bool) -> Res<Class> {
        self.deep()?;
        let start = self.tok.start;
        let strict = std::mem::replace(&mut self.strict, true);
        self.next()?;
        let name = if self.is_name() && !self.is_word(n::extends) { Some(self.name()?.0) } else { None };
        if named && name.is_none() {
            return self.unexpected();
        }
        self.scopes.push(Open::new(false));
        if let Some(name) = name {
            self.scopes.last_mut().unwrap().add(name, VarKind::Const);
        }
        let parent = if self.eat_word(n::extends)? { Some(self.left_hand()?) } else { None };
        self.expect("{")?;
        let mut constructor = None;
        let mut members = Vec::new();
        // All fields are set up by one function, whose parts are spread over the class.
        let mut fields = Vec::new();
        let mut fields_scope = Open::new(true);
        while !self.eat("}")? {
            if self.eat(";")? {
                continue;
            }
            let from = self.tok.start;
            let ends = |t: &Tok| matches!(t, Tok::Sign(c) if [sign("("), sign("="), sign(";"), sign("}")].contains(c));
            let mut is_static = false;
            let mut is_async = false;
            let mut is_generator = false;
            let mut role = Role::Method;
            if self.is_word(n::static_) && !ends(&self.peek()?.tok) {
                self.next()?;
                is_static = true;
                if self.is("{") {
                    let before = (self.in_async, self.in_generator, self.in_function);
                    (self.in_async, self.in_generator) = (false, false);
                    self.scopes.push(Open::new(true));
                    self.next()?;
                    let body = self.block_body()?;
                    (self.in_async, self.in_generator, self.in_function) = before;
                    members.push(Member::Static(self.initializer(from, body)?));
                    continue;
                }
            }
            if self.is_word(n::async_) {
                let after = self.peek()?;
                if !ends(&after.tok) && !after.first {
                    self.next()?;
                    is_async = true;
                }
            }
            if self.eat("*")? {
                is_generator = true;
            }
            for (word, r) in [(n::get, Role::Get), (n::set, Role::Set)] {
                if role == Role::Method && !is_async && !is_generator && self.is_word(word) {
                    let after = self.peek()?;
                    if !ends(&after.tok) && after.tok != s("*") {
                        self.next()?;
                        role = r;
                    }
                }
            }
            let name = if let Tok::Private(key) = self.tok.tok {
                let scope = self.scopes.last_mut().unwrap();
                if !scope.known.contains_key(&key) {
                    scope.add(key, VarKind::Const);
                }
                self.next()?;
                Name::Private(key)
            } else {
                self.property_name()?
            };
            if self.is("(") {
                let is_constructor = !is_static && role == Role::Method && matches!(name, Name::Fixed(n::constructor));
                if is_constructor {
                    if constructor.is_some() {
                        return fail("a class can only have one constructor", self.tok.start);
                    }
                    let kind = if parent.is_some() { FuncKind::DerivedConstructor } else { FuncKind::Constructor };
                    constructor = Some(self.function(kind, None, false, start, false, false)?);
                    continue;
                }
                let key = match name {
                    Name::Fixed(key) | Name::Private(key) => Some(key),
                    _ => None,
                };
                if let Name::Private(key) = name {
                    self.scopes.push(if is_static { Open::new(true) } else { std::mem::replace(&mut fields_scope, Open::new(true)) });
                    self.uses(key);
                    let func = self.function(FuncKind::Method, Some(key), false, from, is_async, is_generator)?;
                    let stmt = Stmt::PrivateMethod(key, role, func);
                    if is_static {
                        members.insert(0, Member::Static(self.initializer(from, vec![stmt])?));
                    } else {
                        fields_scope = self.scopes.pop().unwrap();
                        // Methods are there before any field needs them.
                        fields.insert(0, stmt);
                    }
                    continue;
                }
                let func = self.function(FuncKind::Method, key, false, from, is_async, is_generator)?;
                members.push(Member::Method(name, role, func, is_static));
                continue;
            }
            // A field.
            let name = match name {
                Name::Computed(e) => {
                    let hidden = self.hidden_name();
                    self.scopes.last_mut().unwrap().add(hidden, VarKind::Const);
                    members.push(Member::FieldName(hidden, e));
                    Name::Computed(Expr::Ident(hidden, from as Pos))
                }
                other => other,
            };
            self.scopes.push(if is_static { Open::new(true) } else { std::mem::replace(&mut fields_scope, Open::new(true)) });
            match &name {
                Name::Private(key) | Name::Computed(Expr::Ident(key, _)) => self.uses(*key),
                _ => {}
            }
            let before = (self.in_async, self.in_generator);
            (self.in_async, self.in_generator) = (false, false);
            let value = if self.eat("=")? { Some(self.with_in()?) } else { None };
            (self.in_async, self.in_generator) = before;
            self.semicolon()?;
            let stmt = Stmt::Field(name, value);
            if is_static {
                members.push(Member::Static(self.initializer(from, vec![stmt])?));
            } else {
                fields_scope = self.scopes.pop().unwrap();
                fields.push(stmt);
            }
        }
        let fields = if fields.is_empty() {
            None
        } else {
            self.scopes.push(fields_scope);
            Some(self.initializer(start, fields)?)
        };
        let constructor = match constructor {
            Some(c) => c,
            None => self.usual_constructor(start, parent.is_some())?,
        };
        // Its text is that of the class.
        let mut constructor = Rc::try_unwrap(constructor).expect("nobody else has the constructor yet");
        (constructor.start, constructor.end) = (start as Pos, self.end as Pos);
        self.strict = strict;
        Ok(Class { name, parent, constructor: Rc::new(constructor), members, fields, scope: self.close() })
    }

    /// The scope on top becomes a function that sets something up.
    fn initializer(&mut self, start: usize, body: Vec<Stmt>) -> Res<Rc<Func>> {
        let shape = Shape { name: n::empty, start, params: Vec::new(), rest: None, body, is_async: false, is_generator: false, strict: true };
        Ok(Rc::new(self.close_function(FuncKind::Method, shape)?))
    }

    fn usual_constructor(&mut self, start: usize, derived: bool) -> Res<Rc<Func>> {
        self.scopes.push(Open::new(true));
        let mut body = Vec::new();
        let mut rest = None;
        if derived {
            self.scopes.last_mut().unwrap().add(n::raw, VarKind::Param);
            rest = Some(Pattern::Var(n::raw, start as Pos));
            body.push(Stmt::Expr(Expr::SuperCall(vec![Item::Spread(Expr::Ident(n::raw, start as Pos))], start as Pos), start as Pos));
        }
        let shape = Shape { name: n::empty, start, params: Vec::new(), rest, body, is_async: false, is_generator: false, strict: true };
        let kind = if derived { FuncKind::DerivedConstructor } else { FuncKind::Constructor };
        Ok(Rc::new(self.close_function(kind, shape)?))
    }

    // Expressions

    fn expression(&mut self) -> Res<Expr> {
        let first = self.assignment()?;
        if !self.is(",") {
            return Ok(first);
        }
        let mut list = vec![first];
        while self.eat(",")? {
            list.push(self.assignment()?);
        }
        Ok(Expr::Seq(list))
    }

    fn assignment(&mut self) -> Res<Expr> {
        self.deep()?;
        let start = self.tok.start;
        if let Tok::Name(name) = self.tok.tok {
            if name == n::yield_ && self.in_generator && !self.tok.escaped {
                return self.yield_expression();
            }
            if name == n::async_ && !self.tok.escaped {
                let after = self.peek()?;
                let is_params = after.tok == s("(") && !after.first && self.is_arrow(after.start);
                if is_params {
                    self.next()?;
                    return self.arrow(start, true);
                }
                if let Tok::Name(param) = after.tok {
                    if !after.first && !is_reserved(param) && param != n::in_ && param != n::of {
                        let mut ahead = Scanner { text: self.scan.text, pos: after.end };
                        if ahead.next(self.names)?.tok == s("=>") {
                            self.next()?;
                            return self.arrow(start, true);
                        }
                    }
                }
            }
            if self.is_name() && self.peek()?.tok == s("=>") {
                return self.arrow(start, false);
            }
        } else if self.is("(") && self.is_arrow(start) {
            return self.arrow(start, false);
        }
        let left = self.conditional()?;
        let Tok::Sign(op) = self.tok.tok else { return Ok(left) };
        if op == sign("=") {
            let pattern = self.pattern(left, start)?;
            self.next()?;
            return Ok(Expr::Assign(Box::new(pattern), Box::new(self.assignment()?)));
        }
        let logical = [("&&=", Logical::And), ("||=", Logical::Or), ("??=", Logical::Nullish)].into_iter().find(|(t, _)| sign(t) == op);
        let binary = [
            ("+=", Binary::Add), ("-=", Binary::Sub), ("*=", Binary::Mul), ("/=", Binary::Div), ("%=", Binary::Rem), ("**=", Binary::Pow), ("<<=", Binary::Shl),
            (">>=", Binary::Shr), (">>>=", Binary::UShr), ("&=", Binary::And), ("|=", Binary::Or), ("^=", Binary::Xor),
        ]
        .into_iter()
        .find(|(t, _)| sign(t) == op);
        if logical.is_none() && binary.is_none() {
            return Ok(left);
        }
        self.check_place(&left, start)?;
        self.next()?;
        let right = Box::new(self.assignment()?);
        Ok(match (logical, binary) {
            (Some((_, op)), _) => Expr::AssignLogical(Box::new(left), op, right),
            (_, Some((_, op))) => Expr::AssignOp(Box::new(left), op, right),
            _ => unreachable!(),
        })
    }

    fn check_place(&self, e: &Expr, at: usize) -> Res<()> {
        match e {
            Expr::Ident(..) | Expr::Member(_, _, _, false) | Expr::Index(_, _, _, false) | Expr::Private(_, _, _, false) | Expr::SuperMember(..) => Ok(()),
            _ => fail("this can't be assigned to", at),
        }
    }

    fn yield_expression(&mut self) -> Res<Expr> {
        self.next()?;
        if self.tok.first {
            return Ok(Expr::Yield(None));
        }
        if self.eat("*")? {
            return Ok(Expr::YieldAll(Box::new(self.assignment()?)));
        }
        let ends = match &self.tok.tok {
            Tok::End => true,
            Tok::Sign(c) => [sign(")"), sign("]"), sign("}"), sign(","), sign(";"), sign(":")].contains(c),
            Tok::Name(name) => *name == n::in_ || *name == n::of,
            _ => false,
        };
        Ok(Expr::Yield(if ends { None } else { Some(Box::new(self.assignment()?)) }))
    }

    fn conditional(&mut self) -> Res<Expr> {
        let test = self.binary(0)?;
        if !self.eat("?")? {
            return Ok(test);
        }
        let yes = self.with_in()?;
        self.expect(":")?;
        let no = self.assignment()?;
        Ok(Expr::Cond(Box::new(test), Box::new(yes), Box::new(no)))
    }

    /// The operator here, and how strongly it binds.
    fn operator(&self) -> Option<(u8, Result<Binary, Logical>)> {
        const TABLE: [(u32, u8, Result<Binary, Logical>); 23] = [
            (sign("??"), 1, Err(Logical::Nullish)), (sign("||"), 2, Err(Logical::Or)), (sign("&&"), 3, Err(Logical::And)), (sign("|"), 4, Ok(Binary::Or)),
            (sign("^"), 5, Ok(Binary::Xor)), (sign("&"), 6, Ok(Binary::And)), (sign("=="), 7, Ok(Binary::Eq)), (sign("!="), 7, Ok(Binary::Ne)),
            (sign("==="), 7, Ok(Binary::StrictEq)), (sign("!=="), 7, Ok(Binary::StrictNe)), (sign("<"), 8, Ok(Binary::Lt)), (sign(">"), 8, Ok(Binary::Gt)),
            (sign("<="), 8, Ok(Binary::Le)), (sign(">="), 8, Ok(Binary::Ge)), (sign("<<"), 9, Ok(Binary::Shl)), (sign(">>"), 9, Ok(Binary::Shr)),
            (sign(">>>"), 9, Ok(Binary::UShr)), (sign("+"), 10, Ok(Binary::Add)), (sign("-"), 10, Ok(Binary::Sub)), (sign("*"), 11, Ok(Binary::Mul)),
            (sign("/"), 11, Ok(Binary::Div)), (sign("%"), 11, Ok(Binary::Rem)), (sign("**"), 12, Ok(Binary::Pow)),
        ];
        match self.tok.tok {
            Tok::Sign(c) => TABLE.iter().find(|(t, ..)| *t == c).map(|(_, strength, op)| (*strength, *op)),
            Tok::Name(n::instanceof) if !self.tok.escaped => Some((8, Ok(Binary::InstanceOf))),
            Tok::Name(n::in_) if !self.no_in && !self.tok.escaped => Some((8, Ok(Binary::In))),
            _ => None,
        }
    }

    fn binary(&mut self, least: u8) -> Res<Expr> {
        let mut left = if let Tok::Private(key) = self.tok.tok {
            self.next()?;
            if !self.eat_word(n::in_)? {
                return self.unexpected();
            }
            self.uses(key);
            Expr::PrivateIn(key, Box::new(self.binary(9)?))
        } else {
            self.unary()?
        };
        let mut count = 0;
        while let Some((strength, op)) = self.operator().filter(|(strength, _)| *strength > least) {
            count += 1;
            if count > MAX_CHAIN {
                return fail("the expression is too long", self.tok.start);
            }
            self.next()?;
            // `2 ** 3 ** 2` goes from right to left.
            let right = Box::new(self.binary(if op == Ok(Binary::Pow) { strength - 1 } else { strength })?);
            left = match op {
                Ok(op) => Expr::Binary(op, Box::new(left), right),
                Err(op) => Expr::Logical(op, Box::new(left), right),
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Res<Expr> {
        self.deep()?;
        let start = self.tok.start;
        let op = match self.tok.tok {
            Tok::Sign(c) if c == sign("!") => Unary::Not,
            Tok::Sign(c) if c == sign("-") => Unary::Minus,
            Tok::Sign(c) if c == sign("+") => Unary::Plus,
            Tok::Sign(c) if c == sign("~") => Unary::BitNot,
            Tok::Sign(c) if c == sign("++") || c == sign("--") => {
                self.next()?;
                let target = self.unary()?;
                self.check_place(&target, start)?;
                return Ok(Expr::Update(Box::new(target), c == sign("++"), true));
            }
            Tok::Name(n::type_of) if !self.tok.escaped => Unary::TypeOf,
            Tok::Name(n::void) if !self.tok.escaped => Unary::Void,
            Tok::Name(n::delete) if !self.tok.escaped => Unary::Delete,
            Tok::Name(n::await_) if self.in_async && !self.tok.escaped => {
                self.next()?;
                self.waits |= !self.in_function;
                return Ok(Expr::Await(Box::new(self.unary()?)));
            }
            _ => {
                let e = self.left_hand()?;
                if (self.is("++") || self.is("--")) && !self.tok.first {
                    self.check_place(&e, start)?;
                    let up = self.is("++");
                    self.next()?;
                    return Ok(Expr::Update(Box::new(e), up, false));
                }
                return Ok(e);
            }
        };
        self.next()?;
        let value = self.unary()?;
        Ok(match (op, value) {
            (Unary::Minus, Expr::Num(n)) => Expr::Num(-n),
            (op, value) => Expr::Unary(op, Box::new(value)),
        })
    }

    fn arguments(&mut self) -> Res<Vec<Item>> {
        let before = std::mem::take(&mut self.no_in);
        self.expect("(")?;
        let mut list = Vec::new();
        while !self.is(")") {
            list.push(if self.eat("...")? { Item::Spread(self.assignment()?) } else { Item::One(self.assignment()?) });
            if !self.eat(",")? {
                break;
            }
        }
        self.expect(")")?;
        self.no_in = before;
        Ok(list)
    }

    fn new_expression(&mut self) -> Res<Expr> {
        let pos = self.tok.start as Pos;
        self.next()?;
        if self.eat(".")? {
            if !self.eat_word(n::target)? {
                return self.unexpected();
            }
            self.uses(n::new_target);
            return Ok(Expr::NewTarget);
        }
        let callee = if self.is_word(n::new) {
            self.deep()?;
            self.new_expression()?
        } else {
            self.primary()?
        };
        let callee = self.members(callee, false)?;
        let args = if self.is("(") { self.arguments()? } else { Vec::new() };
        Ok(Expr::New(Box::new(callee), args, pos))
    }

    fn left_hand(&mut self) -> Res<Expr> {
        let first = if self.is_word(n::new) { self.new_expression()? } else { self.primary()? };
        self.members(first, true)
    }

    /// Everything that follows a value: `.a`, `[b]`, `(c)` and templates.
    fn members(&mut self, mut e: Expr, calls: bool) -> Res<Expr> {
        let mut chain = false;
        for count in 0.. {
            if count > MAX_CHAIN {
                return fail("the expression is too long", self.tok.start);
            }
            let pos = self.tok.start as Pos;
            let optional = calls && self.is("?.");
            if optional {
                self.next()?;
                chain = true;
                if self.is("(") {
                    e = Expr::Call(Box::new(e), self.arguments()?, pos, true);
                    continue;
                }
            }
            if self.is("[") {
                let before = std::mem::take(&mut self.no_in);
                self.next()?;
                let key = self.expression()?;
                self.expect("]")?;
                self.no_in = before;
                e = match key {
                    Expr::Str(text) => Expr::Member(Box::new(e), self.names.key(&text), pos, optional),
                    key => Expr::Index(Box::new(e), Box::new(key), pos, optional),
                };
            } else if optional || self.eat(".")? {
                if let Tok::Private(key) = self.tok.tok {
                    self.next()?;
                    self.uses(key);
                    e = Expr::Private(Box::new(e), key, pos, optional);
                } else {
                    let pos = self.tok.start as Pos;
                    e = Expr::Member(Box::new(e), self.word()?, pos, optional);
                }
            } else if calls && self.is("(") {
                e = Expr::Call(Box::new(e), self.arguments()?, pos, false);
            } else if matches!(self.tok.tok, Tok::Template(..)) {
                let (parts, values) = self.template()?;
                e = Expr::Tagged(Box::new(e), parts, values, pos);
            } else {
                break;
            }
        }
        Ok(if chain { Expr::Chain(Box::new(e)) } else { e })
    }

    #[allow(clippy::type_complexity)]
    fn template(&mut self) -> Res<(Vec<(Option<JsStr>, JsStr)>, Vec<Expr>)> {
        let before = std::mem::take(&mut self.no_in);
        let mut parts = Vec::new();
        let mut values = Vec::new();
        loop {
            let Tok::Template(cooked, raw, last) = self.tok.tok.clone() else { return self.unexpected() };
            parts.push((cooked, raw));
            self.next()?;
            if last {
                self.no_in = before;
                return Ok((parts, values));
            }
            values.push(self.expression()?);
            if !self.is("}") {
                return self.unexpected();
            }
            self.scan.pos = self.tok.end;
            let start = self.tok.start;
            self.tok = Token { tok: self.scan.template()?, start, end: self.scan.pos, first: false, escaped: false };
        }
    }

    fn primary(&mut self) -> Res<Expr> {
        self.deep()?;
        let start = self.tok.start;
        let pos = start as Pos;
        match self.tok.tok.clone() {
            Tok::Num(value) => {
                self.next()?;
                Ok(Expr::Num(value))
            }
            Tok::Big(digits) => {
                self.next()?;
                Ok(Expr::Big(digits))
            }
            Tok::Str(text) => {
                self.next()?;
                Ok(Expr::Str(text))
            }
            Tok::Template(..) => {
                let (parts, values) = self.template()?;
                let mut texts = Vec::new();
                for (cooked, _) in parts {
                    let Some(text) = cooked else { return fail("this escape has no meaning", start) };
                    texts.push(text);
                }
                Ok(if values.is_empty() { Expr::Str(texts.remove(0)) } else { Expr::Template(texts, values) })
            }
            Tok::Sign(c) if c == sign("(") => {
                let before = std::mem::take(&mut self.no_in);
                let e = self.in_brackets()?;
                self.no_in = before;
                Ok(e)
            }
            Tok::Sign(c) if c == sign("[") => {
                let before = std::mem::take(&mut self.no_in);
                self.next()?;
                let mut items = Vec::new();
                while !self.is("]") {
                    if self.eat(",")? {
                        items.push(Item::Hole);
                        continue;
                    }
                    items.push(if self.eat("...")? { Item::Spread(self.assignment()?) } else { Item::One(self.assignment()?) });
                    if !self.is("]") {
                        self.expect(",")?;
                    }
                }
                self.next()?;
                self.no_in = before;
                Ok(Expr::Array(items))
            }
            Tok::Sign(c) if c == sign("{") => {
                let before = std::mem::take(&mut self.no_in);
                let e = self.object()?;
                self.no_in = before;
                Ok(e)
            }
            Tok::Sign(c) if c == sign("/") || c == sign("/=") => {
                let (pattern, flags) = self.scan.regex(start)?;
                self.tok.end = self.scan.pos;
                self.next()?;
                Ok(Expr::Regex(pattern, flags))
            }
            Tok::Sign(c) if c == sign("@") => fail("decorators are not supported", start),
            Tok::Name(name) if !self.tok.escaped => {
                match name {
                    n::function => return self.function_expression(start, false),
                    n::async_ => {
                        let after = self.peek()?;
                        if after.tok == Tok::Name(n::function) && !after.first {
                            self.next()?;
                            return self.function_expression(start, true);
                        }
                    }
                    n::class => return Ok(Expr::Class(Box::new(self.class(false)?))),
                    n::this_ => {
                        self.next()?;
                        self.uses(n::this);
                        return Ok(Expr::This);
                    }
                    n::null | n::true_ | n::false_ => {
                        self.next()?;
                        return Ok(if name == n::null { Expr::Null } else { Expr::Bool(name == n::true_) });
                    }
                    n::new => return self.new_expression(),
                    n::super_ => return self.super_expression(),
                    n::import => {
                        self.next()?;
                        if self.eat(".")? {
                            if !self.eat_word(n::meta)? || !self.is_module {
                                return self.unexpected();
                            }
                            return Ok(Expr::ImportMeta);
                        }
                        self.expect("(")?;
                        let what = self.assignment()?;
                        if self.eat(",")? && !self.is(")") {
                            self.assignment()?;
                            self.eat(",")?;
                        }
                        self.expect(")")?;
                        return Ok(Expr::Import(Box::new(what), pos));
                    }
                    _ => {}
                }
                let (name, pos) = self.name()?;
                self.uses(name);
                Ok(if name == n::undefined { Expr::Undefined } else { Expr::Ident(name, pos) })
            }
            Tok::Name(_) => {
                let (name, pos) = self.name()?;
                self.uses(name);
                Ok(Expr::Ident(name, pos))
            }
            _ => self.unexpected(),
        }
    }

    fn super_expression(&mut self) -> Res<Expr> {
        let pos = self.tok.start as Pos;
        self.next()?;
        self.uses(n::this);
        if self.is("(") {
            self.uses(n::func);
            self.uses(n::new_target);
            return Ok(Expr::SuperCall(self.arguments()?, pos));
        }
        let key = if self.eat("[")? {
            let key = self.expression()?;
            self.expect("]")?;
            key
        } else {
            self.expect(".")?;
            let name = self.word()?;
            Expr::Str(self.names.text(name))
        };
        Ok(Expr::SuperMember(Box::new(key), pos))
    }

    fn property_name(&mut self) -> Res<Name> {
        let name = match self.tok.tok.clone() {
            Tok::Name(key) => Name::Fixed(key),
            Tok::Str(text) => Name::Fixed(self.names.key(&text)),
            Tok::Num(value) => Name::Fixed(self.names.of(&crate::number::to_text(value))),
            Tok::Big(digits) => Name::Fixed(self.names.of(&digits)),
            Tok::Sign(c) if c == sign("[") => {
                self.next()?;
                let key = self.with_in()?;
                self.expect("]")?;
                return Ok(Name::Computed(key));
            }
            _ => return self.unexpected(),
        };
        self.next()?;
        Ok(name)
    }

    fn object(&mut self) -> Res<Expr> {
        self.expect("{")?;
        let mut props = Vec::new();
        while !self.is("}") {
            props.push(self.property()?);
            if !self.is("}") {
                self.expect(",")?;
            }
        }
        self.next()?;
        Ok(Expr::Object(props))
    }

    fn property(&mut self) -> Res<Prop> {
        if self.eat("...")? {
            return Ok(Prop::Spread(self.assignment()?));
        }
        let start = self.tok.start;
        let ends = |t: &Tok| matches!(t, Tok::Sign(c) if [sign("("), sign(":"), sign(","), sign("}"), sign("=")].contains(c));
        let mut role = Role::Value;
        let mut is_async = false;
        if self.is_word(n::async_) {
            let after = self.peek()?;
            if !ends(&after.tok) && !after.first {
                self.next()?;
                is_async = true;
            }
        }
        let is_generator = self.eat("*")?;
        if !is_async && !is_generator {
            for (word, r) in [(n::get, Role::Get), (n::set, Role::Set)] {
                if role == Role::Value && self.is_word(word) && !ends(&self.peek()?.tok) {
                    self.next()?;
                    role = r;
                }
            }
        }
        let is_name = self.is_name();
        let name = self.property_name()?;
        if self.is("(") {
            let key = if let Name::Fixed(key) = name { Some(key) } else { None };
            let func = self.function(FuncKind::Method, key, false, start, is_async, is_generator)?;
            return Ok(Prop::Named(name, if role == Role::Value { Role::Method } else { role }, Expr::Func(func)));
        }
        if role != Role::Value || is_async || is_generator {
            return self.unexpected();
        }
        if self.eat(":")? {
            return Ok(Prop::Named(name, Role::Value, self.assignment()?));
        }
        let Name::Fixed(key) = name else { return self.unexpected() };
        if !is_name {
            return self.unexpected();
        }
        self.uses(key);
        if self.eat("=")? {
            let default = Box::new(self.assignment()?);
            return Ok(Prop::Named(Name::Fixed(key), Role::Value, Expr::Cover(key, default)));
        }
        let value = if key == n::undefined { Expr::Undefined } else { Expr::Ident(key, start as Pos) };
        Ok(Prop::Named(Name::Fixed(key), Role::Value, value))
    }
}
