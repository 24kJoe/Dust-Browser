//! Runs the scripts in `tests/scripts`. What they should print was written by Node.js.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use dust_js::{Env, Value, Vm, methods};

type Lines = Rc<RefCell<Vec<String>>>;

fn vm() -> (Vm, Lines) {
    let lines = Lines::default();
    let mut vm = Vm::new(Env::default(), Box::new(lines.clone()));
    let global = vm.global;
    methods(&mut vm, global, &[("print", 1, |vm, a| {
        let mut out = Vec::new();
        for v in a.all(vm) {
            out.push(vm.to_text(&v)?);
        }
        vm.host.downcast_ref::<Lines>().unwrap().borrow_mut().push(out.join(" "));
        Ok(Value::Undefined)
    })]);
    (vm, lines)
}

/// Prints what a script gives, or its error.
fn eval(vm: &mut Vm, script: &str) -> String {
    let result = vm.run_script(script, "test.js", 1);
    if let Some(why) = &vm.stopped {
        return why.clone();
    }
    match result {
        Ok(v) | Err(v) => vm.to_text(&v).unwrap_or_else(|_| "?".into()),
    }
}

fn check(name: &str, script: &str, expected: &str, every: Option<u32>) {
    let (mut vm, lines) = vm();
    vm.limits.every = every;
    vm.limits.time = Duration::from_secs(60);
    if let Err(e) = vm.run_script(script, name, 1) {
        panic!("{name}: {}", vm.show(&e));
    }
    vm.run_jobs();
    let all = lines.borrow().join("\n");
    let lines: Vec<&str> = all.lines().collect();
    let wrong: Vec<String> = lines.iter().zip(expected.lines()).filter(|(a, b)| *a != b).map(|(a, b)| format!("  is      {a}\n  not     {b}")).collect();
    assert!(wrong.is_empty(), "{name}, every {every:?}: {} wrong\n{}", wrong.len(), wrong.join("\n"));
    assert_eq!(lines.len(), expected.lines().count(), "{name}, every {every:?}");
}

macro_rules! scripts {
    ($($name:ident)*) => { mod scripts { $(
        #[test]
        fn $name() {
            for every in [None, Some(1), Some(2), Some(7), Some(50)] {
                super::check(stringify!($name), include_str!(concat!("scripts/", stringify!($name), ".js")), include_str!(concat!("scripts/", stringify!($name), ".txt")), every);
            }
        }
    )* } };
}

scripts!(basics builtins shortcuts waiting);

#[test]
fn stops_what_does_not_end() {
    let run = |script: &str| {
        let (mut vm, _) = vm();
        vm.limits.time = Duration::from_millis(200);
        vm.limits.memory = 100 << 20;
        let result = eval(&mut vm, script);
        // Afterwards the next script can run.
        assert_eq!(eval(&mut vm, "1 + 1"), "2", "after {script}");
        result
    };
    for script in [
        "for (;;) {}",
        "try { for (;;) {} } catch (e) { 'caught' } finally { for (;;) {} }",
        "/(a+)+$/.test('a'.repeat(40) + 'b')",
        "[1, 2].forEach(() => { while (true); })",
        "new Promise(() => { for (;;) {} })",
        "[3, 2, 1].sort(() => { for (;;) {} })",
        "({ get a() { for (;;) {} } }).a",
    ] {
        assert_eq!(run(script), "The script takes too long.", "{script}");
    }
    for script in ["let a = []; for (;;) a.push([1, 2, 3])", "let s = 'x'.repeat(1000), a = []; for (let i = 0;; i++) a.push(s + i, (s + i).length && (s + i).charCodeAt(5))"] {
        assert!(["The script needs too much memory.", "The script takes too long."].contains(&run(script).as_str()), "{script}");
    }
    for script in ["(function f() { f() })()", "let o = { toString() { return '' + o } }; '' + o", "[1, 2].sort(function f() { return [2, 1].sort(f) })", "let a = []; for (let i = 0; i < 1e5; i++) a = [a]; JSON.stringify(a)", "let p = {}; for (let i = 0; i < 1e5; i++) p = new Proxy(p, {}); p.x"] {
        assert_eq!(run(script), "RangeError: Maximum call stack size exceeded", "{script}");
    }
    assert!(run("eval('('.repeat(1e5))").starts_with("SyntaxError"));
    assert!(run("new RegExp('('.repeat(1e5))").starts_with("SyntaxError"));
}

#[test]
fn errors_tell_where() {
    let (mut vm, _) = vm();
    let text = eval(&mut vm, "function f() {\n  return null.x;\n}\nlet s; try { f() } catch (e) { s = e.stack } s");
    assert_eq!(text.lines().take(3).collect::<Vec<_>>(), ["TypeError: Cannot read properties of null (reading 'x')", "    at f (test.js:2)", "    at test.js:4"]);
    assert_eq!(eval(&mut vm, "let a = 1;\nlet b = ;"), "SyntaxError: Unexpected \";\"");
}

