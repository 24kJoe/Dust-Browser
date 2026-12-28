//! Compiles the tree of a function to steps.

use std::cell::Cell;
use std::rc::Rc;

use crate::ast::*;
use crate::big::Big;
use crate::code::{Capture, Code, Const, From, Op, Part};
use crate::names::{Key, QuickMap, n};
use crate::parse::stack_place;
use crate::scan::{SyntaxError, fail};

type Res<T> = Result<T, SyntaxError>;

const STACK: usize = 400 * 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Local(u16),
    Cell(u16),
    Up(u32),
    Global,
}

#[derive(Clone, Copy, Debug)]
struct Found {
    place: Place,
    kind: VarKind,
    /// It surely has a value here.
    ready: bool,
}

struct Known {
    name: Key,
    found: Found,
}

/// The variables of one block. Bundled scripts have thousands of them in one.
struct Block {
    list: Vec<Known>,
    /// Where each is in the list, if that is long.
    places: QuickMap<Key, u32>,
}

const LONG: usize = 16;

impl std::convert::From<Vec<Known>> for Block {
    fn from(list: Vec<Known>) -> Self {
        let mut places = QuickMap::default();
        if list.len() > LONG {
            places.extend(list.iter().enumerate().map(|(i, k)| (k.name, i as u32)));
        }
        Self { list, places }
    }
}

impl Block {
    fn find(&self, name: Key) -> Option<usize> {
        if self.list.len() > LONG { self.places.get(&name).map(|&i| i as usize) } else { self.list.iter().rposition(|k| k.name == name) }
    }
}

/// What `break`, `continue` and `return` have to get out of.
enum Level {
    Loop { labels: Vec<Key>, breaks: Vec<usize>, continues: Vec<usize> },
    /// Something with a label, or a `switch`.
    Block { labels: Vec<Key>, breaks: Vec<usize>, plain: bool },
    Iterator { slot: u16, waits: bool },
    Try,
    Finally { kind: u16, exits: Vec<Exit>, jumps: Vec<usize> },
}

#[derive(Clone, Copy, PartialEq)]
enum Exit {
    Break(usize),
    Continue(usize),
    Return,
}

struct Gen<'a> {
    func: &'a Func,
    code: Code,
    scopes: Vec<Block>,
    captures: &'a [(Key, Capture)],
    /// Where each is among them, if they are many.
    capture_places: QuickMap<Key, u32>,
    levels: Vec<Level>,
    labels: Vec<Key>,
    withs: Vec<(u16, usize)>,
    free_slots: Vec<u16>,
    result: Option<u16>,
    returned: Option<u16>,
    base: usize,
}

/// The code of a function; compiled the first time.
pub fn code_of(func: &Func) -> Res<Rc<Code>> {
    if let Some(code) = func.code.get() {
        return Ok(code.clone());
    }
    let mut g = Gen {
        func,
        code: Code { strict: func.strict, params: func.params.len(), ..Code::default() },
        scopes: Vec::new(),
        captures: func.captures.get().map_or(&[], |c| c.as_slice()),
        capture_places: QuickMap::default(),
        levels: Vec::new(),
        labels: Vec::new(),
        withs: Vec::new(),
        free_slots: Vec::new(),
        result: None,
        returned: None,
        base: stack_place(),
    };
    if g.captures.len() > LONG {
        g.capture_places.extend(g.captures.iter().enumerate().rev().map(|(i, (name, _))| (*name, i as u32)));
    }
    g.function()?;
    g.code.shorten();
    g.code.hints = vec![Cell::new(0); g.code.ops.len()];
    let code = Rc::new(g.code);
    let _ = func.code.set(code.clone());
    Ok(code)
}

fn part(role: Role) -> Part {
    match role {
        Role::Value => Part::Value,
        Role::Method => Part::Method,
        Role::Get => Part::Get,
        Role::Set => Part::Set,
    }
}

/// Functions and classes that take the name of what they are assigned to.
fn is_anonymous(e: &Expr) -> bool {
    match e {
        Expr::Func(f) => f.name == n::empty,
        Expr::Class(c) => c.name.is_none(),
        _ => false,
    }
}

