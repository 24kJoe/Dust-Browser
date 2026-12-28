# Dust

A simple web browser for Windows 11, written in Rust on top of Microsoft Edge WebView2.

- `crates/dust-view`: reusable Windows WebView2 host component, with its own navigation and sizing API. See its README for integration.
- `crates/browser-core`: address parsing, HTTPS-first, permission and download rules, storage
- `crates/browser`: the window, tabs and engine setup; `ui/` is the interface page
- `crates/setup`: the installer and the uninstaller, one program with its own window
- `shipping`: makes and signs releases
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

## Releases and updates

An installed Dust looks for newer versions among the [releases of this project on GitHub](https://github.com/24kJoe/Dust-Browser/releases), twice a day at most. It sends nothing about the person or the computer. `DUST_RELEASES=owner/name` while building points it to another project.

A release only counts with a signature made with the maker's own key. Until there is one, Dust says in Settings > Updates that it can't be updated. Once, before the first release:

    node shipping/new-key.mjs

The secret half goes to `.dust` in your home folder. Keep a copy somewhere safe, and never add it to the project. The public half, `crates/browser/update-key.txt`, belongs in the project. Copies built before that have to be installed by hand once.

For every release, raise the version in `crates/browser/Cargo.toml` and `crates/setup/Cargo.toml` (`1.2.0`, `1.2.0-beta.1` or `1.2.0-nightly.20261226` choose the channel), write what is new into a text file, and run:

    node shipping/make.mjs --notes=notes.txt

It says which files to add to the release on GitHub, and which tag it needs. `--target=aarch64-pc-windows-msvc` adds an installer for ARM; that one needs Microsoft's linker.

Before an update takes the place of the installed version, Dust checks the signature and the file, and the new program has to start on this computer. If its window doesn't open after that, the earlier version comes back. It also stays beside the new one, for "Go back" in the settings.

### Signing for Windows

Without a certificate, Windows warns people who download the installer. `shipping/make.mjs` signs Dust, the uninstaller and the installer when `DUST_SIGN` has the command for one file, such as Microsoft's `signtool` with a time stamp:

    $env:DUST_SIGN = 'signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /sha1 <certificate> {file}'

The certificate comes from a certificate authority or from Azure Artifact Signing, and both cost money and check who you are. Even a signed file has to earn SmartScreen's trust with time.

## Ads and unwanted pages

Dust fetches public lists of advertisers, trackers and betting sites (EasyList, EasyPrivacy, the Arabic list, uBlock Origin's filters and StevenBlack's gambling hosts) and checks pages against them on this computer. Each list keeps its own license.

## Tests and released builds

The tests only take debug builds. Those keep their windows off the screen and away from the real Dust; a released one would not, so the tests refuse it.

## The look of the interface

Buttons, lists, ticks, switches, sliders and rows of choices are made in one place: `crates/browser/ui/kit.css` has their looks, sizes and movement, and `kit.js` makes them. The window, the menus and the notices all use these. A page only says where they stand, so a change there reaches all of Dust. A test looks through every page of the settings for a control that is made differently.

## Icons

The icons are a font of our own. They are drawn as text in `design/icons/icons.txt`; `python design\icons\make.py` makes `crates/browser/ui/icons.ttf` out of them. Many follow [Lucide](https://lucide.dev) (ISC License).

## Languages

Dust speaks English, Arabic (from right to left) and Spanish. It follows Windows until you choose one in Settings > Appearance. All texts are in `crates/browser-core/words.txt`.

## Your data

History, favorites, settings, open tabs and website data are kept in `%LOCALAPPDATA%\Dust`. Dust was first called "Browser"; data saved under that name moves over the first time Dust starts. Passwords are locked with the Windows account. Every profile has its own folder, with its own look and shortcuts. Uninstalling leaves that folder in place, unless you ask the uninstaller to delete your data too.