#[test]
fn modules() {
    let (mut vm, lines) = vm();
    vm.set_module_loader(
        |_, name, _| Some(name.trim_start_matches("./").to_string()),
        |_, _, _| {},
    );
    vm.run_module("main.js");
    let files = [
        ("main.js", "import def, { count, add as plus, late } from './a.js'; import * as all from './a.js'; print(def, count, late()); plus(); print(count, Object.keys(all)); import('./b.js').then(m => print(m.b, m.default.name)); import('./none.js').catch(e => print('missing')); print(typeof import.meta, this);"),
        ("a.js", "import { b } from './b.js'; export let count = 1; export function add() { count++ } export default 'def'; export const late = () => b; export * from './b.js';"),
        ("b.js", "import { count } from './a.js'; try { count } catch (e) { print(e.name) } export const b = 'b'; export default class {}"),
    ];
    for _ in 0..5 {
        for url in vm.wanted_modules() {
            let file = files.iter().find(|f| f.0 == url).map(|f| f.1);
            vm.module_loaded(&url, file.ok_or("not there"));
        }
        vm.run_jobs();
    }
    assert_eq!(*lines.borrow(), ["ReferenceError", "def 1 b", "2 add,b,count,default,late", "object undefined", "b default", "missing"]);
}

/// Scripts with parts removed, doubled and swapped may do anything but panic.
#[test]
fn broken_scripts_do_no_harm() {
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(400);
    let mut seed: u64 = std::env::var("SEED").ok().and_then(|r| r.parse().ok()).unwrap_or(1);
    let mut random = move |below: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % below.max(1)
    };
    let head = include_str!("scripts/basics.js").split("\nt(").next().unwrap();
    let cases: Vec<&str> = [include_str!("scripts/basics.js"), include_str!("scripts/builtins.js"), include_str!("scripts/waiting.js")].iter().flat_map(|s| s.split("t(()=>").skip(1)).collect();
    for _ in 0..rounds {
        let mut parts: Vec<String> = Vec::new();
        for c in cases[random(cases.len())].chars() {
            match parts.last_mut() {
                Some(p) if c.is_alphanumeric() && p.ends_with(char::is_alphanumeric) => p.push(c),
                _ => parts.push(c.into()),
            }
        }
        let other = cases[random(cases.len())];
        for _ in 0..1 + random(3) {
            let (a, b) = (random(parts.len()), random(parts.len()));
            match random(4) {
                0 => drop(parts.remove(a)),
                1 => parts.insert(a, parts[b].clone()),
                2 => parts.swap(a, b),
                _ => parts[a] = other.split(|c: char| !c.is_alphanumeric()).nth(random(20)).unwrap_or("0").into(),
            }
            if parts.is_empty() {
                parts.push("1".into());
            }
        }
        let script = format!("{head}\nt(()=>{}", parts.concat());
        let (mut vm, _) = vm();
        vm.limits = dust_js::Limits { time: Duration::from_millis(100), memory: 50 << 20, every: Some(1 + random(9) as u32) };
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            eval(&mut vm, &script);
            vm.run_jobs();
        }));
        assert!(done.is_ok(), "this script: t(()=>{}", parts.concat());
    }
}

/// Each of these once took many times as much memory as scripts may have. The limit is small here,
/// so that even a mistake does no harm.
#[test]
fn memory_has_an_end() {
    for script in [
        "const a = []; while (true) a.push('x'.repeat(1e6).split(''))",
        "const a = []; while (true) a.push(new Array(1000).fill(a.length))",
        "const a = []; while (true) a.push('x'.repeat(1e6))",
        "const a = []; while (true) a.push([...'x'.repeat(1e6)])",
        "const a = []; for (let i = 0;; i++) { const t = 'x'.repeat(1e6) + i; t < 'a'; a[i] = t }",
        "const a = [1]; while (true) a.push(...a)",
        "let a = [1, 2]; while (true) a = a.concat(a)",
        "const a = []; while (true) a.push(new Uint8Array(1e6))",
        "const a = []; while (true) a.push(JSON.parse('[' + '{},'.repeat(1e5) + '1]'))",
        "JSON.parse('[' + '{},'.repeat(5e6) + '1]')",
        "'a,'.repeat(1e7).split(',')",
        "'a,'.repeat(1e7).split(/,/)",
        "[...'x'.repeat(2e7)]",
        "Array.from('x'.repeat(2e7))",
        "const m = new Map(); for (let i = 0;; i++) m.set(i, [i])",
        "const o = {}; for (let i = 0;; i++) o['name' + i] = i",
        "[1, 2, 3].forEach(() => { const a = []; while (true) a.push(new Array(1e4).fill(0)) })",
        "let f = () => {}; while (true) { const g = f, x = new Array(1000).fill(0); f = () => g(x) }",
        "'x'.repeat(2e7).replace(/x/g, () => 'yy').match(/y/g)",
        "'a'.replace('a', '$`'.repeat(1e6) + '$&'.repeat(1e6)); 'x'.repeat(1e6).replace(/$/, '$`'.repeat(1e6))",
    ] {
        let (mut vm, _) = vm();
        vm.limits.time = Duration::from_secs(3);
        vm.limits.memory = 32 << 20;
        let mut most = 0;
        for _ in 0..3 {
            let result = eval(&mut vm, script);
            assert!(result.contains("too much memory") || result.contains("too long") || result.contains("Error"), "{script}: {result}");
            most = most.max(vm.memory());
        }
        println!("{:4} MB  {script}", most >> 20);
        assert!(most < 200 << 20, "{script} used {} MB", most >> 20);
    }
}

#[test]
fn strict_scripts_know_the_global() {
    let (mut vm, _) = vm();
    assert_eq!(eval(&mut vm, "'use strict'; this.made = this.made || 5; made + ' ' + (this === globalThis) + ' ' + (function () { return this })()"), "5 true undefined");
    assert_eq!(eval(&mut vm, "(0, eval)('\"use strict\"; this === globalThis')"), "true");
}
