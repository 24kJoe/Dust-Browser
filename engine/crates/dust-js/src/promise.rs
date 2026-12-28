//! Promises, and what is to be done once the running script is finished.

use crate::heap::*;
use crate::names::n;
use crate::vm::{Args, Res, Vm};

#[derive(Clone)]
pub(crate) enum Job {
    React(Reaction, bool, Value),
    /// A promise takes over the outcome of something else with a `then`.
    Follow { promise: Obj, other: Value, then: Value },
    /// The next request to an async generator.
    Drain(Obj),
    Call(Value),
}

impl Job {
    pub fn mark(&self, m: &mut Marker) {
        match self {
            Job::React(r, _, v) => {
                m.reaction(r);
                m.value(v);
            }
            Job::Follow { promise, other, then } => {
                m.object(*promise);
                m.value(other);
                m.value(then);
            }
            Job::Drain(o) => m.object(*o),
            Job::Call(f) => m.value(f),
        }
    }
}

impl Vm {
    pub fn new_promise(&mut self) -> Obj {
        self.heap.alloc(Some(self.protos.promise), Kind::Promise(Box::new(Promise { state: State::Waiting(Vec::new()), handled: false })))
    }

    fn promise(&mut self, o: Obj) -> Option<&mut Promise> {
        if let Kind::Promise(p) = &mut self.obj_mut(o).kind { Some(p) } else { None }
    }

    /// None while it is still open.
    pub fn outcome(&self, o: Obj) -> Option<Result<Value, Value>> {
        match &self.obj(o).kind {
            Kind::Promise(p) => match &p.state {
                State::Waiting(_) => None,
                State::Done(v) => Some(Ok(v.clone())),
                State::Failed(v) => Some(Err(v.clone())),
            },
            _ => None,
        }
    }

    fn settle_promise(&mut self, o: Obj, value: Value, ok: bool) {
        let Some(p) = self.promise(o) else { return };
        let State::Waiting(list) = &mut p.state else { return };
        let list = std::mem::take(list);
        p.state = if ok { State::Done(value.clone()) } else { State::Failed(value.clone()) };
        if !ok && !p.handled {
            self.unhandled.push(o);
        }
        self.jobs.extend(list.into_iter().map(|r| Job::React(r, ok, value.clone())));
    }

    pub fn reject_promise(&mut self, o: Obj, error: Value) {
        self.settle_promise(o, error, false);
    }

    pub fn resolve_promise(&mut self, o: Obj, value: Value) {
        let Value::Obj(other) = value else { return self.settle_promise(o, value, true) };
        if other == o {
            let error = self.type_error("Chaining cycle detected for promise #<Promise>");
            return self.reject_promise(o, error);
        }
        match self.get_obj(other, n::then) {
            Ok(then) if self.is_callable(&then) => self.jobs.push_back(Job::Follow { promise: o, other: value, then }),
            Ok(_) => self.settle_promise(o, value, true),
            Err(e) => self.reject_promise(o, e),
        }
    }

    /// The value itself if it is a promise, or else one that has it.
    pub(crate) fn promise_from(&mut self, v: &Value) -> Res<Obj> {
        if let Value::Obj(o) = v {
            if matches!(self.obj(*o).kind, Kind::Promise(_)) {
                let class = self.get_obj(*o, n::constructor)?;
                if class.as_obj() == self.promise_class {
                    return Ok(*o);
                }
            }
        }
        let p = self.new_promise();
        self.resolve_promise(p, v.clone());
        Ok(p)
    }

    pub(crate) fn react(&mut self, o: Obj, reaction: Reaction) {
        let Some(p) = self.promise(o) else { return };
        p.handled = true;
        let job = match &mut p.state {
            State::Waiting(list) => return list.push(reaction),
            State::Done(v) => Job::React(reaction, true, v.clone()),
            State::Failed(v) => Job::React(reaction, false, v.clone()),
        };
        self.jobs.push_back(job);
    }

    /// Calls a function once the running script is finished.
    pub fn queue(&mut self, f: Value) {
        self.jobs.push_back(Job::Call(f));
    }