impl Gen<'_> {
    // Helpers

    fn emit(&mut self, op: Op) -> usize {
        self.code.ops.push(op);
        self.code.ops.len() - 1
    }

    fn here(&self) -> u32 {
        self.code.ops.len() as u32
    }

    fn at(&mut self, pos: Pos) {
        let here = self.here();
        self.code.places.push((here, pos));
    }

    fn deep(&self) -> Res<()> {
        if self.base.abs_diff(stack_place()) > STACK { fail("the code is nested too deeply", self.func.start as usize) } else { Ok(()) }
    }

    /// Lets a jump lead to here.
    fn land(&mut self, jump: usize) {
        let here = self.here();
        let op = &mut self.code.ops[jump];
        match op {
            Op::Jump(t) | Op::JumpIf(t) | Op::JumpIfNot(t) | Op::JumpAnd(t) | Op::JumpOr(t) | Op::JumpNullish(t) | Op::JumpDefined(t)
            | Op::JumpNotNullish(t) | Op::PushTry(t) | Op::Next(_, t) | Op::Unpack(_, t) | Op::Resume(t) => *t = here,
            other => unreachable!("{other:?} is no jump"),
        }
    }

    fn land_all(&mut self, jumps: Vec<usize>) {
        jumps.into_iter().for_each(|j| self.land(j));
    }

    fn slot(&mut self) -> Res<u16> {
        if let Some(slot) = self.free_slots.pop() {
            return Ok(slot);
        }
        let slot = self.code.locals;
        self.code.locals += 1;
        u16::try_from(slot).or_else(|_| fail("the function has too many variables", self.func.start as usize))
    }

    fn free(&mut self, slot: u16) {
        self.free_slots.push(slot);
    }

    fn constant(&mut self, c: Const) -> u32 {
        self.code.constants.push(c);
        self.code.constants.len() as u32 - 1
    }

    fn text(&mut self, text: &crate::string::JsStr) {
        let c = self.constant(Const::Str(text.clone()));
        self.emit(Op::Const(c));
    }

    fn number(&mut self, value: f64) {
        if value as i32 as f64 == value && !(value == 0.0 && value.is_sign_negative()) {
            self.emit(Op::Int(value as i32));
        } else {
            let c = self.constant(Const::Num(value));
            self.emit(Op::Const(c));
        }
    }

    // Variables

    fn find(&self, name: Key) -> (Found, usize) {
        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            if let Some(at) = scope.find(name) {
                return (scope.list[at].found, depth + 1);
            }
        }
        let capture = if self.captures.len() > LONG { self.capture_places.get(&name).map(|&i| i as usize) } else { self.captures.iter().position(|(k, _)| *k == name) };
        if let Some(i) = capture {
            let c = self.captures[i].1;
            let kind = if c.is_const { VarKind::Const } else { VarKind::Let };
            return (Found { place: Place::Up(i as u32), kind, ready: !c.checked }, 0);
        }
        (Found { place: Place::Global, kind: VarKind::Var, ready: true }, 0)
    }

    fn get(&mut self, name: Key, pos: Pos) {
        let (found, depth) = self.find(name);
        let withs: Vec<u16> = self.withs.iter().rev().filter(|(_, d)| depth <= *d).map(|(s, _)| *s).collect();
        let mut ends = Vec::new();
        for slot in withs {
            self.emit(Op::WithHas(slot, name));
            let no = self.emit(Op::JumpIfNot(0));
            self.emit(Op::Get(slot));
            self.emit(Op::GetProp(name));
            ends.push(self.emit(Op::Jump(0)));
            self.land(no);
        }
        if !found.ready || found.place == Place::Global {
            self.at(pos);
        }
        self.emit(match (found.place, found.ready) {
            (Place::Local(s), true) => Op::Get(s),
            (Place::Local(s), false) => Op::GetChecked(s),
            (Place::Cell(s), true) => Op::GetCell(s),
            (Place::Cell(s), false) => Op::GetCellChecked(s),
            (Place::Up(i), true) => Op::GetUp(i),
            (Place::Up(i), false) => Op::GetUpChecked(i),
            (Place::Global, _) => Op::GetGlobal(name),
        });
        self.land_all(ends);
    }

    /// Takes a value from the stack.
    fn set(&mut self, name: Key, pos: Pos) {
        let (found, depth) = self.find(name);
        let withs: Vec<u16> = self.withs.iter().rev().filter(|(_, d)| depth <= *d).map(|(s, _)| *s).collect();
        let mut ends = Vec::new();
        for slot in withs {
            self.emit(Op::WithHas(slot, name));
            let no = self.emit(Op::JumpIfNot(0));
            self.emit(Op::Get(slot));
            self.emit(Op::Swap);
            self.emit(Op::SetProp(name));
            self.emit(Op::Pop);
            ends.push(self.emit(Op::Jump(0)));
            self.land(no);
        }
        self.at(pos);
        match found.kind {
            VarKind::Const => drop(self.emit(Op::ThrowConst(name))),
            // Assigning to the name of a function inside it does nothing.
            VarKind::Own => drop(self.emit(if self.func.strict { Op::ThrowConst(name) } else { Op::Pop })),
            _ => {
                self.emit(match (found.place, found.ready) {
                    (Place::Local(s), _) => Op::Set(s),
                    (Place::Cell(s), true) => Op::SetCell(s),
                    (Place::Cell(s), false) => Op::SetCellChecked(s),
                    (Place::Up(i), true) => Op::SetUp(i),
                    (Place::Up(i), false) => Op::SetUpChecked(i),
                    (Place::Global, _) => Op::SetGlobal(name),
                });
            }
        }
        self.land_all(ends);
    }

    /// Gives a variable its first value, taken from the stack.
    fn init(&mut self, name: Key) {
        let (found, _) = self.find(name);
        self.emit(match found.place {
            Place::Local(s) => Op::Set(s),
            Place::Cell(s) => Op::SetCell(s),
            Place::Up(i) => Op::SetUp(i),
            Place::Global if self.func.kind == FuncKind::Script && self.is_lexical(name) => Op::InitLexical(name),
            Place::Global => Op::SetGlobal(name),
        });
        self.ready(name);
    }

    fn is_lexical(&self, name: Key) -> bool {
        self.func.scope.vars.iter().any(|v| v.name == name && v.kind != VarKind::Var)
    }

    fn ready(&mut self, name: Key) {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(at) = scope.find(name) {
                scope.list[at].found.ready = true;
                return;
            }
        }
    }

    /// Makes room for the variables of a block, and puts its functions there.
    fn open(&mut self, scope: &Scope) -> Res<()> {
        let mut known = Vec::with_capacity(scope.vars.len());
        for v in &scope.vars {
            let slot = self.slot()?;
            let place = if v.captured {
                self.emit(Op::NewCell(slot));
                Place::Cell(slot)
            } else {
                Place::Local(slot)
            };
            // Without functions that could look too early, the order of the text is enough.
            known.push(Known { name: v.name, found: Found { place, kind: v.kind, ready: !v.captured } });
        }
        self.scopes.push(known.into());
        self.functions(scope)
    }

    fn functions(&mut self, scope: &Scope) -> Res<()> {
        for f in &scope.functions {
            self.closure(f);
            self.init(f.name);
        }
        Ok(())
    }

    fn shut(&mut self) {
        for k in self.scopes.pop().unwrap().list {
            if let Place::Local(s) | Place::Cell(s) = k.found.place {
                self.free(s);
            }
        }
    }

    // Functions

    fn closure(&mut self, f: &Rc<Func>) {
        let captures = f.free.iter().filter_map(|&name| {
            let (found, _) = self.find(name);
            let from = match found.place {
                Place::Cell(s) => From::Cell(s),
                Place::Up(i) => From::Up(i),
                // Not marked as shared, so nothing inside really uses it.
                Place::Local(_) | Place::Global => return None,
            };
            // Calls may come at any time, so only variables that always have a value need no check.
            let checked = matches!(found.kind, VarKind::Let | VarKind::Const | VarKind::Class) && !found.ready;
            Some((name, Capture { from, is_const: matches!(found.kind, VarKind::Const), checked }))
        });
        let captures = captures.collect();
        let _ = f.captures.set(captures);
        self.code.functions.push(f.clone());
        let index = self.code.functions.len() as u32 - 1;
        self.emit(Op::Closure(index));
    }

    fn function(&mut self) -> Res<()> {
        let func = self.func;
        match func.kind {
            FuncKind::Script => {
                self.scopes.push(Vec::new().into());
                for v in &func.scope.vars {
                    self.emit(match v.kind {
                        VarKind::Var => Op::DeclareVar(v.name),
                        VarKind::Const | VarKind::Class => Op::DeclareConst(v.name),
                        _ => Op::DeclareLexical(v.name),
                    });
                }
                self.result = Some(self.slot()?);
                self.functions(&func.scope)?;
            }
            FuncKind::Module => {
                // The variables were made when the modules were linked.
                let imports = self.captures.len() as u32;
                let known = func.scope.vars.iter().enumerate().map(|(i, v)| {
                    let ready = v.kind == VarKind::Var;
                    Known { name: v.name, found: Found { place: Place::Up(imports + i as u32), kind: v.kind, ready } }
                });
                let known: Vec<Known> = known.collect();
                self.scopes.push(known.into());
                self.functions(&func.scope)?;
            }
            _ => self.enter()?,
        }
        for s in &func.body {
            self.statement(s)?;
        }
        match (func.kind, self.result) {
            (FuncKind::DerivedConstructor, _) => {
                self.emit(Op::Undefined);
                self.leave();
            }
            (_, Some(slot)) => {
                self.emit(Op::Get(slot));
                self.emit(Op::Return);
            }
            _ => {
                self.emit(Op::Undefined);
                self.emit(Op::Return);
            }
        }
        Ok(())
    }

    fn enter(&mut self) -> Res<()> {
        let func = self.func;
        let count = func.params.len();
        // Arguments lie where the first variables are.
        self.code.locals = count;
        self.code.needs_arguments = func.uses_arguments || func.rest.is_some();
        let simple: Vec<Option<Key>> = func.params.iter().map(|p| if let (Pattern::Var(name, _), true) = (&p.pattern, func.is_simple()) { Some(*name) } else { None }).collect();
        let mut known = Vec::new();
        for v in &func.scope.vars {
            // The last one counts when several have the same name.
            let own = simple.iter().rposition(|p| *p == Some(v.name));
            let slot = match own {
                Some(at) => at as u16,
                None => self.slot()?,
            };
            let place = if v.captured {
                self.emit(match (own, v.kind) {
                    (Some(_), _) => Op::WrapCell(slot),
                    // Undefined from the start, unlike others.
                    (None, VarKind::Var | VarKind::Param) => Op::WrapCell(slot),
                    _ => Op::NewCell(slot),
                });
                Place::Cell(slot)
            } else {
                Place::Local(slot)
            };
            let ready = match v.kind {
                VarKind::Var | VarKind::Param | VarKind::Own => true,
                // "this" before `super()`.
                _ if v.name == n::this => func.kind != FuncKind::DerivedConstructor,
                _ => !v.captured,
            };
            if v.name == n::this && !v.captured {
                // It may be missing, which is something else than undefined.
                self.emit(Op::NewCell(slot));
                known.push(Known { name: v.name, found: Found { place: Place::Cell(slot), kind: v.kind, ready } });
                continue;
            }
            known.push(Known { name: v.name, found: Found { place, kind: v.kind, ready } });
        }
        self.scopes.push(known.into());
        for (name, op) in [(n::this, Op::This), (n::new_target, Op::NewTarget), (n::func, Op::Func)] {
            let is_own = self.scopes[0].find(name).is_some();
            if is_own && !(name == n::this && func.kind == FuncKind::DerivedConstructor) {
                self.emit(op);
                self.init(name);
            }
        }
        if let Some(own) = func.scope.vars.iter().find(|v| v.kind == VarKind::Own) {
            self.emit(Op::Func);
            self.init(own.name);
        }
        if func.uses_arguments {
            self.emit(Op::Arguments);
            self.init(n::arguments);
        }
        if !func.is_simple() {
            for (i, p) in func.params.iter().enumerate() {
                self.emit(Op::Get(i as u16));
                self.assign_target(p, true)?;
            }
            if let Some(rest) = &func.rest {
                self.emit(Op::RestArguments(count as u32));
                self.assign(rest, true)?;
            }
        }
        if func.kind == FuncKind::Constructor {
            self.emit(Op::Func);
            self.emit(Op::This);
            self.emit(Op::InitFields);
        }
        self.functions(&func.scope)
    }

    /// Returns the value on the stack.
    fn leave(&mut self) {
        if self.func.kind == FuncKind::DerivedConstructor {
            match self.find(n::this).0.place {
                Place::Cell(s) => drop(self.emit(Op::GetCell(s))),
                _ => drop(self.emit(Op::Undefined)),
            }
            self.emit(Op::PickThis);
        }
        self.emit(Op::Return);
    }

    /// Goes out of everything between here and where a jump leads.
    fn exit(&mut self, exit: Exit) -> Res<()> {
        self.exit_from(exit, self.levels.len())
    }

    fn exit_from(&mut self, exit: Exit, from: usize) -> Res<()> {
        for at in (0..from).rev() {
            if exit == Exit::Break(at) || exit == Exit::Continue(at) {
                let jump = self.emit(Op::Jump(0));
                match (&mut self.levels[at], exit) {
                    (Level::Loop { continues, .. }, Exit::Continue(_)) => continues.push(jump),
                    (Level::Loop { breaks, .. } | Level::Block { breaks, .. }, _) => breaks.push(jump),
                    _ => unreachable!("only loops and blocks are left by name"),
                }
                return Ok(());
            }
            match &self.levels[at] {
                Level::Loop { .. } | Level::Block { .. } => {}
                Level::Try => drop(self.emit(Op::PopTry)),
                &Level::Iterator { slot, waits } => {
                    self.emit(Op::PopTry);
                    self.close_iterator(slot, waits);
                }
                Level::Finally { kind, exits, .. } => {
                    let kind = *kind;
                    let number = exits.len() as i32 + 2;
                    self.emit(Op::PopTry);
                    self.emit(Op::Int(number));
                    self.emit(Op::Set(kind));
                    let jump = self.emit(Op::Jump(0));
                    if let Level::Finally { exits, jumps, .. } = &mut self.levels[at] {
                        exits.push(exit);
                        jumps.push(jump);
                    }
                    return Ok(());
                }
            }
        }
        let slot = self.returned.expect("only returning leaves everything");
        self.emit(Op::Get(slot));
        self.leave();
        Ok(())
    }

    fn close_iterator(&mut self, slot: u16, waits: bool) {
        if waits {
            self.emit(Op::AsyncClose(slot));
            self.emit(Op::Await);
            self.emit(Op::Pop);
        } else {
            self.emit(Op::CloseIterator(slot));
        }
    }

    /// Returns the value on the stack, once all that is around was left properly.
    fn return_value(&mut self) -> Res<()> {
        if self.levels.iter().all(|l| matches!(l, Level::Loop { .. } | Level::Block { .. })) {
            self.leave();
            return Ok(());
        }
        let slot = match self.returned {
            Some(slot) => slot,
            None => {
                let slot = self.slot()?;
                self.returned = Some(slot);
                slot
            }
        };
        self.emit(Op::Set(slot));
        self.exit(Exit::Return)
    }

    // Statements

    fn statement(&mut self, s: &Stmt) -> Res<()> {
        self.deep()?;
        let labels = std::mem::take(&mut self.labels);
        match s {
            Stmt::Empty => {}
            Stmt::Expr(e, pos) => {
                self.at(*pos);
                match self.result {
                    Some(slot) => {
                        self.expr(e)?;
                        self.emit(Op::Set(slot));
                    }
                    None => self.effect(e)?,
                }
            }
            Stmt::Var(kind, list) => {
                for (pattern, value) in list {
                    match (value, pattern) {
                        (Some(value), _) => {
                            self.named(value, pattern)?;
                            self.assign(pattern, *kind != VarKind::Var)?;
                        }
                        (None, Pattern::Var(name, _)) if *kind != VarKind::Var => {
                            self.emit(Op::Undefined);
                            self.init(*name);
                        }
                        _ => {}
                    }
                }
            }
            Stmt::BlockFunction(name) => {
                self.get(*name, self.func.start);
                // The variable outside of the block.
                let inner = self.scopes.pop().unwrap();
                self.set(*name, self.func.start);
                self.scopes.push(inner);
            }
            Stmt::Class(name, class) => {
                self.class(class, *name)?;
                self.init(*name);
            }
            Stmt::Return(value, pos) => {
                self.at(*pos);
                match value {
                    Some(e) => self.expr(e)?,
                    None => drop(self.emit(Op::Undefined)),
                }
                if self.func.is_async && self.func.is_generator {
                    self.emit(Op::Await);
                }
                self.return_value()?;
            }
            Stmt::If(..) => {
                let mut ends = Vec::new();
                let mut s = Some(s);
                while let Some(Stmt::If(test, yes, no)) = s {
                    let skip = self.condition(test, false)?;
                    self.statement(yes)?;
                    if no.is_some() {
                        ends.push(self.emit(Op::Jump(0)));
                    }
                    self.land(skip);
                    s = no.as_deref();
                }
                if let Some(last) = s {
                    self.statement(last)?;
                }
                self.land_all(ends);
            }
            Stmt::Block(scope, body) => {
                self.block_level(&labels);
                self.open(scope)?;
                for s in body {
                    self.statement(s)?;
                }
                self.shut();
                self.end_block(&labels);
            }
            Stmt::Labeled(label, body) => {
                self.labels = labels;
                self.labels.push(*label);
                if matches!(**body, Stmt::Block(..) | Stmt::For(_) | Stmt::ForIn(_) | Stmt::ForOf(_) | Stmt::While(..) | Stmt::DoWhile(..) | Stmt::Labeled(..)) {
                    return self.statement(body);
                }
                let labels = std::mem::take(&mut self.labels);
                self.block_level(&labels);
                self.statement(body)?;
                self.end_block(&labels);
            }
            Stmt::While(test, body) => {
                let start = self.here();
                let end = self.condition(test, false)?;
                self.begin_loop(labels);
                self.statement(body)?;
                self.end_loop_body(start);
                self.emit(Op::Jump(start));
                self.land(end);
                self.end_loop();
            }
            Stmt::DoWhile(body, test) => {
                let start = self.here();
                self.begin_loop(labels);
                self.statement(body)?;
                let here = self.here();
                self.end_loop_body(here);
                let again = self.condition(test, true)?;
                self.retarget(again, start);
                self.end_loop();
            }
            Stmt::For(f) => self.for_loop(f, labels)?,
            Stmt::ForIn(f) => self.for_in(f, labels)?,
            Stmt::ForOf(f) => self.for_of(f, labels)?,
            Stmt::Break(label) => {
                let at = self.levels.iter().rposition(|l| match (l, label) {
                    (Level::Loop { .. }, None) => true,
                    (Level::Block { plain, .. }, None) => *plain,
                    (Level::Loop { labels, .. } | Level::Block { labels, .. }, Some(l)) => labels.contains(l),
                    _ => false,
                });
                match at {
                    Some(at) => self.exit(Exit::Break(at))?,
                    None => return fail("there is nothing to break out of", self.func.start as usize),
                }
            }
            Stmt::Continue(label) => {
                let at = self.levels.iter().rposition(|l| matches!(l, Level::Loop { labels, .. } if label.is_none_or(|l| labels.contains(&l))));
                match at {
                    Some(at) => self.exit(Exit::Continue(at))?,
                    None => return fail("there is no loop to continue", self.func.start as usize),
                }
            }
            Stmt::Throw(e, pos) => {
                self.expr(e)?;
                self.at(*pos);
                self.emit(Op::Throw);
            }
            Stmt::Try(t) => self.try_statement(t)?,
            Stmt::Switch(s) => self.switch(s, labels)?,
            Stmt::With(object, body) => {
                self.expr(object)?;
                self.emit(Op::RequireObject);
                let slot = self.slot()?;
                self.emit(Op::Set(slot));
                self.withs.push((slot, self.scopes.len()));
                self.statement(body)?;
                self.withs.pop();
                self.free(slot);
            }
            Stmt::Field(name, value) => {
                self.emit(Op::This);
                match name {
                    Name::Fixed(key) => {
                        self.field_value(value, Some(*key))?;
                        self.emit(Op::Define(*key));
                    }
                    Name::Computed(e) => {
                        self.expr(e)?;
                        self.field_value(value, None)?;
                        if value.as_ref().is_some_and(is_anonymous) {
                            self.emit(Op::NamedByKey);
                        }
                        self.emit(Op::DefineElem);
                    }
                    Name::Private(key) => {
                        self.get(*key, self.func.start);
                        self.field_value(value, Some(*key))?;
                        self.emit(Op::DefinePrivate(Part::Value));
                    }
                }
                self.emit(Op::Pop);
            }
            Stmt::PrivateMethod(key, role, func) => {
                self.emit(Op::This);
                self.get(*key, self.func.start);
                self.closure(func);
                self.emit(Op::DefinePrivate(part(*role)));
                self.emit(Op::Pop);
            }
            Stmt::ExportDefault(e) => {
                self.expr_named(e, n::default)?;
                self.init(n::star);
            }
        }
        Ok(())
    }

    fn field_value(&mut self, value: &Option<Expr>, name: Option<Key>) -> Res<()> {
        match (value, name) {
            (Some(e), Some(name)) => self.expr_named(e, name),
            (Some(e), None) => self.expr(e),
            (None, _) => {
                self.emit(Op::Undefined);
                Ok(())
            }
        }
    }

    fn block_level(&mut self, labels: &[Key]) {
        if !labels.is_empty() {
            self.levels.push(Level::Block { labels: labels.to_vec(), breaks: Vec::new(), plain: false });
        }
    }

    fn end_block(&mut self, labels: &[Key]) {
        if !labels.is_empty() {
            if let Some(Level::Block { breaks, .. }) = self.levels.pop() {
                self.land_all(breaks);
            }
        }
    }

    fn begin_loop(&mut self, labels: Vec<Key>) {
        self.levels.push(Level::Loop { labels, breaks: Vec::new(), continues: Vec::new() });
    }

    fn retarget(&mut self, jump: usize, target: u32) {
        match &mut self.code.ops[jump] {
            Op::Jump(t) | Op::JumpIf(t) | Op::JumpIfNot(t) => *t = target,
            other => unreachable!("{other:?} is no plain jump"),
        }
    }

    fn end_loop_body(&mut self, target: u32) {
        if let Some(Level::Loop { continues, .. }) = self.levels.last_mut() {
            for jump in std::mem::take(continues) {
                self.retarget(jump, target);
            }
        }
    }

    fn end_loop(&mut self) {
        if let Some(Level::Loop { breaks, .. }) = self.levels.pop() {
            self.land_all(breaks);
        }
    }

    /// A jump that is taken when the condition is as wanted.
    fn condition(&mut self, test: &Expr, wanted: bool) -> Res<usize> {
        if let Expr::Unary(Unary::Not, inner) = test {
            return self.condition(inner, !wanted);
        }
        self.expr(test)?;
        Ok(self.emit(if wanted { Op::JumpIf(0) } else { Op::JumpIfNot(0) }))
    }

    /// Every round of a loop has its own variables, if something could tell.
    fn copy_cells(&mut self) {
        let cells: Vec<u16> = self.scopes.last().unwrap().list.iter().filter_map(|k| if let Place::Cell(s) = k.found.place { Some(s) } else { None }).collect();
        cells.into_iter().for_each(|s| _ = self.emit(Op::CopyCell(s)));
    }

    fn for_loop(&mut self, f: &For, labels: Vec<Key>) -> Res<()> {
        self.open(&f.scope)?;
        if let Some(init) = &f.init {
            let result = self.result.take();
            self.statement(init)?;
            self.result = result;
        }
        let start = self.here();
        let end = match &f.test {
            Some(test) => Some(self.condition(test, false)?),
            None => None,
        };
        self.begin_loop(labels);
        self.statement(&f.body)?;
        let next = self.here();
        self.end_loop_body(next);
        self.copy_cells();
        if let Some(update) = &f.update {
            self.effect(update)?;
        }
        self.emit(Op::Jump(start));
        if let Some(end) = end {
            self.land(end);
        }
        self.end_loop();
        self.shut();
        Ok(())
    }

    /// Takes the next value from the stack into the variable of the loop.
    fn loop_variable(&mut self, f: &ForEach) -> Res<()> {
        self.assign(&f.pattern, f.kind.is_some_and(|k| k != VarKind::Var))
    }

    fn for_in(&mut self, f: &ForEach, labels: Vec<Key>) -> Res<()> {
        self.expr(&f.object)?;
        let slot = self.slot()?;
        self.emit(Op::IterateKeys(slot));
        let start = self.here();
        let end = self.emit(Op::Next(slot, 0));
        self.begin_loop(labels);
        self.open(&f.scope)?;
        self.loop_variable(f)?;
        self.statement(&f.body)?;
        self.shut();
        self.end_loop_body(start);
        self.emit(Op::Jump(start));
        self.land(end);
        self.end_loop();
        self.free(slot);
        Ok(())
    }

    fn for_of(&mut self, f: &ForEach, labels: Vec<Key>) -> Res<()> {
        self.expr(&f.object)?;
        self.at(f.pos);
        let slot = self.slot()?;
        self.emit(if f.waits { Op::IterateAsync(slot) } else { Op::Iterate(slot) });
        let handler = self.emit(Op::PushTry(0));
        let start = self.here();
        let done = if f.waits {
            self.emit(Op::AsyncNext(slot));
            self.emit(Op::Await);
            self.emit(Op::Unpack(slot, 0))
        } else {
            self.emit(Op::Next(slot, 0))
        };
        self.levels.push(Level::Iterator { slot, waits: f.waits });
        self.begin_loop(labels);
        self.open(&f.scope)?;
        self.loop_variable(f)?;
        self.statement(&f.body)?;
        self.shut();
        self.end_loop_body(start);
        self.emit(Op::Jump(start));
        let has_breaks = matches!(self.levels.last(), Some(Level::Loop { breaks, .. }) if !breaks.is_empty());
        self.end_loop();
        self.levels.pop();
        let mut ends = Vec::new();
        if has_breaks {
            self.emit(Op::PopTry);
            self.close_iterator(slot, f.waits);
            ends.push(self.emit(Op::Jump(0)));
        }
        self.land(done);
        self.emit(Op::PopTry);
        ends.push(self.emit(Op::Jump(0)));
        self.land(handler);
        self.emit(Op::CloseQuietly(slot));
        self.emit(Op::Throw);
        self.land_all(ends);
        self.free(slot);
        Ok(())
    }

    fn try_statement(&mut self, t: &Try) -> Res<()> {
        let mut around = None;
        if t.finally.is_some() {
            let (kind, value) = (self.slot()?, self.slot()?);
            let handler = self.emit(Op::PushTry(0));
            self.levels.push(Level::Finally { kind, exits: Vec::new(), jumps: Vec::new() });
            around = Some((kind, value, handler));
        }
        if let Some((scope, pattern, body)) = &t.catch {
            let handler = self.emit(Op::PushTry(0));
            self.levels.push(Level::Try);
            self.statement(&t.block)?;
            self.levels.pop();
            self.emit(Op::PopTry);
            let end = self.emit(Op::Jump(0));
            self.land(handler);
            // The error is on the stack, where the variables do not go.
            let error = self.slot()?;
            self.emit(Op::Set(error));
            self.open(scope)?;
            if let Some(pattern) = pattern {
                self.emit(Op::Get(error));
                self.assign(pattern, true)?;
            }
            self.statement(body)?;
            self.shut();
            self.free(error);
            self.land(end);
        } else {
            self.statement(&t.block)?;
        }
        let (Some((kind, value, handler)), Some(finally)) = (around, &t.finally) else { return Ok(()) };
        let Some(Level::Finally { exits, jumps, .. }) = self.levels.pop() else { unreachable!("levels are left in order") };
        self.emit(Op::PopTry);
        self.emit(Op::Int(0));
        self.emit(Op::Set(kind));
        let normal = self.emit(Op::Jump(0));
        self.land(handler);
        self.emit(Op::Set(value));
        self.emit(Op::Int(1));
        self.emit(Op::Set(kind));
        self.land(normal);
        self.land_all(jumps);
        let result = self.result.take();
        self.statement(finally)?;
        self.result = result;
        // Then on with what was going on before.
        let test = |g: &mut Self, number: i32| {
            g.emit(Op::Get(kind));
            g.emit(Op::Int(number));
            g.emit(Op::Binary(Binary::StrictEq));
            g.emit(Op::JumpIfNot(0))
        };
        let no = test(self, 1);
        self.emit(Op::Get(value));
        self.emit(Op::Throw);
        self.land(no);
        for (i, exit) in exits.into_iter().enumerate() {
            let no = test(self, i as i32 + 2);
            self.exit(exit)?;
            self.land(no);
        }
        self.free(kind);
        self.free(value);
        Ok(())
    }

    fn switch(&mut self, s: &Switch, labels: Vec<Key>) -> Res<()> {
        self.expr(&s.value)?;
        let slot = self.slot()?;
        self.emit(Op::Set(slot));
        self.open(&s.scope)?;
        self.levels.push(Level::Block { labels, breaks: Vec::new(), plain: true });
        let mut jumps = Vec::new();
        for (test, _) in &s.cases {
            jumps.push(match test {
                Some(test) => {
                    self.emit(Op::Get(slot));
                    self.expr(test)?;
                    self.emit(Op::Binary(Binary::StrictEq));
                    Some(self.emit(Op::JumpIf(0)))
                }
                None => None,
            });
        }
        let none = self.emit(Op::Jump(0));
        let has_default = s.cases.iter().any(|(t, _)| t.is_none());
        for ((_, body), jump) in s.cases.iter().zip(jumps) {
            self.land(jump.unwrap_or(none));
            for s in body {
                self.statement(s)?;
            }
        }
        if !has_default {
            self.land(none);
        }
        if let Some(Level::Block { breaks, .. }) = self.levels.pop() {
            self.land_all(breaks);
        }
        self.shut();
        self.free(slot);
        Ok(())
    }

    // Assigning

    fn assign_target(&mut self, t: &Target, first: bool) -> Res<()> {
        if let Some(default) = &t.default {
            let given = self.emit(Op::JumpDefined(0));
            self.named(default, &t.pattern)?;
            self.land(given);
        }
        self.assign(&t.pattern, first)
    }

    /// Takes a value from the stack apart. `first` when the variables are new.
    fn assign(&mut self, pattern: &Pattern, first: bool) -> Res<()> {
        self.deep()?;
        match pattern {
            Pattern::Var(name, _) if first => self.init(*name),
            Pattern::Var(name, pos) => self.set(*name, *pos),
            Pattern::Place(e) => {
                // The value came first, but belongs last.
                let slot = self.slot()?;
                self.emit(Op::Set(slot));
                match e {
                    Expr::Member(object, key, pos, _) => {
                        self.expr(object)?;
                        self.emit(Op::Get(slot));
                        self.at(*pos);
                        self.emit(Op::SetProp(*key));
                    }
                    other => {
                        self.place(other)?;
                        self.emit(Op::Get(slot));
                        self.set_place(other);
                    }
                }
                self.emit(Op::Pop);
                self.free(slot);
            }
            Pattern::Array(items, rest) => {
                let slot = self.slot()?;
                self.emit(Op::Iterate(slot));
                for item in items {
                    self.emit(Op::NextOrNothing(slot));
                    match item {
                        Some(t) => self.assign_target(t, first)?,
                        None => drop(self.emit(Op::Pop)),
                    }
                }
                match rest {
                    Some(rest) => {
                        self.emit(Op::NextAll(slot));
                        self.assign(rest, first)?;
                    }
                    None => drop(self.emit(Op::CloseIterator(slot))),
                }
                self.free(slot);
            }
            Pattern::Object(items, rest) => {
                self.emit(Op::RequireObject);
                let source = self.slot()?;
                self.emit(Op::Set(source));
                let mut keys = Vec::new();
                for (name, t) in items {
                    self.emit(Op::Get(source));
                    match name {
                        Name::Fixed(key) => {
                            if rest.is_some() {
                                keys.push(Err(*key));
                            }
                            self.emit(Op::GetProp(*key));
                        }
                        Name::Computed(e) => {
                            self.expr(e)?;
                            if rest.is_some() {
                                let slot = self.slot()?;
                                self.emit(Op::ToKey);
                                self.emit(Op::Dup);
                                self.emit(Op::Set(slot));
                                keys.push(Ok(slot));
                            }
                            self.emit(Op::GetElem);
                        }
                        Name::Private(_) => return fail("a private name can't be used here", self.func.start as usize),
                    }
                    self.assign_target(t, first)?;
                }
                if let Some(rest) = rest {
                    self.emit(Op::Get(source));
                    let count = keys.len() as u32;
                    for key in keys {
                        match key {
                            Ok(slot) => {
                                self.emit(Op::Get(slot));
                                self.free(slot);
                            }
                            Err(key) => drop(self.emit(Op::KeyValue(key))),
                        }
                    }
                    self.emit(Op::Rest(count));
                    self.assign(rest, first)?;
                    self.emit(Op::Pop);
                }
                self.free(source);
            }
        }
        Ok(())
    }

    /// Puts what a property is found with on the stack: always an object and a key.
    fn place(&mut self, e: &Expr) -> Res<()> {
        match e {
            Expr::Member(object, ..) => self.expr(object),
            Expr::Index(object, key, ..) => {
                self.expr(object)?;
                self.expr(key)
            }
            Expr::Private(object, key, pos, _) => {
                self.expr(object)?;
                self.get(*key, *pos);
                Ok(())
            }
            Expr::SuperMember(key, _) => {
                self.this();
                self.expr(key)
            }
            _ => fail("this can't be assigned to", self.func.start as usize),
        }
    }

    /// Takes what `place` left, and leaves the value.
    fn get_place(&mut self, e: &Expr) {
        match e {
            Expr::Member(_, key, pos, _) => {
                self.at(*pos);
                self.emit(Op::GetProp(*key));
            }
            Expr::Index(_, _, pos, _) => {
                self.at(*pos);
                self.emit(Op::GetElem);
            }
            Expr::Private(_, _, pos, _) => {
                self.at(*pos);
                self.emit(Op::GetPrivate);
            }
            Expr::SuperMember(_, pos) => {
                self.at(*pos);
                self.emit(Op::SuperGet);
            }
            _ => {}
        }
    }

    /// Takes what `place` left and a value, and leaves the value.
    fn set_place(&mut self, e: &Expr) {
        let (op, pos) = match e {
            Expr::Member(_, key, pos, _) => (Op::SetProp(*key), pos),
            Expr::Index(_, _, pos, _) => (Op::SetElem, pos),
            Expr::Private(_, _, pos, _) => (Op::SetPrivate, pos),
            Expr::SuperMember(_, pos) => (Op::SuperSet, pos),
            _ => return,
        };
        self.at(*pos);
        self.emit(op);
    }

    fn dup_place(&mut self, e: &Expr) {
        self.emit(if matches!(e, Expr::Member(..)) { Op::Dup } else { Op::Dup2 });
    }

    // Expressions

    fn this(&mut self) {
        let (found, _) = self.find(n::this);
        match found.place {
            Place::Global => drop(self.emit(Op::This)),
            _ => self.get(n::this, self.func.start),
        }
    }

    /// A value for a variable, which gives functions their name.
    fn named(&mut self, e: &Expr, pattern: &Pattern) -> Res<()> {
        match pattern {
            Pattern::Var(name, _) => self.expr_named(e, *name),
            _ => self.expr(e),
        }
    }

    fn expr_named(&mut self, e: &Expr, name: Key) -> Res<()> {
        match e {
            Expr::Class(c) if c.name.is_none() => self.class(c, name),
            _ => {
                self.expr(e)?;
                if is_anonymous(e) {
                    self.emit(Op::Named(name));
                }
                Ok(())
            }
        }
    }

    /// An expression whose value nobody wants.
    fn effect(&mut self, e: &Expr) -> Res<()> {
        match e {
            Expr::Assign(pattern, value) if matches!(**pattern, Pattern::Var(..)) => {
                self.named(value, pattern)?;
                self.assign(pattern, false)
            }
            Expr::Update(target, up, _) => {
                if let Expr::Ident(name, pos) = **target {
                    self.get(name, pos);
                    self.emit(Op::ToNumeric);
                    self.emit(if *up { Op::Inc } else { Op::Dec });
                    self.set(name, pos);
                    return Ok(());
                }
                self.update(target, *up, true)?;
                self.emit(Op::Pop);
                Ok(())
            }
            Expr::AssignOp(target, op, value) if matches!(**target, Expr::Ident(..)) => {
                let Expr::Ident(name, pos) = **target else { unreachable!() };
                self.get(name, pos);
                self.expr(value)?;
                self.emit(Op::Binary(*op));
                self.set(name, pos);
                Ok(())
            }
            Expr::Seq(list) => list.iter().try_for_each(|e| self.effect(e)),
            _ => {
                self.expr(e)?;
                self.emit(Op::Pop);
                Ok(())
            }
        }
    }

    fn update(&mut self, target: &Expr, up: bool, before: bool) -> Res<()> {
        let step = if up { Op::Inc } else { Op::Dec };
        if let Expr::Ident(name, pos) = *target {
            self.get(name, pos);
            self.emit(Op::ToNumeric);
            if before {
                self.emit(step);
                self.emit(Op::Dup);
            } else {
                self.emit(Op::Dup);
                self.emit(step);
            }
            self.set(name, pos);
            return Ok(());
        }
        self.place(target)?;
        self.dup_place(target);
        self.get_place(target);
        self.emit(Op::ToNumeric);
        if before {
            self.emit(step);
            self.set_place(target);
            return Ok(());
        }
        let old = self.slot()?;
        self.emit(Op::Dup);
        self.emit(Op::Set(old));
        self.emit(step);
        self.set_place(target);
        self.emit(Op::Pop);
        self.emit(Op::Get(old));
        self.free(old);
        Ok(())
    }

    fn expr(&mut self, e: &Expr) -> Res<()> {
        self.deep()?;
        match e {
            Expr::Undefined => drop(self.emit(Op::Undefined)),
            Expr::Null => drop(self.emit(Op::Null)),
            Expr::Bool(b) => drop(self.emit(if *b { Op::True } else { Op::False })),
            Expr::Num(value) => self.number(*value),
            Expr::Big(digits) => match Big::parse(digits) {
                Some(value) => {
                    let c = self.constant(Const::Big(Rc::new(value)));
                    self.emit(Op::Const(c));
                }
                None => return fail("the number is too large", self.func.start as usize),
            },
            Expr::Str(text) => self.text(text),
            Expr::Template(texts, values) => {
                self.text(&texts[0]);
                for (value, text) in values.iter().zip(&texts[1..]) {
                    self.expr(value)?;
                    self.text(text);
                }
                self.emit(Op::Concat(values.len() as u32 * 2 + 1));
            }
            Expr::Tagged(tag, parts, values, pos) => {
                self.callee(tag)?;
                let c = self.constant(Const::Template(parts.clone()));
                self.emit(Op::TemplateObject(c));
                for v in values {
                    self.expr(v)?;
                }
                self.at(*pos);
                self.emit(Op::Call(values.len() as u32 + 1));
            }
            Expr::Regex(pattern, flags) => {
                let c = self.constant(Const::Regex(pattern.clone(), flags.clone()));
                self.emit(Op::Regex(c));
            }
            Expr::Ident(name, pos) => self.get(*name, *pos),
            Expr::This => self.this(),
            Expr::NewTarget => match self.find(n::new_target).0.place {
                Place::Global => drop(self.emit(Op::NewTarget)),
                _ => self.get(n::new_target, self.func.start),
            },
            Expr::ImportMeta => drop(self.emit(Op::ImportMeta)),
            Expr::Array(items) => self.items(items)?,
            Expr::Object(props) => self.object(props)?,
            Expr::Func(f) => self.closure(f),
            Expr::Class(c) => self.class(c, c.name.unwrap_or(n::empty))?,
            Expr::Unary(op, value) => self.unary(*op, value)?,
            Expr::Update(target, up, before) => self.update(target, *up, *before)?,
            Expr::Binary(..) => {
                // Long sums lean to the left; going along them needs no nesting.
                let mut steps = Vec::new();
                let mut first = e;
                while let Expr::Binary(op, left, right) = first {
                    steps.push((*op, right));
                    first = left;
                }
                self.expr(first)?;
                for (op, right) in steps.into_iter().rev() {
                    self.expr(right)?;
                    self.emit(Op::Binary(op));
                }
            }
            Expr::Logical(..) => {
                let mut steps = Vec::new();
                let mut first = e;
                while let Expr::Logical(op, left, right) = first {
                    steps.push((*op, right));
                    first = left;
                }
                self.expr(first)?;
                for (op, right) in steps.into_iter().rev() {
                    let end = self.logical(op);
                    self.expr(right)?;
                    self.land(end);
                }
            }
            Expr::Assign(pattern, value) => {
                if let Pattern::Place(place) = &**pattern {
                    self.place(place)?;
                    self.expr(value)?;
                    self.set_place(place);
                } else {
                    self.named(value, pattern)?;
                    self.emit(Op::Dup);
                    self.assign(pattern, false)?;
                }
            }
            Expr::AssignOp(target, op, value) => {
                if let Expr::Ident(name, pos) = **target {
                    self.effect(e)?;
                    self.get(name, pos);
                } else {
                    self.place(target)?;
                    self.dup_place(target);
                    self.get_place(target);
                    self.expr(value)?;
                    self.emit(Op::Binary(*op));
                    self.set_place(target);
                }
            }
            Expr::AssignLogical(target, op, value) => {
                if let Expr::Ident(name, pos) = **target {
                    self.get(name, pos);
                    let end = self.logical(*op);
                    self.expr_named(value, name)?;
                    self.emit(Op::Dup);
                    self.set(name, pos);
                    self.land(end);
                } else {
                    let result = self.slot()?;
                    self.place(target)?;
                    self.dup_place(target);
                    self.get_place(target);
                    let skip = self.logical(*op);
                    self.expr(value)?;
                    self.set_place(target);
                    let end = self.emit(Op::Jump(0));
                    self.land(skip);
                    // The object and the key are still below.
                    self.emit(Op::Set(result));
                    self.emit(Op::Pop);
                    if !matches!(**target, Expr::Member(..)) {
                        self.emit(Op::Pop);
                    }
                    self.emit(Op::Get(result));
                    self.land(end);
                    self.free(result);
                }
            }
            Expr::Cond(..) => {
                let mut ends = Vec::new();
                let mut e = e;
                while let Expr::Cond(test, yes, no) = e {
                    let other = self.condition(test, false)?;
                    self.expr(yes)?;
                    ends.push(self.emit(Op::Jump(0)));
                    self.land(other);
                    e = no;
                }
                self.expr(e)?;
                self.land_all(ends);
            }
            Expr::Chain(inner) => {
                let mut ends = Vec::new();
                self.chain(inner, &mut ends)?;
                self.land_all(ends);
            }
            Expr::Call(..) | Expr::Member(..) | Expr::Index(..) | Expr::Private(..) => {
                let mut none = Vec::new();
                self.chain(e, &mut none)?;
            }
            Expr::SuperMember(..) => {
                self.place(e)?;
                self.get_place(e);
            }
            Expr::New(callee, args, pos) => {
                self.expr(callee)?;
                if args.iter().all(|a| matches!(a, Item::One(_))) {
                    for a in args {
                        if let Item::One(e) = a {
                            self.expr(e)?;
                        }
                    }
                    self.at(*pos);
                    self.emit(Op::New(args.len() as u32));
                } else {
                    self.items(args)?;
                    self.at(*pos);
                    self.emit(Op::NewAll);
                }
            }
            Expr::SuperCall(args, pos) => {
                match self.find(n::func).0.place {
                    Place::Global => drop(self.emit(Op::Func)),
                    _ => self.get(n::func, *pos),
                }
                match self.find(n::new_target).0.place {
                    Place::Global => drop(self.emit(Op::NewTarget)),
                    _ => self.get(n::new_target, *pos),
                }
                self.items(args)?;
                self.at(*pos);
                self.emit(Op::SuperCall);
                self.emit(Op::Dup);
                match self.find(n::this).0.place {
                    Place::Cell(s) => drop(self.emit(Op::SetCell(s))),
                    Place::Up(i) => drop(self.emit(Op::SetUp(i))),
                    _ => return fail("\"super\" is not allowed here", *pos as usize),
                }
                match self.find(n::func).0.place {
                    Place::Global => drop(self.emit(Op::Func)),
                    _ => self.get(n::func, *pos),
                }
                self.this();
                self.emit(Op::InitFields);
            }
            Expr::Seq(list) => {
                let (last, first) = list.split_last().unwrap();
                first.iter().try_for_each(|e| self.effect(e))?;
                self.expr(last)?;
            }
            Expr::PrivateIn(key, object) => {
                self.get(*key, self.func.start);
                self.expr(object)?;
                self.emit(Op::HasPrivate);
            }
            Expr::Await(value) => {
                self.expr(value)?;
                self.emit(Op::Await);
            }
            Expr::Yield(value) => {
                match value {
                    Some(e) => self.expr(e)?,
                    None => drop(self.emit(Op::Undefined)),
                }
                if self.func.is_async {
                    self.emit(Op::Await);
                }
                self.emit(Op::Yield);
                self.resume()?;
            }
            Expr::YieldAll(value) => {
                self.expr(value)?;
                let slot = self.slot()?;
                self.emit(if self.func.is_async { Op::IterateAsync(slot) } else { Op::Iterate(slot) });
                if self.func.is_async {
                    // What is sent in or thrown in stays here; most just want the values.
                    let start = self.here();
                    self.emit(Op::AsyncNext(slot));
                    self.emit(Op::Await);
                    let done = self.emit(Op::Unpack(slot, 0));
                    self.emit(Op::Yield);
                    self.resume()?;
                    self.emit(Op::Pop);
                    self.emit(Op::Jump(start));
                    self.land(done);
                    self.emit(Op::Undefined);
                } else {
                    self.emit(Op::Get(slot));
                    self.emit(Op::Undefined);
                    self.emit(Op::YieldAll);
                    self.resume()?;
                }
                self.free(slot);
            }
            Expr::Import(what, pos) => {
                self.expr(what)?;
                self.at(*pos);
                self.emit(Op::Import);
            }
            Expr::Cover(..) => return fail("\"=\" is not allowed here", self.func.start as usize),
        }
        Ok(())
    }

    /// After a generator was told to go on, which may also mean to return.
    fn resume(&mut self) -> Res<()> {
        let on = self.emit(Op::Resume(0));
        if self.func.is_async {
            self.emit(Op::Await);
        }
        self.return_value()?;
        self.land(on);
        Ok(())
    }

    fn logical(&mut self, op: Logical) -> usize {
        self.emit(match op {
            Logical::And => Op::JumpAnd(0),
            Logical::Or => Op::JumpOr(0),
            Logical::Nullish => Op::JumpNullish(0),
        })
    }

    fn unary(&mut self, op: Unary, value: &Expr) -> Res<()> {
        match (op, value) {
            (Unary::TypeOf, Expr::Ident(name, _)) if self.withs.is_empty() && self.find(*name).0.place == Place::Global => {
                self.emit(Op::TypeOfGlobal(*name));
                return Ok(());
            }
            (Unary::Delete, _) => return self.delete(value),
            (Unary::Void, _) => {
                self.effect(value)?;
                self.emit(Op::Undefined);
                return Ok(());
            }
            _ => {}
        }
        self.expr(value)?;
        self.emit(match op {
            Unary::Not => Op::Not,
            Unary::Minus => Op::Minus,
            Unary::Plus => Op::ToNumber,
            Unary::BitNot => Op::BitNot,
            _ => Op::TypeOf,
        });
        Ok(())
    }

    fn delete(&mut self, value: &Expr) -> Res<()> {
        let (value, chain) = if let Expr::Chain(inner) = value { (&**inner, true) } else { (value, false) };
        let mut ends = Vec::new();
        match value {
            Expr::Member(object, _, pos, optional) | Expr::Index(object, _, pos, optional) => {
                if chain { self.chain(object, &mut ends)? } else { self.expr(object)? }
                if *optional {
                    self.stop_if_nothing(&mut ends, 0);
                }
                match value {
                    Expr::Index(_, key, ..) => self.expr(key)?,
                    Expr::Member(_, key, ..) => drop(self.emit(Op::KeyValue(*key))),
                    _ => {}
                }
                self.at(*pos);
                self.emit(Op::Delete);
                if !ends.is_empty() {
                    let done = self.emit(Op::Jump(0));
                    self.land_all(ends);
                    self.emit(Op::Pop);
                    self.emit(Op::True);
                    self.land(done);
                }
            }
            Expr::Ident(name, _) if self.find(*name).0.place == Place::Global => drop(self.emit(Op::DeleteGlobal(*name))),
            Expr::Ident(..) => drop(self.emit(Op::False)),
            other => {
                self.effect(other)?;
                self.emit(Op::True);
            }
        }
        Ok(())
    }

    /// In the middle of `a?.b.c`: with nothing on the stack, all the rest is undefined.
    /// `below` values that lie under it have to go too.
    fn stop_if_nothing(&mut self, ends: &mut Vec<usize>, below: usize) {
        let on = self.emit(Op::JumpNotNullish(0));
        for _ in 0..=below {
            self.emit(Op::Pop);
        }
        self.emit(Op::Undefined);
        ends.push(self.emit(Op::Jump(0)));
        self.land(on);
    }

    fn chain(&mut self, e: &Expr, ends: &mut Vec<usize>) -> Res<()> {
        self.deep()?;
        match e {
            Expr::Member(object, _, _, optional) | Expr::Private(object, _, _, optional) => {
                self.chain(object, ends)?;
                if *optional {
                    self.stop_if_nothing(ends, 0);
                }
                if let Expr::Private(_, key, pos, _) = e {
                    self.get(*key, *pos);
                }
                self.get_place(e);
            }
            Expr::Index(object, key, _, optional) => {
                self.chain(object, ends)?;
                if *optional {
                    self.stop_if_nothing(ends, 0);
                }
                self.expr(key)?;
                self.get_place(e);
            }
            Expr::Call(callee, args, pos, optional) => {
                self.callee_in(callee, ends)?;
                if *optional {
                    // The function lies below its `this`.
                    self.emit(Op::Swap);
                    self.stop_if_nothing(ends, 1);
                    self.emit(Op::Swap);
                }
                if args.iter().all(|a| matches!(a, Item::One(_))) {
                    for a in args {
                        if let Item::One(e) = a {
                            self.expr(e)?;
                        }
                    }
                    self.at(*pos);
                    self.emit(Op::Call(args.len() as u32));
                } else {
                    self.items(args)?;
                    self.at(*pos);
                    self.emit(Op::CallAll);
                }
            }
            other => self.expr(other)?,
        }
        Ok(())
    }

    /// Leaves a function and its `this`.
    fn callee(&mut self, e: &Expr) -> Res<()> {
        let mut none = Vec::new();
        self.callee_in(e, &mut none)
    }

    fn callee_in(&mut self, e: &Expr, ends: &mut Vec<usize>) -> Res<()> {
        match e {
            Expr::Member(object, key, pos, optional) => {
                self.chain(object, ends)?;
                if *optional {
                    self.stop_if_nothing(ends, 0);
                }
                self.at(*pos);
                self.emit(Op::GetMethod(*key));
            }
            Expr::Index(object, key, pos, optional) => {
                self.chain(object, ends)?;
                if *optional {
                    self.stop_if_nothing(ends, 0);
                }
                self.expr(key)?;
                self.at(*pos);
                self.emit(Op::GetMethodElem);
            }
            Expr::Private(object, key, pos, optional) => {
                self.chain(object, ends)?;
                if *optional {
                    self.stop_if_nothing(ends, 0);
                }
                self.emit(Op::Dup);
                self.get(*key, *pos);
                self.at(*pos);
                self.emit(Op::GetPrivate);
                self.emit(Op::Swap);
            }
            Expr::SuperMember(_, _) => {
                self.place(e)?;
                self.get_place(e);
                self.this();
            }
            // `(a?.b)()` still has its `this`.
            Expr::Chain(inner) => {
                let mut own = Vec::new();
                self.callee_in(inner, &mut own)?;
                if !own.is_empty() {
                    let on = self.emit(Op::Jump(0));
                    self.land_all(own);
                    self.emit(Op::Undefined);
                    self.land(on);
                }
            }
            Expr::Ident(name, pos) if !self.withs.is_empty() => {
                let slots: Vec<u16> = self.withs.iter().rev().map(|(s, _)| *s).collect();
                let mut found = Vec::new();
                for slot in slots {
                    self.emit(Op::WithHas(slot, *name));
                    let no = self.emit(Op::JumpIfNot(0));
                    self.emit(Op::Get(slot));
                    self.emit(Op::GetMethod(*name));
                    found.push(self.emit(Op::Jump(0)));
                    self.land(no);
                }
                self.get(*name, *pos);
                self.emit(Op::Undefined);
                self.land_all(found);
            }
            other => {
                self.expr(other)?;
                self.emit(Op::Undefined);
            }
        }
        Ok(())
    }

    fn items(&mut self, items: &[Item]) -> Res<()> {
        self.emit(Op::Array);
        for item in items {
            match item {
                Item::Hole => drop(self.emit(Op::PushHole)),
                Item::One(e) => {
                    self.expr(e)?;
                    self.emit(Op::Push);
                }
                Item::Spread(e) => {
                    self.expr(e)?;
                    self.emit(Op::PushAll);
                }
            }
        }
        Ok(())
    }

    fn object(&mut self, props: &[Prop]) -> Res<()> {
        self.emit(Op::Object);
        for prop in props {
            match prop {
                Prop::Spread(e) => {
                    self.expr(e)?;
                    self.emit(Op::CopyAll);
                }
                Prop::Named(Name::Fixed(n::proto), Role::Value, e) if !matches!(e, Expr::Ident(n::proto, _)) => {
                    self.expr(e)?;
                    self.emit(Op::SetProto);
                }
                Prop::Named(Name::Fixed(key), Role::Value, e) => {
                    self.expr_named(e, *key)?;
                    self.emit(Op::Define(*key));
                }
                Prop::Named(name, role, e) => {
                    match name {
                        Name::Fixed(key) => drop(self.emit(Op::KeyValue(*key))),
                        Name::Computed(k) => {
                            self.expr(k)?;
                            self.emit(Op::ToKey);
                        }
                        Name::Private(_) => return fail("a private name can't be used here", self.func.start as usize),
                    }
                    self.expr(e)?;
                    if *role == Role::Value {
                        if is_anonymous(e) {
                            self.emit(Op::NamedByKey);
                        }
                        self.emit(Op::DefineElem);
                    } else {
                        self.emit(Op::DefineMethod(part(*role), true));
                    }
                }
            }
        }
        Ok(())
    }

    fn class(&mut self, c: &Class, name: Key) -> Res<()> {
        self.open(&c.scope)?;
        for v in &c.scope.vars {
            if matches!(v.kind, VarKind::Const) && Some(v.name) != c.name && !self.is_hidden(c, v.name) {
                self.emit(Op::PrivateName(v.name));
                self.init(v.name);
            }
        }
        if let Some(parent) = &c.parent {
            self.expr(parent)?;
        }
        self.closure(&c.constructor);
        if name != n::empty {
            self.emit(Op::Named(name));
        }
        self.emit(Op::Class(c.parent.is_some()));
        // Static fields and blocks come after all methods, in their order.
        let mut last = Vec::new();
        for m in &c.members {
            match m {
                Member::Method(name, role, func, is_static) => {
                    if *is_static {
                        self.emit(Op::Swap);
                    }
                    match name {
                        Name::Fixed(key) => drop(self.emit(Op::KeyValue(*key))),
                        Name::Computed(e) => {
                            self.expr(e)?;
                            self.emit(Op::ToKey);
                        }
                        Name::Private(_) => unreachable!("private methods are set up with the fields"),
                    }
                    self.closure(func);
                    self.emit(Op::DefineMethod(part(*role), false));
                    if *is_static {
                        self.emit(Op::Swap);
                    }
                }
                Member::FieldName(hidden, e) => {
                    self.expr(e)?;
                    self.emit(Op::ToKey);
                    self.init(*hidden);
                }
                Member::Static(func) => last.push(func),
            }
        }
        if let Some(fields) = &c.fields {
            self.closure(fields);
            self.emit(Op::SetFields);
        }
        self.emit(Op::Pop);
        if let Some(name) = c.name {
            self.emit(Op::Dup);
            self.init(name);
        }
        for func in last {
            self.closure(func);
            self.emit(Op::RunStatic);
        }
        self.shut();
        Ok(())
    }

    /// Whether it holds the computed name of a field, and is no private name.
    fn is_hidden(&self, c: &Class, name: Key) -> bool {
        c.members.iter().any(|m| matches!(m, Member::FieldName(k, _) if *k == name))
    }
}
