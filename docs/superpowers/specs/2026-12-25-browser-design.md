# Browser design

Status: approach and design approved in chat, 2026-12-25.

## Intent
In the user's words: a browser "that I can use like Chrome", that they "actually can download and use", "very secure", and "simple like Safari".

## Goals
- Everyday browsing on Windows 11, installed with a normal installer.
- Secure defaults that need no setup.
- A quiet, Safari-like interface.

## Non-goals (first version)
Extensions, phone or Mac versions, sync, accounts, saved passwords.

## Anti-goals
- Claiming to be safer than established browsers.
- Silently weakening an engine protection.
- Clutter: anything not used constantly belongs in the menu.

## Approaches
1. **WebView2 (picked by the user).** Microsoft updates the engine; SmartScreen is included; small download. Windows only.
2. **Electron.** Could also run on Mac, but every engine fix needs our own release, there is no built-in scam-site filter, and the download is bigger.

**Language: Rust (picked by the user, 2026-12-25).** The first safety rules and storage were written in C#; they are rewritten in Rust with the same tests.

## Interface
- One slim toolbar: back, forward, centered address bar with connection indicator, reload, downloads, new tab.
- Tab row below it, hidden when only one tab is open. Tabs open, close, reorder and reopen; normal tabs return after restart.
- Address bar opens addresses and searches the web for anything else.
- One small menu: bookmarks, history, private window, find, zoom, settings.
- Start page: search box and favorites.
- Light and dark themes.
- Shortcuts: Ctrl+T, W, Shift+T, L, R, F, D, H, J, Shift+N, Tab, plus/minus/0.

## Security and privacy
- HTTPS first; a warning page before any insecure site, with an explicit choice to continue.
- SmartScreen on; tracking prevention on.
- Ask before camera, microphone or location; other sensitive permissions are asked or denied, never silently granted.
- Warn before opening risky downloaded file types.
- Private windows use a separate temporary profile; no history or cookies kept after closing.
- Password saving and form autofill off.
- Certificate errors are never bypassed automatically.
- Web pages get no access to app internals: no host objects, and messages accepted only from the app's own pages.
- Links to other apps ask first.
- History and bookmarks stay on the computer. SmartScreen may send some site and download information to Microsoft.

## Packaging
Windows installer. Unsigned, so Windows may show an "unknown publisher" warning.

## Left to the builder (builder's calls)
- Local storage format, installer tool, project layout, how the toolbar is drawn.
- Default search engine: Google, changeable in settings.
- Working name until the user picks one: "Browser".

## Version 0.2: Dust

