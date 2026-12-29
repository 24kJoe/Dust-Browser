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

On GitHub's Macs (macOS 15, Apple chip), on 29 December 2026: Dust builds, installs from `Dust-mac.dmg` and starts. Of the 11 checks in `tests/mac.mjs`, 10 passed. A page that asked for the whole screen didn't get it; whether that is the test's artificial click or Dust itself is still to be seen.

Nobody has used it by hand on a MacBook yet, and the first opening with "Open Anyway" has not been tried.

## Giving it to people

The installer has about 170 MB. GitHub takes no file above 100 MB into a repository, so it can't lie in the website like the one for Windows. It goes to GitHub Releases, where nobody needs an account to download it and it stays.

1. Push a tag like `mac-v0.15.2`, with the version in `crates/dust-mac/Cargo.toml`. This publishes: `.github/workflows/mac-release.yml` takes the installer that `mac.yml` made, installed and started on a Mac from the same code, and makes the release with it. It doesn't look at the browsing tests: read those first, and name what fails in `shipping/notes-mac.md`.
2. `node shipping/mac-site.mjs --version=0.15.2 --test` fetches the published file, checks it and tells the website about it. Without `--test` the website no longer calls it a test version.
3. Deploy the website. Its address `/api/v1/downloads/mac` always leads to the newest installer.

Dust on Windows looks through the same releases for its updates. It takes only those whose tag is a version and that carry `dust-update.json` with its signature. The Mac's have neither. Tests in `crates/browser-core/src/update.rs` and `dust-browser-web/tests/api.test.mjs` hold on to that.

## Without "Open Anyway"

The Mac asks people to allow Dust by hand because Apple doesn't know it. To end that:

- Membership in the Apple Developer Program, which costs money every year. Only the owner can join, with their own Apple account.
- A "Developer ID Application" certificate from it, to sign the app and its helpers. `shipping/mac.mjs` signs without one today. It would also need Apple's hardened runtime, with the few exceptions that Chromium needs.
- Notarization: each installer is sent to Apple, which looks for malware and answers, mostly within minutes. The answer is then attached to the file.
- The certificate and the key for this belong into the secrets of the repository at GitHub, never into the code.
