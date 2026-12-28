//! Runs a script from a file and prints what it says with `print`.

use dust_js::{Env, Value, Vm, methods};

#[global_allocator]
static MEMORY: dust_memory::Memory = dust_memory::Memory;

fn main() {
    let mut vm = Vm::new(Env::default(), Box::new(()));
    let global = vm.global;
    methods(&mut vm, global, &[("print", 1, |vm, a| {
        let mut out = Vec::new();
        for v in a.all(vm) {
            out.push(vm.to_text(&v)?);
        }
        println!("{}", out.join(" "));
        Ok(Value::Undefined)
    })]);
    let path = std::env::args().nth(1).expect("the path of a script");
    let text = std::fs::read_to_string(&path).expect("the script can be read");
    let started = std::time::Instant::now();
    // Frees memory all the time when asked to, which finds mistakes.
    vm.limits.every = std::env::args().nth(2).and_then(|n| n.parse().ok());
    let result = vm.run_script(&text, &path, 1);
    vm.run_jobs();
    let mut failed = false;
    let uncaught = vm.take_uncaught().into_iter().map(|e| e.0);
    for e in result.err().into_iter().chain(uncaught) {
        failed = true;
        let stack = e.as_obj().and_then(|o| vm.get_named(o, "stack").ok()).filter(|s| !s.is_undefined());
        eprintln!("{}", vm.stopped.clone().unwrap_or_else(|| vm.show(&stack.unwrap_or(e))));
    }
    eprintln!("{:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    std::process::exit(failed as i32);
}
