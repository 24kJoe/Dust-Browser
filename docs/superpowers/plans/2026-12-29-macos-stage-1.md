# Dust for macOS, stage 1: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** A `Dust.app` that opens Dust's real interface on a Mac, loads websites, and has working tabs and a working address bar.

**Architecture:** `crates/dust-view` holds all CEF code (windows, page views, own pages, bridge). `crates/dust-mac` holds a small stand-in for the browser's logic with no engine or Mac types in it, so its tests run on Windows too, and a thin `main` that joins both. A Node script puts the app together; another drives it on a real Mac.

**Tech stack:** Rust 2024, `cef` 158.1.1+158.0.7, `objc2` 0.6 with `objc2-app-kit` and `objc2-foundation` 0.3, Node for scripts, GitHub Actions `macos-15` (Apple chip).

**Spec:** [Dust for macOS](../specs/2026-12-29-macos-design.md)

## Global constraints

- Work only on the branch `macos`. No push, pull request or CI run without the user's yes.
- Nothing in `crates/browser` or `crates/browser/ui` changes. What the Mac needs otherwise in the interface is added while serving it.
- `cargo build --locked` and `cargo test --workspace --locked` on Windows don't download or build CEF.
- Own pages are at `https://browser-ui.invalid/` with the same three security headers as on Windows.
- The bridge exists only in views made for own pages. Every message is checked for its view, its frame and its address.
- The sandbox stays on. The debugging port exists only in debug builds.
- Apple chips only, `LSMinimumSystemVersion` 13.0, CEF pinned and its archive checked against a fixed hash.
- No certificate error is ever passed over; permissions and downloads are refused in this stage.

## Review focus

1. A plain `http://` address, typed or linked: goes to https first; asks before http (`an_http_address_is_upgraded`, `a_failed_upgrade_asks`).
2. Events from a tab that was closed meanwhile: ignored (`events_of_a_closed_tab_do_nothing`).
3. Closing the tab in front, the first, the last: a neighbour comes to the front; without tabs the window closes (`closing_picks_a_neighbour`, `closing_the_last_tab_closes_the_window`).
4. Garbled or unknown messages from the interface: ignored without a crash (`unknown_messages_do_nothing`).
5. A website that goes to, frames or opens `browser-ui.invalid`, or looks for `chrome.webview`: gets nothing (`websites_never_reach_own_pages`, and in `tests/mac.mjs`).

---

### Task 1: Dust View on this branch, with a place for the Mac

**Files:** Create `crates/dust-view/{Cargo.toml,README.md,src/lib.rs,src/windows.rs}`, `crates/dust-mac/{Cargo.toml,src/lib.rs,src/main.rs,src/bin/dust-mac-helper.rs}`; modify `Cargo.toml`, `Cargo.lock`.

**Produces:** crate `dust-view` with the Windows API of `main` unchanged; feature `dox` on both crates, which skips the engine's download for type-checking.

- [x] Take `crates/dust-view` from `main` byte for byte and commit it alone; then move the code to `src/windows.rs` behind `cfg(windows)`, with `cef` and `objc2*` only for `cfg(target_os = "macos")`.
- [x] `cargo check -p dust-view --locked` on Windows passes; `cargo tree -p dust-view` lists no `cef`.
- [x] `cargo check --target aarch64-apple-darwin -p dust-mac --features dox --locked` passes on Windows.
- [x] Commit.

### Task 2: Own pages without an engine

**Files:** `crates/dust-mac/src/files.rs`, `crates/dust-mac/src/mac.css`.

**Produces:** `files::find(path: &str) -> Option<File>` with `File { body: Cow<'static, [u8]>, kind: &'static str }`; `files::ORIGIN`, `files::HEADERS: [(&str, &str); 3]`.

- [x] Tests first: every `src`, `href` and `url(...)` in `index.html`, `menu.html` and their style sheets is found; unknown names, `..` and queries are not; `words.js` starts with `const LANG = "en"`; the headers equal the text of `UI_HEADERS` in `crates/browser/src/engine.rs`.
- [x] Serve the files with `include_str!`/`include_bytes!` from `../../browser/ui`. `mac.css` goes at the end of `ui.css`: hides the caption buttons and what this stage can't do, keeps 78px free for the Mac's three buttons.
- [x] Tests pass; commit.

### Task 3: The stand-in

**Files:** `crates/dust-mac/src/model.rs`, tests in the same file.

**Produces:**

