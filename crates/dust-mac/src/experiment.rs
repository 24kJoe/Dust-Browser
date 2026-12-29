//! Could Dust have Chrome's extensions on the Mac? They need Chrome's own style of page, of which only one fits into a window.
//! This tries two of them in windows without a frame, that hang on one window. It prints one line of JSON, and is no part of Dust.

#[cfg(target_os = "macos")]
fn main() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = format!("http://{}/", listener.local_addr().expect("the port"));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.read(&mut [0; 4096]);
            let body = "<!doctype html><title>plain</title>A page.";
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    let folder = std::env::temp_dir().join(format!("dust-experiment-{}", std::process::id()));
    let extension = folder.join("extension");
    std::fs::create_dir_all(&extension).expect("a folder for the trial");
    std::fs::write(extension.join("manifest.json"), r#"{"manifest_version":3,"name":"Trial","version":"1","content_scripts":[{"matches":["http://127.0.0.1/*"],"js":["it.js"]}]}"#).expect("the extension");
    std::fs::write(extension.join("it.js"), "document.title = 'extended';").expect("the extension");
    let result = dust_view::run_experiment(&folder.join("data"), &extension, &address);
    // Only what this very run made.
    let _ = std::fs::remove_dir_all(&folder);
    match result {
        Ok(line) => println!("{line}"),
        Err(problem) => {
            eprintln!("{problem}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
