# Dust for macOS

Status: approved on 2026-12-29. Changed the same day because of a limit in CEF (see "Changed after approval"); the user approved that change too.

## Intent

In the user's words: "i want to make a macOS version for macbook", with "my own dust view", that people can download.

## Goals

- A `Dust.app` that looks and works like Dust on Windows, but follows the Mac's habits: Command instead of Ctrl, the three window buttons on the left, a menu bar.
- One Dust: the rules, the storage and the interface are shared with Windows, not copied.
- Dust on Windows goes on working exactly as before.

## Non-goals (first version)

Passwords, form filling, extensions, profiles, guest, importing, the assistant, accounts, screen time, split view, side tabs, casting, Intel Macs, the Mac App Store. The interface hides what a Mac build can't do yet; no button leads nowhere.

## Anti-goals

- Releasing Dust with an engine that never gets security fixes.
- Claiming SmartScreen's protection on the Mac. It doesn't exist there.
- A second copy of the app's logic that drifts away from the first.

## Approaches

1. **Chromium through CEF (picked).** The same engine family as WebView2. The interface was written for it, and CEF takes the DevTools calls that ad blocking and the page tools use. Costs: a large download, and engine fixes only reach people through a new Dust.
2. **Safari's engine (WKWebView).** Small, and Apple updates it. But it has no DevTools calls for the app, so blocking and page tools need rewriting. Extensions need macOS 15.4 and lack Chrome's blocking requests.

## How it is built

### Dust View

`crates/dust-view` (today only on `main`, around WebView2) becomes the one place that knows the engine:

| Part | Windows | Mac |
|---|---|---|
| `dust-view` | WebView2, as today | CEF 158 through the `cef` crate |
| `platform` (new, from `window.rs`) | Win32 | AppKit and CEF's own windows |
| `fetch` | WinHTTP, Windows cryptography | `NSURLSession`, Security framework |
| Everything else in `browser`, `browser-core`, `ui/` | shared | shared |

Dust View grows from its present calls to what the browser needs: messages to and from Dust's own pages, DevTools calls and events, zoom, sound, find, downloads, permissions, new windows, page dialogs. Its public types name neither Microsoft's nor CEF's. A request that waits for an answer (permission, download, dialog) becomes a Dust View object that refuses when it is dropped, as `events.rs` does now.

In the present code, `engine.rs`, `guard.rs`, `window.rs`, `tools.rs` and `main.rs` are tied to Windows. `app.rs` and `app/*.rs` are mostly logic, but hold window handles and engine objects and call them in many places. Those calls move behind Dust View and `platform`.

### The window on the Mac

- One CEF window without its own title bar, with the Mac's three buttons. Inside are layered views: Dust's interface fills the window, and the page lies over it, as on Windows.
- Pages use CEF's **Alloy style**: the page alone, without Chrome's own extras. Several of them fit into one window, one for each tab. It has no Chrome extensions.
- Menus, suggestions and questions use the same `menu.html` in a small borderless window.
- `app-region: drag` becomes CEF's draggable areas. The tab row leaves room for the three buttons.

### Changed after approval

The approved design wanted CEF's Chrome style for pages, because only that style supports Chrome extensions. CEF allows at most one such page in a window (`cef_types_runtime.h` and `browser_view_impl.cc`, branch 8127), so tabs can't be made that way. The ways left:

1. **Alloy style (picked).** Documented and tested by CEF for several pages in one window. No Chrome extensions.
2. **A small window without a frame for every tab**, held in place over Dust's window. It keeps the chance of extensions. CEF doesn't describe this use, and it could go wrong in full screen, between screens and when windows are switched.

Extensions were never part of the first version. Stage 1 also tries the second way in a small experiment on a real Mac, apart from the app. Its result decides whether extensions stay on the list for later. Only Dust View knows the style, so a later change stays inside it.

### Dust's own pages

They keep the address `https://browser-ui.invalid/` and their strict security header. Dust answers every request to it from inside the program. The few lines of `chrome.webview` that `ui/` uses are provided on the Mac by a small bridge. It exists **only** in views that Dust made for its own pages, and the program checks the view again for every message. Websites never see it.

### Data and security

