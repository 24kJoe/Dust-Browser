//! Modules: loading what they need, putting them together and running them in order.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::{Func, Links, Source, VarKind};
use crate::code::{Capture, From};
use crate::heap::*;
use crate::names::{Key, QuickMap, n};
use crate::parse::parse;
use crate::vm::{Res, Vm};

enum Status {
    /// Its text is not here yet.
    Wanted,
    Ready,
    /// Runs, or waits for something with `await`.
    Running(Option<Obj>),
    Done,
    Failed(Value),
}

struct Module {
    url: String,
    status: Status,
    func: Option<Rc<Func>>,
    links: Links,
    /// The modules that `links.requests` mean.
    needs: Vec<usize>,
    cells: QuickMap<Key, u32>,
    namespace: Option<(Obj, u32)>,
}

/// Modules on their way to being run.
struct Run {
    root: usize,
    promise: Obj,
    /// Known once all are loaded.
    order: Option<Vec<usize>>,
    at: usize,
    /// `import()` gives the module.
    gives: bool,
}

#[derive(Default)]
pub struct Modules {
    list: Vec<Module>,
    known: HashMap<String, usize>,
    runs: Vec<Option<Run>>,
    wanted: Vec<String>,
    /// Turns what is written after `from` into an address. The second is that of the module.
    pub resolve: Option<fn(&mut Vm, &str, &str) -> Option<String>>,
    pub meta: Option<fn(&mut Vm, Obj, &str)>,
}

impl Modules {
    pub fn mark(&self, m: &mut Marker) {
        for module in &self.list {
            module.cells.values().for_each(|&c| m.cell(c));
            if let Some((o, c)) = module.namespace {
                m.object(o);
                m.cell(c);
            }
            match &module.status {
                Status::Running(Some(o)) => m.object(*o),
                Status::Failed(v) => m.value(v),
                _ => {}
            }
        }
        self.runs.iter().flatten().for_each(|r| m.object(r.promise));
    }
}

impl Vm {
    pub fn set_module_loader(&mut self, resolve: fn(&mut Vm, &str, &str) -> Option<String>, meta: fn(&mut Vm, Obj, &str)) {
        (self.modules.resolve, self.modules.meta) = (Some(resolve), Some(meta));
    }

    /// Addresses of modules whose text is needed. Answer with [`Vm::module_loaded`].
    pub fn wanted_modules(&mut self) -> Vec<String> {
        std::mem::take(&mut self.modules.wanted)
    }

    /// Runs a module as soon as all it needs is there. The promise tells when it is done.
    pub fn run_module(&mut self, url: &str) -> Obj {
        let root = self.module(url);
        self.start_run(root, false)
    }

    /// A module that has its text in the page.
    pub fn run_inline_module(&mut self, url: &str, text: &str, line: u32) -> Obj {
        self.modules.list.push(Module::new(url));
        let root = self.modules.list.len() - 1;
        self.read_module(root, text, line);
        self.start_run(root, false)
    }

    fn start_run(&mut self, root: usize, gives: bool) -> Obj {
        let promise = self.new_promise();
        self.modules.runs.push(Some(Run { root, promise, order: None, at: 0, gives }));
        let run = self.modules.runs.len() - 1;
        self.go_on(run);
        promise
    }

    pub fn module_loaded(&mut self, url: &str, text: Result<&str, &str>) {
        let Some(&at) = self.modules.known.get(url) else { return };
        if !matches!(self.modules.list[at].status, Status::Wanted) {
            return;
        }
        match text {
            Ok(text) => self.read_module(at, text, 1),
            Err(why) => {
                let error = self.type_error(format!("Failed to fetch the module {url}: {why}"));
                self.modules.list[at].status = Status::Failed(error);
            }
        }
        for run in 0..self.modules.runs.len() {
            if self.modules.runs[run].as_ref().is_some_and(|r| r.order.is_none()) {
                self.go_on(run);
            }
        }
    }

