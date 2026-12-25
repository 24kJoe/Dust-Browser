# Dust

A simple web browser for Windows 11, written in Rust on top of Microsoft Edge WebView2.

- `crates/browser-core`: address parsing, HTTPS-first, permission and download rules, storage
- `crates/browser`: the window, tabs and engine setup; `ui/` is the interface page
- `crates/setup`: the installer and the uninstaller, one program with its own window
- `installer`: the earlier Inno Setup script

## Run

You need Windows 11 (it includes the WebView2 Runtime) and [Rust](https://rustup.rs). Run the commands in PowerShell from the project folder. In Git Bash, its own `link` can get in the way of Microsoft's linker.

With Visual Studio Build Tools and its "Desktop development with C++" workload:

    cargo run --locked

If that says `link.exe` was not found, install the workload, or use the GNU toolchain with [MSYS2](https://www.msys2.org) instead:

    rustup toolchain install stable-x86_64-pc-windows-gnu
    cargo +stable-x86_64-pc-windows-gnu run --locked

This needs `gcc` and `windres` from MSYS2 (package `mingw-w64-x86_64-gcc`), with `C:\msys64\mingw64\bin` in `PATH`.

The first build takes a few minutes. After that, `target\debug\dust.exe` can be opened directly. Options go after `--`:

    cargo run --locked -- --private
    cargo run --locked -- --data-dir D:\dust-test

`--private` opens a private window. `--data-dir` keeps the data in another folder, away from your real profile.

## Build

    cargo test --workspace
    cargo build --release --locked
    target\release\dust-setup.exe --pack target\release\dust.exe dist\DustSetup.exe

The last line puts Dust into the installer and writes it to `dist\DustSetup.exe`. No other tool is needed. An installer finds earlier copies by itself, also those Windows does not know: it brings the first one up to date, and removes the program files of the others. The data stays. `DustSetup.exe --quiet` installs without a window. With `--to D:\Programs` it goes into a folder of its own in there.

## Test the real browser

    cargo build
    node tests\drive.mjs

`node tests\setup.mjs` does the same for the installer and the uninstaller, in a folder of its own.

This runs off-screen. Add `--keys` to also test the keyboard shortcuts, which takes over the screen and keyboard for a few seconds.

## Ads and unwanted pages

Dust fetches public lists of advertisers, trackers and betting sites (EasyList, EasyPrivacy, the Arabic list, uBlock Origin's filters and StevenBlack's gambling hosts) and checks pages against them on this computer. Each list keeps its own license.

## Tests and released builds

The tests only take debug builds. Those keep their windows off the screen and away from the real Dust; a released one would not, so the tests refuse it.

## Icons

The icons are a font of our own. They are drawn as text in `design/icons/icons.txt`; `python design\icons\make.py` makes `crates/browser/ui/icons.ttf` out of them. Many follow [Lucide](https://lucide.dev) (ISC License).

## Languages

Dust speaks English, Arabic (from right to left) and Spanish. It follows Windows until you choose one in Settings > Appearance. All texts are in `crates/browser-core/words.txt`.

## Your data

History, favorites, settings, open tabs and website data are kept in `%LOCALAPPDATA%\Dust`. Dust was first called "Browser"; data saved under that name moves over the first time Dust starts. Passwords are locked with the Windows account. Every profile has its own folder, with its own look and shortcuts. Uninstalling leaves that folder in place, unless you ask the uninstaller to delete your data too.