    /// Does all that was put off. To be called whenever no script runs.
    pub fn run_jobs(&mut self) {
        while let Some(job) = self.jobs.pop_front() {
            if self.stopped.is_some() {
                self.jobs.clear();
                return;
            }
            // While it runs, nobody else may know the promise that waits for its outcome.
            self.job = Some(job.clone());
            let result = self.run_job(job);
            self.job = None;
            if let Err(e) = result {
                if self.stopped.is_none() {
                    self.uncaught.push(e);
                }
            }
            self.heap.kept.clear();
        }
    }

    /// Errors that nobody caught, and those of promises that nobody looked at.
    pub fn take_uncaught(&mut self) -> Vec<(Value, Option<Obj>)> {
        let mut out: Vec<_> = std::mem::take(&mut self.uncaught).into_iter().map(|e| (e, None)).collect();
        for o in std::mem::take(&mut self.unhandled) {
            if let Some(Promise { state: State::Failed(e), handled: false }) = self.promise(o) {
                out.push((e.clone(), Some(o)));
            }
        }
        out
    }

    fn run_job(&mut self, job: Job) -> Res<()> {
        match job {
            Job::React(Reaction::Resume(co), ok, value) => {
                if self.coroutine(co).frame.is_some() {
                    self.resume_now(co, if ok { Mode::Next } else { Mode::Throw }, value)?;
                }
            }
            Job::React(Reaction::Then { done, failed, next }, ok, value) => {
                let handler = if ok { done } else { failed };
                let result = match self.is_callable(&handler) {
                    true => self.call(&handler, &Value::Undefined, &[value]),
                    false if ok => Ok(value),
                    false => Err(value),
                };
                if self.stopped.is_some() {
                    return Err(Value::Undefined);
                }
                match (next, result) {
                    (Some(Next::Promise(p)), Ok(v)) => self.resolve_promise(p, v),
                    (Some(Next::Promise(p)), Err(e)) => self.reject_promise(p, e),
                    (Some(Next::Other(f, _)), Ok(v)) | (Some(Next::Other(_, f)), Err(v)) => drop(self.call(&f, &Value::Undefined, &[v])?),
                    (None, _) => {}
                }
            }
            Job::Follow { promise, other, then } => {
                let (done, failed) = self.resolvers(promise);
                if let Err(e) = self.call(&then, &other, &[done, failed.clone()]) {
                    self.call(&failed, &Value::Undefined, &[e])?;
                }
            }
            Job::Drain(co) => drain(self, co)?,
            Job::Call(f) => drop(self.call(&f, &Value::Undefined, &[])?),
        }
        Ok(())
    }

    /// Two functions of which only the first call counts.
    pub fn resolvers(&mut self, promise: Obj) -> (Value, Value) {
        let once = self.heap.alloc(None, Kind::Boxed(promise.into()));
        let done = self.native_with(n::empty, 1, |vm, a| settle(vm, a, true), once.into(), Special::No);
        let failed = self.native_with(n::empty, 1, |vm, a| settle(vm, a, false), once.into(), Special::No);
        (done.into(), failed.into())
    }

    /// What `then` does. The result is a new promise.
    pub fn then(&mut self, promise: Obj, done: Value, failed: Value) -> Obj {
        let next = self.new_promise();
        self.react(promise, Reaction::Then { done, failed, next: Some(Next::Promise(next)) });
        next
    }
}

fn settle(vm: &mut Vm, a: &Args, ok: bool) -> Res {
    let value = a.get(vm, 0);
    if let Value::Obj(once) = a.data(vm) {
        if let Kind::Boxed(v) = &mut vm.obj_mut(once).kind {
            if let Value::Obj(p) = std::mem::replace(v, Value::Undefined) {
                if ok { vm.resolve_promise(p, value) } else { vm.reject_promise(p, value) }
            }
        }
    }
    Ok(Value::Undefined)
}