```rust
pub enum Action { Create { tab: TabId, url: String }, Load { tab: TabId, url: String }, Back(TabId), Forward(TabId), Reload(TabId), Stop(TabId), Remove(TabId), Show(Option<TabId>), Send(String), Menu(String), CloseMenu, FocusPage, CloseWindow }
pub enum PageEvent { Address(String), Title(String), Loading { on: bool, back: bool, forward: bool }, Loaded { secure: bool }, Failed { name: String, url: String }, Crashed, Open(String) }
impl Model {
    pub fn new(dark: bool) -> Self;
    pub fn heard(&mut self, message: &str) -> Vec<Action>;        // Dust's window
    pub fn menu_heard(&mut self, message: &str) -> Vec<Action>;   // the menu's page
    pub fn page(&mut self, tab: TabId, event: PageEvent) -> Vec<Action>;
    pub fn may_go(&mut self, tab: TabId, url: &str, by_person: bool) -> (bool, Vec<Action>);
    pub fn shortcut(&mut self, name: &str) -> Vec<Action>;
    pub fn room(&self, width: i32, height: i32, scale: f64) -> Rect;   // where the page goes, in points
}
```

- [x] Tests first, for everything under "Review focus" and: `typed_words_become_a_search`, `a_new_tab_is_in_front`, `the_lock_needs_a_loaded_secure_page`, `only_changes_are_sent`, `the_page_goes_below_the_toolbar`.
- [x] Implement with `browser_core::{address, https_policy, look, words}`; names of failures as in `crates/browser/src/app/frame.rs`.
- [x] Try the real interface with this model in a browser on Windows (a throwaway server outside the repository): no script errors, tabs and address bar work.
- [x] Commit.

### Task 4: Dust View's Mac side

**Files:** `crates/dust-view/src/mac/{mod,app,bridge,own,page,window}.rs`.

**Produces:**

```rust
pub struct Start { pub data: PathBuf, pub debug_port: u16, pub quiet_keychain: bool }
pub trait Host { fn ready(&self); fn own_page(&self, path: &str) -> Option<(Cow<'static, [u8]>, &'static str)>; fn own_headers(&self) -> &'static [(&'static str, &'static str)];
    fn heard(&self, from: Own, message: &str); fn page(&self, page: u32, event: PageEvent); fn may_go(&self, page: u32, url: &str, by_person: bool) -> bool;
    fn laid_out(&self); fn command(&self, name: &str); }
pub fn run(start: Start, host: Rc<dyn Host>) -> Result<(), String>;
pub fn run_helper();
```

and `Window` with `open`, `size`, `scale`, `send`, `create_page`, `show_page`, `page(u32)`, `remove_page`, `show_menu`, `close`.

- [x] One window without title bar but with the Mac's buttons; the interface fills it; each page is an overlay view, Alloy style; the menu is a small borderless window.
- [x] The bridge as in the spec: made in the helper for marked views at the own origin only; text goes both ways as process messages.
- [x] A menu bar with Quit, New Tab, Close Tab, Reload, Open Location, and the editing commands, which on the Mac need menu entries to have keys.
- [x] Type-check for the Mac passes without warnings; Windows still builds; commit.

### Task 5: The app, its package and the experiment

**Files:** `crates/dust-mac/src/main.rs`, `crates/dust-mac/src/bin/dust-mac-experiment.rs`, `shipping/mac.mjs`.

- [x] `main` turns `Action`s into calls on `Window`. Actions are carried out after the model is free again, because the engine calls back at once.
- [x] The experiment: a window with two frameless child windows, each with a Chrome-style page. Prints one line of JSON: whether both loaded, followed a move of the parent, and whether an unpacked extension ran.
- [x] `node shipping/mac.mjs [--release] [--experiment]`: fetches the pinned engine and checks its hash, builds, lays out the app with five helpers, writes `Info.plist`s, signs from the inside out. `--check` tests its pure parts on any system.
- [x] Commit.

### Task 6: The test on a real Mac

**Files:** `tests/mac.mjs`, `.github/workflows/mac.yml`, `docs/mac.md`.

- [x] `tests/mac.mjs` starts `Dust.app` with its own data folder and a local server, through the debugging port: interface shown; address typed; page loaded; a second tab opened, switched, closed; back, forward, reload; bridge missing on a website, in a frame, and at `browser-ui.invalid`; the menu opens and its line works; pictures of the window.
- [x] The workflow runs only on pushes to `macos` and by hand, with read-only rights and pinned actions.
- [x] `docs/mac.md`: how to build, test, and what has been tried on which Mac.
- [x] Commit. Then `cargo test --workspace --locked`, `cargo build --locked` and `node tests/all.mjs` on Windows.

On Windows all of this was checked as far as it can be there. Nothing has been built or run on a Mac yet.

### Task 7: Review, then ask

- [x] Review the whole branch, fix what is found.
- [ ] Ask the user before the branch is uploaded. Only the run there proves the milestone.