- The browser is called Dust. Data saved under the old name moves over on first start.
- Tabs are in the top row and always visible: site icon, sound button, pinning, right-click menu. They shrink to 104 px, then the row scrolls.
- Homepage: clock, search, favorites and frequently visited sites (at least two visits; each opens the site's front page). Everything comes from this computer. Private windows show no visited sites, and a setting hides them everywhere.
- Site icons are kept in `icons.json` and removed with history, except those of favorites.
- Shortcuts follow Chrome's list; F1 shows them. Websites get Ctrl+K, Ctrl+E, Ctrl+P and the developer tools keys first. Editing keys are never taken.

## Version 0.3: moving tabs

- A dragged tab follows the mouse along the row and the others slide aside. Pinned tabs stay among the pinned ones.
- Pulled more than 30 px away from the row, a tab becomes a window that Windows itself moves, so snapping works. The page keeps running. Dropped on another window's tabs, it joins them there. Private and normal windows never mix.
- Short animations for opening, closing and moving tabs, our own pages, and buttons. All are off when Windows is set to show fewer animations.
- Animations change only `transform` and `opacity`, start from where things are when interrupted, stay under 200 ms, and are skipped for our own pages opened from the keyboard. The homepage dust settles after 7 seconds. Rules taken from Emil Kowalski's skills (github.com/emilkowalski/skills, MIT).

## 0.4

- The lock is a button. Its verdict and certificate come from the engine's own check (`Security.visibleSecurityStateChanged`), never from the address alone. Anything unclear counts as not secure, and a verdict is dropped as soon as another site shows.
- The logo is a gray planet with a white ring of dust on black. `node design/logo/icon.mjs` draws `crates/browser/assets/dust.ico`; small sizes use a simpler drawing.

## 0.5

- Focus mode (Ctrl+Shift+F, the menu, or a tab's menu) shows one tab and refuses new tabs, windows, popups and switching in that window. The tab itself can still go anywhere. The other tabs stay as they are and return on leaving; closing the tab leaves too. It is not kept over a restart. `App::refuses` is the one gate.

## 0.6

- Menus, address suggestions, tab search and questions are drawn by Dust in one small window of its own (`popup.rs`, `ui/menu.*`), used again for each. It has the same locked-down page as the toolbar. Every content has a number, so a late answer to an older one is ignored. Suggestions never take the keyboard. A question waits in its own message loop, and only a clear yes counts.
- A page's right-click menu shows the engine's own commands, without Edge's extras. In focus mode it does not offer to open links elsewhere.
- Suggestions come only from open tabs, favorites and history on this computer; nothing typed is sent anywhere before Enter. Private windows offer no history and never see the tabs of normal windows, or the other way round.
- Reader view (F9): `ui/reader.js` picks the article inside the website's page. Its answer is untrusted, so it is limited in size and shown only as plain text, without pictures or links.
- Hidden tabs sleep after 5 minutes (30 before 0.9) (`TrySuspend`), except pinned ones and ones with sound or a download. A setting turns it off.
- `node tests/all.mjs` runs the browser tests in three parts at the same time.
- Looked at and left out: AI, VPN, sidebars, vertical tabs and split view, to stay simple.
- Alt on its own (`SC_KEYMENU`) is ignored by our windows. It would open an invisible menu in which pages freeze until the next key. Only `node tests/drive.mjs --keys` can catch this: windows that are not in front never do it.
- 0.6.1: a tab carried over another window's row opens a gap there and shows its place, and the carried window turns see-through. Within 20 px of the row counts. Esc cancels.

## 0.7: made your own (2026-12-25)

Asked for: everything reachable without shortcuts, full control over colors, a better downloads page, extensions, profiles, passwords and autofill, tab groups, bookmarks bar, history panel, media controls.

- **Look** (`look.rs`, look.json): one color makes a whole palette, or each part has its own, separately for light and dark. Text colors are always corrected until readable. Private windows keep their own colors, so they stay recognizable.
- **Side panels** (history, bookmarks, media, customize) are part of the interface view, which fills the window behind the website while one is open.
- **Tab groups** belong to a window and come back with its tabs. **Downloads** are remembered (200 at most), never those of private windows.
- **Extensions** are unpacked into the profile and only added after showing what they can do. Their own pages open only in tabs Dust opened for them. At start the engine's list is compared with Dust's own.
- **Profiles** are separate data folders, each run by its own Dust process. There is no online account, since that needs a server.
- Limit of the engine: saved passwords can be switched off and deleted, but not listed.

## 0.8: tools beside the page, Chrome's store, pins (2026-12-25)

- **Developer tools** (`tools.rs`): the engine only opens them as a window of their own. Dust notices that window, moves it into a holder in its own window and cuts off its title bar. They sit beside or below the page, or stay a window; side and size are remembered. The holder must be visible before the tools move in, or the engine never draws them. `tools::prepare` sets the first tabs once, in the engine's own settings file, while no engine runs.
- **Chrome's store** (`store.rs`): on an extension's page a bar offers "Add to Dust", and the page's own button does the same through the address `dust-add:`, which is only a hint: Dust reads the extension's number from the real address of the tab. The file comes over https from Google. Its number must be the hash of the signing key, and the signature must fit, before anything is unpacked. Then comes the usual question about what it can do. There are no automatic updates; "Update" fetches again.
- **Toolbar**: right-click a button to unpin or move it, right-click the bar for all buttons with pins, or drag. Extensions have buttons of their own with their pictures.
- Every new view of the engine goes behind the others, so our own view is sent to the back again at every change of layout. Before 0.8 a side panel could hide the page.
- **Google account**: not built. Google refuses sign-in inside embedded engines and Chrome's sync is closed to other browsers. What is possible: sign-in through the default browser with a client ID that the owner registers, then keeping bookmarks, look, settings and the list of extensions in the app folder of their Google Drive. Not passwords.

## 0.9: pins by left click, groups by hand, less memory (2026-12-25)

- Pins sit in the main menu, the profile menu, the extensions list and the head of each side panel. The list stays open while pins are set.
- **Closing menus** (`menu_watch.rs`): Windows only tells a menu that it lost the keyboard if it ever had it. So an open menu also looks at the mouse 25 times a second: a press outside closes it, and so does staying 40 px away for 0.8 s after being inside. Menus that are typed into only close at a press.
- **Groups by hand**: a dragged tab joins the group it leans on by 12 px and leaves when it leans away. Between two tabs of a group it always belongs to it. Folded groups have a wider zone. The page decides and sends the group with `move_tab`; the program checks that the group exists.
- **Extensions list** like Chrome's. The engine can only switch an extension everywhere, not per website, so there is no switch for one site.
- **Memory**: tabs sleep after 5 minutes, and a minimized window hides its page. Six heavy test pages: 436 MB awake, 254 MB resting.
- Task Manager: Windows does know that the engine belongs to Dust (`\Work Unit(*)\App Owner Process ID`). It shows them apart while its list is searched or not sorted by name.