/// A promise of a class made by a script, and its functions.
fn capability(vm: &mut Vm, class: &Value) -> Res<(Value, Value, Value)> {
    let list = vm.array(vec![Value::Undefined, Value::Undefined]);
    let executor = vm.native_with(
        n::empty,
        2,
        |vm, a| {
            let both = vec![a.get(vm, 0), a.get(vm, 1)];
            if let Value::Obj(list) = a.data(vm) {
                vm.obj_mut(list).kind = Kind::Array(both);
            }
            Ok(Value::Undefined)
        },
        list.into(),
        Special::No,
    );
    let promise = vm.construct(class, &[executor.into()], class)?;
    let both = vm.list_from(&list.into())?;
    if !both.iter().all(|f| vm.is_callable(f)) {
        return Err(vm.type_error("Promise resolve or reject function is not callable"));
    }
    Ok((promise, both[0].clone(), both[1].clone()))
}

fn this_promise(vm: &mut Vm, a: &Args) -> Res<Obj> {
    match a.this {
        Value::Obj(o) if matches!(vm.obj(o).kind, Kind::Promise(_)) => Ok(o),
        _ => Err(vm.type_error("The receiver is not a promise")),
    }
}

/// The answer to the request an async generator works on.
pub(crate) fn answer_request(vm: &mut Vm, co: Obj, result: Result<Value, Value>, done: bool) {
    let c = vm.coroutine(co);
    c.done |= done;
    let Some((_, _, promise)) = c.queue.pop_front() else { return };
    if !c.queue.is_empty() {
        vm.jobs.push_back(Job::Drain(co));
    }
    match result {
        Ok(v) => {
            let v = vm.iter_result(v, done);
            vm.resolve_promise(promise, v);
        }
        Err(e) => vm.reject_promise(promise, e),
    }
}

fn drain(vm: &mut Vm, co: Obj) -> Res<()> {
    let c = vm.coroutine(co);
    let Some((mode, value, promise)) = c.queue.front().cloned() else { return Ok(()) };
    if !c.started && mode != Mode::Next {
        c.done = true;
    }
    if !c.done {
        vm.resume_now(co, mode, value)?;
        return Ok(());
    }
    (c.frame, c.stack) = (None, Vec::new());
    match mode {
        Mode::Next => answer_request(vm, co, Ok(Value::Undefined), true),
        Mode::Throw => answer_request(vm, co, Err(value), true),
        Mode::Return => {
            vm.coroutine(co).queue.pop_front();
            let source = vm.promise_from(&value)?;
            let wrap = vm.native(n::empty, 1, |vm, a| {
                let v = a.get(vm, 0);
                Ok(vm.iter_result(v, true))
            });
            vm.react(source, Reaction::Then { done: wrap.into(), failed: Value::Undefined, next: Some(Next::Promise(promise)) });
            if !vm.coroutine(co).queue.is_empty() {
                vm.jobs.push_back(Job::Drain(co));
            }
        }
    }
    Ok(())
}

fn request(vm: &mut Vm, a: &Args, mode: Mode) -> Res {
    let value = a.get(vm, 0);
    let promise = vm.new_promise();
    let co = match a.this {
        Value::Obj(o) if matches!(&vm.obj(o).kind, Kind::Coroutine(c) if c.kind == CoroutineKind::AsyncGenerator) => o,
        _ => {
            let error = vm.type_error("The receiver is not an async generator");
            vm.reject_promise(promise, error);
            return Ok(promise.into());
        }
    };
    let c = vm.coroutine(co);
    c.queue.push_back((mode, value, promise));
    if c.queue.len() == 1 {
        drain(vm, co)?;
    }
    Ok(promise.into())
}

/// `next` of an ordinary iterator that an async loop goes through.
pub(crate) fn next_of_sync(vm: &mut Vm, a: &Args) -> Res {
    let Value::Obj(this) = a.this else { return Ok(Value::Undefined) };
    let Kind::Boxed(inner) = &vm.obj(this).kind else { return Ok(Value::Undefined) };
    let inner = inner.clone();
    let promise = vm.new_promise();
    match vm.advance(&inner)? {
        Some(v @ Value::Obj(_)) => {
            let source = vm.promise_from(&v)?;
            let wrap = vm.native(n::empty, 1, |vm, a| {
                let v = a.get(vm, 0);
                Ok(vm.iter_result(v, false))
            });
            vm.react(source, Reaction::Then { done: wrap.into(), failed: Value::Undefined, next: Some(Next::Promise(promise)) });
        }
        other => {
            let done = other.is_none();
            let result = vm.iter_result(other.unwrap_or(Value::Undefined), done);
            vm.resolve_promise(promise, result);
        }
    }
    Ok(promise.into())
}

