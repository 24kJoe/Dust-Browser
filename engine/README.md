# Dust View

A browser view for Windows with a rendering engine of its own, written in Rust from scratch. It does not use WebView2, Chromium, Electron, CEF, Gecko or any other browser engine, nor crates for HTML, CSS, layout or JavaScript.

It is a workspace of its own. Dust Browser does not depend on it, and building one never touches the other.

## Try it

From this folder, in PowerShell:

    .\cargo.ps1 run --release --example browser
    .\cargo.ps1 run --release --example browser -- --split https://en.wikipedia.org
    .\cargo.ps1 run --release --example timing -- https://en.wikipedia.org
    .\cargo.ps1 run --release --example snapshot -- https://example.com page.png 1000

The first opens a small browser with the [demo page](crates/dust-view/examples/demo.html), the second shows two views in one window, the third says how long a page takes, and the last draws a page into a PNG file without a window. `cargo.ps1` passes everything on to cargo; it also sets up the portable build tools beside the project, if they are there. With Microsoft's build tools installed, plain `cargo` does the same.

If PowerShell refuses to run scripts: `powershell -ExecutionPolicy Bypass -File cargo.ps1 run --release --example browser`.

## Use it in a program

```rust
use dust_view::{Bounds, DustView, Event};

let view = DustView::new(window, Bounds { x: 0, y: 40, width: 800, height: 560 })?;
view.on_event(|view, event| match event {
    Event::TitleChanged(title) => { /* … */ }
    Event::NewViewRequested(url) => { view.navigate(&url); }
    Event::DownloadRequested(file) => view.save(&file, &file.free_path(&folder)),
    _ => {}
});
view.navigate("example.com");
```

`window` is any `HWND`. The view is a child window of it, lives on the thread that made it, and needs that thread to run a message loop. Any number of views can exist at once. Heavy pages are much quicker with `#[global_allocator] static MEMORY: dust_view::Memory = dust_view::Memory;` in the program. Drop them before the program ends: a view left in a `static` or `thread_local!` goes after the threads it knows, and Windows may then take seconds to end the program.

| For | Use |
| --- | --- |
| Going places | `navigate`, `load_html`, `back`, `forward`, `reload`, `stop` |
| Asking | `url`, `title`, `is_loading`, `can_go_back`, `can_go_forward`, `scroll_position`, `selected_text` |
| Placing it | `set_bounds`, `set_visible`, `focus`, `hwnd` |
| The page | `scroll_to`, `set_zoom`, `select_all`, `copy` |
| Staying signed in | `open_profile`, before the first view; `save_profile`, `clear_profile` |
| Saving files | `save`, with the `Download` from an event; `downloads_folder` |
| Being told | `on_event`, with the events in `Event` |
| Pictures without a window | `snapshot`, `save_png` |

The view handles by itself: scripts, forms, links, the wheel, scroll bars, selecting by dragging and double click, Ctrl+C and Ctrl+A, arrows, Page Up and Down, Home, End, Space, F5, Ctrl+R, Esc, Alt+Left and Right, the back and forward buttons of a mouse, and zooming with Ctrl and the wheel, plus, minus or 0.

The view does **not** open new windows or mail programs, and saves no files. It tells the program with an event, which decides. When a page asks for a file to send, the view itself opens the window of Windows for that, and the page gets only what was chosen there.

The [example browser](crates/dust-view/examples/browser.rs) shows all of it in one file. It saves files in the folder for downloads, or in the one given with `--downloads=folder`.

## Test it

    .\cargo.ps1 test
    .\cargo.ps1 test -- --include-ignored

The second also runs tests that need the internet. The tests open windows, but never show them. Some tests run scripts that try to use up all memory; the engine stops them at 512 MB.

More: [how it works](docs/architecture.md), and [what is missing and what comes next](docs/roadmap.md).