    fn module(&mut self, url: &str) -> usize {
        if let Some(&at) = self.modules.known.get(url) {
            return at;
        }
        let at = self.modules.list.len();
        self.modules.list.push(Module::new(url));
        self.modules.known.insert(url.into(), at);
        self.modules.wanted.push(url.into());
        at
    }

    fn resolve_module(&mut self, name: &str, from: &str) -> Res<usize> {
        let url = match self.modules.resolve {
            Some(f) => f(self, name, from),
            None => Some(name.to_string()),
        };
        match url {
            Some(url) => Ok(self.module(&url)),
            None => Err(self.type_error(format!("Failed to resolve module specifier \"{name}\""))),
        }
    }

    fn read_module(&mut self, at: usize, text: &str, line: u32) {
        let url = self.modules.list[at].url.clone();
        let source = Rc::new(Source { url: url.clone(), text: text.into(), line, line_starts: OnceCell::new() });
        let result = parse(source.clone(), &mut self.names, true).map_err(|e| self.syntax_error(e, &source)).and_then(|(func, links)| {
            let mut needs = Vec::new();
            for r in &links.requests {
                needs.push(self.resolve_module(&r.to_string(), &url)?);
            }
            Ok((func, links, needs))
        });
        match result {
            Ok((func, links, needs)) => {
                let mut cells = QuickMap::default();
                for v in &func.scope.vars {
                    let lexical = matches!(v.kind, VarKind::Let | VarKind::Const | VarKind::Class);
                    cells.insert(v.name, self.heap.cell(if lexical { Value::Empty } else { Value::Undefined }));
                }
                let m = &mut self.modules.list[at];
                (m.func, m.links, m.needs, m.cells, m.status) = (Some(func), links, needs, cells, Status::Ready);
            }
            Err(e) => self.modules.list[at].status = Status::Failed(e),
        }
    }

    /// All modules a run needs, those that others need first. None if some are still missing.
    fn order_of(&self, root: usize) -> Option<Vec<usize>> {
        let mut seen = vec![false; self.modules.list.len()];
        let mut out = Vec::new();
        let mut waiting = vec![(root, 0)];
        seen[root] = true;
        while let Some((m, next)) = waiting.last_mut() {
            let module = &self.modules.list[*m];
            if matches!(module.status, Status::Wanted) {
                return None;
            }
            match module.needs.get(*next) {
                Some(&need) => {
                    *next += 1;
                    if !std::mem::replace(&mut seen[need], true) {
                        waiting.push((need, 0));
                    }
                }
                None => {
                    out.push(*m);
                    waiting.pop();
                }
            }
        }
        Some(out)
    }

    fn go_on(&mut self, run: usize) {
        if let Err(e) = self.try_go_on(run) {
            if let Some(r) = self.modules.runs[run].take() {
                self.reject_promise(r.promise, e);
            }
        }
    }

    fn try_go_on(&mut self, run: usize) -> Res<()> {
        let Some(r) = &self.modules.runs[run] else { return Ok(()) };
        if r.order.is_none() {
            let Some(order) = self.order_of(r.root) else { return Ok(()) };
            for &m in &order {
                if let Status::Failed(e) = &self.modules.list[m].status {
                    return Err(e.clone());
                }
            }
            for &m in &order {
                self.link(m)?;
            }
            self.modules.runs[run].as_mut().unwrap().order = Some(order);
        }
        loop {
            let Some(r) = &self.modules.runs[run] else { return Ok(()) };
            let Some(&m) = r.order.as_ref().and_then(|o| o.get(r.at)) else { break };
            match &self.modules.list[m].status {
                Status::Failed(e) => return Err(e.clone()),
                Status::Ready => self.run_one(m)?,
                Status::Running(Some(promise)) => {
                    // Comes back here when that is decided.
                    let promise = *promise;
                    let again = |vm: &mut Vm, a: &crate::vm::Args| {
                        if let Value::Num(run) = a.data(vm) {
                            vm.go_on(run as usize);
                        }
                        Ok(Value::Undefined)
                    };
                    let f = self.native_with(n::empty, 1, again, Value::Num(run as f64), Special::No);
                    self.react(promise, Reaction::Then { done: f.into(), failed: f.into(), next: None });
                    return Ok(());
                }
                Status::Running(None) | Status::Done | Status::Wanted => self.modules.runs[run].as_mut().unwrap().at += 1,
            }
        }
        let r = self.modules.runs[run].take().unwrap();
        let value = if r.gives { self.namespace(r.root)?.0.into() } else { Value::Undefined };
        self.resolve_promise(r.promise, value);
        Ok(())
    }