pub(crate) fn close_sync(vm: &mut Vm, a: &Args) -> Res {
    if let Value::Obj(this) = a.this {
        if let Kind::Boxed(inner) = &vm.obj(this).kind {
            let inner = inner.clone();
            vm.close_iterator(&inner)?;
        }
    }
    Ok(vm.iter_result(Value::Undefined, true))
}

pub(crate) fn install(vm: &mut Vm) {
    let proto = vm.protos.promise;
    let class = crate::builtins::class(vm, "Promise", 1, proto, |vm, a| {
        let f = a.get(vm, 0);
        let Some(new_target) = &a.new_target else { return Err(vm.type_error("Promise constructor cannot be invoked without 'new'")) };
        if !vm.is_callable(&f) {
            let what = vm.show(&f);
            return Err(vm.type_error(format!("Promise resolver {what} is not a function")));
        }
        let proto = vm.proto_for(new_target, vm.protos.promise)?;
        let promise = vm.new_promise();
        vm.obj_mut(promise).proto = Some(proto);
        let (done, failed) = vm.resolvers(promise);
        if let Err(e) = vm.call(&f, &Value::Undefined, &[done, failed.clone()]) {
            if vm.stopped.is_some() {
                return Err(e);
            }
            vm.call(&failed, &Value::Undefined, &[e])?;
        }
        Ok(promise.into())
    });
    vm.promise_class = Some(class);
    crate::builtins::species(vm, class);
    crate::builtins::methods(vm, class, &[
        ("resolve", 1, |vm, a| {
            let v = a.get(vm, 0);
            if a.this.as_obj() == vm.promise_class {
                return Ok(vm.promise_from(&v)?.into());
            }
            if let Value::Obj(o) = v {
                if matches!(vm.obj(o).kind, Kind::Promise(_)) {
                    let class = vm.get_obj(o, n::constructor)?;
                    if vm.strict_equals(&class, &a.this) {
                        return Ok(v);
                    }
                }
            }
            let (promise, done, _) = capability(vm, &a.this)?;
            vm.call(&done, &Value::Undefined, &[v])?;
            Ok(promise)
        }),
        ("reject", 1, |vm, a| {
            let v = a.get(vm, 0);
            if a.this.as_obj() == vm.promise_class {
                let p = vm.new_promise();
                vm.reject_promise(p, v);
                return Ok(p.into());
            }
            let (promise, _, failed) = capability(vm, &a.this)?;
            vm.call(&failed, &Value::Undefined, &[v])?;
            Ok(promise)
        }),
        ("withResolvers", 0, |vm, a| {
            let (promise, done, failed) = capability(vm, &a.this)?;
            let o = vm.object();
            vm.put(o, n::promise, promise, ALL);
            vm.put(o, n::resolve, done, ALL);
            vm.put(o, n::reject, failed, ALL);
            Ok(o.into())
        }),
    ]);
    crate::builtins::methods(vm, proto, &[("then", 2, |vm, a| {
        let p = this_promise(vm, a)?;
        let (done, failed) = (a.get(vm, 0), a.get(vm, 1));
        let class = vm.get_obj(p, n::constructor)?;
        if class.is_undefined() || class.as_obj() == vm.promise_class {
            return Ok(vm.then(p, done, failed).into());
        }
        let class = match class {
            Value::Obj(c) => match vm.get_obj(c, n::sym_species)? {
                v if v.is_nothing() => vm.promise_class.into(),
                v => v,
            },
            _ => return Err(vm.type_error("The constructor of the promise is not an object")),
        };
        let (promise, f, g) = capability(vm, &class)?;
        vm.react(p, Reaction::Then { done, failed, next: Some(Next::Other(f, g)) });
        Ok(promise)
    })]);
    let proto = vm.protos.async_generator;
    crate::builtins::methods(vm, proto, &[
        ("next", 1, |vm, a| request(vm, a, Mode::Next)),
        ("return", 1, |vm, a| request(vm, a, Mode::Return)),
        ("throw", 1, |vm, a| request(vm, a, Mode::Throw)),
    ]);
}
