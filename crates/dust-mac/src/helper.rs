//! The program that Chromium starts beside Dust, once for each kind of its work.

#[cfg(target_os = "macos")]
fn main() {
    if let Err(problem) = dust_view::run_helper() {
        eprintln!("Dust Helper: {problem}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