    fn run_one(&mut self, m: usize) -> Res<()> {
        self.modules.list[m].status = Status::Running(None);
        let module = &self.modules.list[m];
        let func = module.func.clone().unwrap();
        let mut cells = Vec::new();
        for (key, _) in func.captures.get().unwrap() {
            let module = &self.modules.list[m];
            let i = module.links.imports.iter().position(|(k, ..)| k == key).unwrap();
            cells.push(self.import_cell(m, i)?);
        }
        let own = &self.modules.list[m].cells;
        cells.extend(func.scope.vars.iter().map(|v| own[&v.name]));
        let f = self.closure(&func, cells.into());
        match self.call(&f.into(), &Value::Undefined, &[]) {
            Ok(Value::Obj(promise)) if func.is_async => {
                self.modules.list[m].status = Status::Running(Some(promise));
                let done = |vm: &mut Vm, a: &crate::vm::Args| {
                    if let Value::Num(m) = a.data(vm) {
                        vm.modules.list[m as usize].status = Status::Done;
                    }
                    Ok(Value::Undefined)
                };
                let failed = |vm: &mut Vm, a: &crate::vm::Args| {
                    let e = a.get(vm, 0);
                    if let Value::Num(m) = a.data(vm) {
                        vm.modules.list[m as usize].status = Status::Failed(e);
                    }
                    Ok(Value::Undefined)
                };
                let done = self.native_with(n::empty, 1, done, Value::Num(m as f64), Special::No);
                let failed = self.native_with(n::empty, 1, failed, Value::Num(m as f64), Special::No);
                self.react(promise, Reaction::Then { done: done.into(), failed: failed.into(), next: None });
                Ok(())
            }
            Ok(_) => {
                self.modules.list[m].status = Status::Done;
                Ok(())
            }
            Err(e) => {
                self.modules.list[m].status = Status::Failed(e.clone());
                Err(e)
            }
        }
    }

    /// Checks that all it imports exists.
    fn link(&mut self, m: usize) -> Res<()> {
        let module = &self.modules.list[m];
        let Some(func) = module.func.clone() else { return Ok(()) };
        if func.captures.get().is_some() {
            return Ok(());
        }
        let imports: Vec<Key> = module.links.imports.iter().map(|i| i.0).collect();
        for i in 0..imports.len() {
            self.import_cell(m, i)?;
        }
        let used = func.free.iter().filter(|k| imports.contains(k));
        let list = used.map(|&k| (k, Capture { from: From::Up(0), is_const: true, checked: true })).collect();
        let _ = func.captures.set(list);
        Ok(())
    }

    fn import_cell(&mut self, m: usize, i: usize) -> Res<u32> {
        let module = &self.modules.list[m];
        let (_, need, name) = module.links.imports[i];
        let from = module.needs[need];
        let Some(name) = name else { return Ok(self.namespace(from)?.1) };
        match self.export(from, name, &mut Vec::new())? {
            Some(cell) => Ok(cell),
            None => {
                let (url, name) = (self.modules.list[from].url.clone(), self.names.text(name));
                Err(self.error(self.protos.syntax_error, &format!("The requested module '{url}' does not provide an export named '{name}'")))
            }
        }
    }

