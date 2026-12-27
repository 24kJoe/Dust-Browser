# Browser forms, restoration and startup

## Implementation

- General WebView2 autofill and its password-saving UI stay disabled. Dust renders form suggestions in its own native popup, with the selected theme, keyboard navigation, prefix filtering and a remove button.
- Ordinary form entries respect Settings → Passwords → Remember form entries (off by default). Only fields edited through trusted input are considered. Password, OTP, card and search fields are excluded. Entries are sealed with the existing Windows-account protection and stored in the profile's `form-fill.json`, scoped to the exact origin and field key. Private windows neither read nor write these entries. Deleting form entries clears both Dust's list and older engine-managed entries.
- Password prompts remain in the browser chrome until answered. The save form opens in a native popup on the opposite side from site information; dismissing it leaves a small review bar. Dynamically inserted forms and SPA transitions are observed without a reload.
- Session snapshots retain blank group members, internal pages and pending navigations. Failed writes are retried on the next refresh. Restored internal pages do not create website controllers.
- The native startup window paints a skeleton before WebView2 initialization. The most recently used profile is prepared after the visible interface has had 1.5 seconds to settle, respecting the existing memory and stay-ready settings. An interface or menu that has not finished loading cannot be suspended: premature suspension was leaving prewarmed profiles with an empty document and no Ready message. Engine initialization for a completely new profile still has a cost; a ready profile reuses its running process.
- View Source reads the original HTML from the current page's resource cache without repeating a network request. The source is shown as inert text in Dust's own themed viewer with search and wrapping. Source snapshots are temporary tools, not session content.

## Reproduction and verification

The available native toolchain is GNU/MSYS2:

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p browser --locked
cargo +stable-x86_64-pc-windows-gnu test -p browser-core --locked
node tests/drive.mjs --part=21
node tests/drive.mjs --part=14
```

The native driver creates temporary profiles and serves local fixture pages. On this machine WebView2 tests need execution outside the filesystem sandbox. Part 21 covers encrypted ordinary form storage, matching, filling, disabling, deletion, origin/profile separation, private windows, SPA password saving and filling, the source viewer, tab/group/internal-page restoration after End Task and normal close, and profile/new-tab timings. Part 14 covers profile transfer, warm startup, background preparation and process lifecycle. The full runner executes part 21 after the parallel suites so startup measurements are not distorted by their work.

For the website:

```powershell
cd dust-browser-web
npm run typecheck
npm test
npx next build --webpack
```
