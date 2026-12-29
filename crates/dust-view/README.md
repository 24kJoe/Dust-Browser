# Dust View

A reusable Rust component for hosting Microsoft WebView2 in a Windows window. It provides a small API for navigation, HTML, sizing and visibility. Rendering and JavaScript execution are supplied by the installed WebView2 Runtime.

## Host requirements

Use Windows with the WebView2 Runtime installed. Initialize COM as a single-threaded apartment on the window's UI thread and run a Windows message loop. Create and use the view on that thread. Keep the DustView alive until the parent window is destroyed.

Add the component to your Cargo dependencies using its path, or use `dust-view = { path = "crates/dust-view" }` from a package at the workspace root.

## Lifecycle

1. Call `dust_view::create_environment` with a writable data directory, a loader directory and a completion callback. The callback receives a WebView2 environment or a Windows error.
2. In that callback, call `DustView::create` with the environment, the parent HWND and a completion callback. Both creation functions can also return an immediate error.
3. Retain the resulting view in your window state. Call `resize` with a RECT in parent client coordinates and `navigate` with a URL.
4. On window resize, call `resize` again. Use `go_back`, `go_forward`, `reload`, `load_html` and `set_visible` as needed.
5. Drop the view before destroying the parent window. Dropping closes the controller.

The `core` method exposes the underlying WebView2 interface for additional features. The component uses the workspace loader, including its GNU loader support.

## Build check

From the Dust-Browser workspace with a Windows Rust toolchain and linker available, run `cargo check -p dust-view`.

This component is an independent library. Dust's existing browser continues to use its current host implementation.

## On the Mac

`src/mac` is Dust's window on macOS, with Chromium through CEF. It has another shape than the Windows part: `run` opens the one window and calls back through the trait `Host`. See [docs/mac.md](../../docs/mac.md).
