# Dust on the Mac

This is the first stage of [the design](superpowers/specs/2026-12-29-macos-design.md): a window with Dust's own interface, tabs, the address bar and
websites in Chromium. It is not a release yet.

## What it can do

Tabs, the address bar with searches, back, forward, reload, the homepage, the menu, links that open a tab, full screen, the
warning before a connection that isn't secure, and light and dark. ⌘T, ⌘W, ⌘R, ⌘L, ⌘[, ⌘] and the usual keys of the Edit menu.

It says no to everything that a website would have to ask for, such as the camera, and to every download. It has no bookmarks,
history, passwords, ad blocking, settings or updates yet, and it doesn't remember the tabs. Chrome extensions don't work.

## Building it

On a Mac with an Apple chip and macOS 13 or later, with Xcode's command line tools, Rust, Node.js 22, CMake and Ninja:

    node shipping/mac.mjs
    open dist/mac/Dust.app

The first time, this downloads Chromium (about 140 MB) and checks that it is exactly the one that Dust was made for.
`--release` makes the app as people would get it, and `--installer` puts it into `Dust-mac.dmg`.

The app is only signed for the Mac that built it. On another Mac, people have to allow it in System Settings, under Privacy &
Security. Without that step it needs a signature and a check by Apple, for which one has to be in Apple's paid developer program.

## Testing it

    cargo test -p dust-mac --lib     # the logic, on every system
    node shipping/mac.mjs --check    # what the packaging makes, on every system
    node tests/mac.mjs               # the app itself, on a Mac, after a build without --release

`.github/workflows/mac.yml` does all of this on one of GitHub's Macs when the branch `macos` is pushed.

The Mac code can be checked on Windows without Chromium, with the feature `dox` and the target `aarch64-apple-darwin`. This finds
mistakes in types, and says nothing about whether the app works.

## Where things are

- `crates/dust-view/src/mac` is the only code that knows Chromium and the Mac.
- `crates/dust-mac/src/model.rs` decides what happens. It stands in for the logic of the Windows app, and knows no engine.
- `crates/dust-mac/src/files.rs` serves the same interface as on Windows, from `crates/browser/ui`.

## What has been tried on which Mac

Nothing so far. The code has only been checked and its logic tested on Windows.