    /// The variable behind an export.
    fn export(&mut self, m: usize, name: Key, seen: &mut Vec<(usize, Key)>) -> Res<Option<u32>> {
        if seen.contains(&(m, name)) {
            return Ok(None);
        }
        seen.push((m, name));
        self.check_depth()?;
        let module = &self.modules.list[m];
        if let Some(&(_, local)) = module.links.exports.iter().find(|(k, _)| *k == name) {
            if let Some(&cell) = module.cells.get(&local) {
                return Ok(Some(cell));
            }
            // Something that was imported itself.
            return match module.links.imports.iter().position(|(k, ..)| *k == local) {
                Some(i) => self.import_cell(m, i).map(Some),
                None => Ok(None),
            };
        }
        if let Some(&(_, need, inner)) = module.links.passed_on.iter().find(|(k, ..)| *k == name) {
            let from = module.needs[need];
            return match inner {
                Some(inner) => self.export(from, inner, seen),
                None => Ok(Some(self.namespace(from)?.1)),
            };
        }
        if name != n::default {
            let all: Vec<usize> = module.links.all_from.iter().map(|&i| module.needs[i]).collect();
            for from in all {
                if let Some(cell) = self.export(from, name, seen)? {
                    return Ok(Some(cell));
                }
            }
        }
        Ok(None)
    }

    fn export_names(&self, m: usize, seen: &mut Vec<usize>, out: &mut Vec<Key>) {
        if seen.contains(&m) {
            return;
        }
        seen.push(m);
        let module = &self.modules.list[m];
        out.extend(module.links.exports.iter().map(|e| e.0).chain(module.links.passed_on.iter().map(|e| e.0)));
        for &i in &module.links.all_from {
            let mut more = Vec::new();
            self.export_names(module.needs[i], seen, &mut more);
            out.extend(more.into_iter().filter(|k| *k != n::default));
        }
    }

    /// The object with all exports of a module, and a variable that has it.
    fn namespace(&mut self, m: usize) -> Res<(Obj, u32)> {
        if let Some(found) = self.modules.list[m].namespace {
            return Ok(found);
        }
        let o = self.heap.alloc(None, Kind::Plain);
        let cell = self.heap.cell(o.into());
        // Before the exports are looked up, as they may lead back here.
        self.modules.list[m].namespace = Some((o, cell));
        let mut names = Vec::new();
        self.export_names(m, &mut Vec::new(), &mut names);
        names.sort_by_key(|k| self.names.text(*k));
        names.dedup();
        for name in names {
            if let Some(cell) = self.export(m, name, &mut Vec::new())? {
                self.put(o, name, Value::Cell(cell), WRITABLE | LISTED);
            }
        }
        self.put(o, n::sym_to_string_tag, "Module".into(), 0);
        self.obj_mut(o).extensible = false;
        Ok((o, cell))
    }

    /// `import(…)`
    pub(crate) fn import(&mut self, what: &Value) -> Res {
        let from = self.place().map_or(String::new(), |p| p.0);
        let result = self.to_text(what).and_then(|name| self.resolve_module(&name, &from));
        match result {
            Ok(m) => Ok(self.start_run(m, true).into()),
            Err(e) => {
                let p = self.new_promise();
                self.reject_promise(p, e);
                Ok(p.into())
            }
        }
    }

    pub(crate) fn import_meta(&mut self, url: &str) -> Value {
        let o = self.object();
        self.put(o, n::url, url.into(), ALL);
        if let Some(f) = self.modules.meta {
            f(self, o, url);
        }
        o.into()
    }
}

impl Module {
    fn new(url: &str) -> Self {
        Self { url: url.into(), status: Status::Wanted, func: None, links: Links::default(), needs: Vec::new(), cells: QuickMap::default(), namespace: None }
    }
}