- Data is in `~/Library/Application Support/Dust`, in the same files as on Windows. Data doesn't move between the two.
- Private windows use a store in memory only.
- HTTPS first, permission rules, download warnings and the block lists are shared. Certificate errors are never passed over.
- Chromium's sandbox stays on. The debugging port exists only in debug builds.
- Chromium keeps the key for its cookies in the Mac's Keychain. macOS may ask about that again after each unsigned build.

## What is different from Windows

- **No SmartScreen.** Dust's own lists still stop ads, trackers and betting sites, but no service warns about new scam sites or unknown programs. Dust must say so in its settings. macOS still checks downloaded apps itself, so Dust has to mark its downloads for that check.
- **Engine updates are our job.** CEF published three stable builds of one version in the first half of December 2026. Dust must follow the security fixes.
- **No Chrome extensions** with the style picked above, unless the experiment in stage 1 shows a way.
- **Not certain until tried:** protected films (Netflix), signing in to Google, passkeys. None of them is promised.
- **Size.** The engine's own compressed package is 106 to 141 MB for Apple chips, depending on the build. Dust's download will be near that.

## Stages

Each stage ends with something that can be tried, and with the Windows tests passing.

1. **Small Mac app (first milestone).** A Mac program, `crates/dust-mac`, with the Mac side of Dust View. It opens a window with Dust's real interface, the address bar, and tabs that open, switch and close; it goes back, forward and reloads. A small stand-in feeds the interface. `node tests/mac.mjs` checks this on a real Mac, with pictures of the window.
2. **One Dust.** The Windows app moves onto Dust View and `platform`, in small steps with the full browser tests after each. Then the same app logic runs on the Mac, and the stand-in is deleted.
3. **Everyday basics.** Homepage, bookmarks, history, downloads, private windows, settings, themes, ad blocking, find, zoom, menu bar, Command keys, texts and fonts for the Mac in all three languages.
4. **Ready to download.** Signed updates, a `.dmg`, signing, Apple's check, default browser, the website's download button. Needs the Apple Developer account.
5. **Later, each on its own:** passwords with the Keychain, extensions, profiles, importing, the assistant and accounts, Intel.

**Updates are in stage 4, before anyone downloads Dust.** They were first proposed for later, but a browser that carries its own Chromium isn't safe without them.

Stage 1 answers the open technical questions first. If layered views or the menu window don't work, work stops there and this design comes back with what was found.

## Testing

- Everything Mac is built and tested on GitHub's Macs with Apple chips, free for this public project. That needs a push, which happens only with the user's yes. Work goes on a branch of its own, `macos`, never on `main`.
- On every Mac run: the shared tests of `browser-core`, the build, opening the app, and `tests/mac.mjs`.
- On Windows: `cargo test --workspace --locked` and `node tests/all.mjs`.
- A GitHub Mac shows that Dust opens and works, not how it feels: trackpad, smoothness, battery, several screens and sound need a person with a MacBook. Every report says which of the two it was.

## First milestone is done when

- `Dust.app` is built on a Mac runner and opens there;
- it loads a website, opens, switches and closes tabs, and goes to an address typed into Dust's bar;
- a website can't reach the bridge of Dust's own pages, shown by a test;
- the Windows build and its tests still pass.

The app is only signed for local use then. On another Mac it needs "Open Anyway" in System Settings.

## Builder's calls

- Apple chips only; macOS 13 or newer, which is what CEF's documentation lists for its newest versions.
- CEF 158 with its matching `cef` crate, version pinned, the engine's file checked against a fixed hash.
- Distribution from the website and GitHub, not the App Store, whose rule 2.5.6 asks for WebKit.
- The first version's list of features (stages 1 to 3).
- `crates/dust-view` is brought over from `main` at the same path, so that the branches still merge.

## Sources

- CEF: <https://chromiumembedded.github.io/cef/branches_and_building>, <https://groups.google.com/g/cef-announce/c/s1WaovAopFo>, <https://cef-builds.spotifycdn.com/index.json>
- Rust bindings: <https://github.com/tauri-apps/cef-rs>
- Apple: <https://developer.apple.com/developer-id>, <https://developer.apple.com/app-store/review/guidelines/>, <https://support.apple.com/en-au/102445>
- GitHub's Macs: <https://docs.github.com/en/billing/concepts/product-billing/github-actions>
