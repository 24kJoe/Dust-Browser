//! Reads scripts, one path per line of the input, and says which ones have mistakes.

use dust_js::{Env, Vm};

fn main() {
    let mut vm = Vm::new(Env::default(), Box::new(()));
    let (mut good, mut bytes) = (0, 0);
    let started = std::time::Instant::now();
    for path in std::io::stdin().lines().map_while(Result::ok) {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        bytes += text.len();
        // As a function, so that nothing runs.
        let (as_script, as_module) = (vm.check(&format!("(function(){{{text}\n}})"), false), vm.check(&text, true));
        match (as_script, as_module) {
            (Err(a), Err(b)) => println!("{path}: {a} / {b}"),
            _ => good += 1,
        }
    }
    eprintln!("{good} good, {} KB, {:.0} ms", bytes / 1024, started.elapsed().as_secs_f64() * 1000.0);
}
