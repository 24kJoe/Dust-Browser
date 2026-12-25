# Dust

A simple web browser for Windows 11, written in Rust on top of Microsoft Edge WebView2.

- `crates/browser-core`: address parsing, HTTPS-first, permission and download rules, storage
- `crates/browser`: the window, tabs and engine setup; `ui/` is the interface page
- `installer`: the Inno Setup script

## Build

    cargo test --workspace
    cargo build --release --locked
    tools\InnoSetup\ISCC.exe installer\dust.iss

The installer is written to `dist\DustSetup.exe`.

## Test the real browser

    cargo build
    node tests\drive.mjs

This runs off-screen. Add `--keys` to also test the keyboard shortcuts, which takes over the screen and keyboard for a few seconds.

## Your data

History, favorites, settings, open tabs and website data are kept in `%LOCALAPPDATA%\Dust`. Dust was first called "Browser"; data saved under that name moves over the first time Dust starts. Uninstalling leaves that folder in place; delete it to remove everything.
