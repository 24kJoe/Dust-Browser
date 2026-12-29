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
- The logo is a D with a ring around it, in shades of white on black. `design/logo/dust.webp` is the picture that was chosen (2026-12-29), and `icon.mjs` holds its traced shapes; `dust.png` is from the planet before it. `node design/logo/icon.mjs` makes `dust.svg`, the icon of the program, the sign on Dust's own pages and the icons of the website; sizes up to 48 use a bolder drawing. The installer calls the icon `dust-ring.ico`, because Windows remembers pictures by name.

## 0.5

- Focus mode (Ctrl+Shift+F, the menu, or a tab's menu) shows one tab and refuses new tabs, windows, popups and switching in that window. The tab itself can still go anywhere. The other tabs stay as they are and return on leaving; closing the tab leaves too. It is not kept over a restart. `App::refuses` is the one gate.

## 0.6

- Menus, address suggestions, tab search and questions are drawn by Dust in one small window of its own (`popup.rs`, `ui/menu.*`), used again for each. It has the same locked-down page as the toolbar. Every content has a number, so a late answer to an older one is ignored. Suggestions never take the keyboard. A question waits in its own message loop, and only a clear yes counts.
- A page's right-click menu shows the engine's own commands, without Edge's extras. In focus mode it does not offer to open links elsewhere.
- Suggestions come from open tabs, favorites and history on this computer, and since "ideas while typing" below also from the search engine, unless that is switched off. Private windows offer no history and never see the tabs of normal windows, or the other way round.
- Reader view (F9): `ui/reader.js` picks the article inside the website's page. Its answer is untrusted, so it is limited in size and shown only as plain text, without pictures or links.
- Hidden tabs sleep after 5 minutes (30 before 0.9) (`TrySuspend`), except pinned ones and ones with sound or a download. A setting turns it off.
- `node tests/all.mjs` runs the parts of the browser tests, four at the same time. `DUST_EXE` tests another copy of the program.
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

## After 0.9: a menu like Chrome's (2026-12-25)

- **Main menu** (`app/main_menu.rs`): laid out like Chrome's, with a list of its own beside most lines. All lists come with the menu, so they open at once. The popup window always has room for both columns, and `window::shape` lets only what is drawn be seen and clicked; so the menu never moves. Every line has one number, with the same meaning in the main menu and in the profile menu.
- **Pins** in this menu show when the mouse or keyboard is on their line.
- **Guest** (`--profile guest`): an empty profile in `.dust-guest`, deleted before it starts and after it closes. It is on no list and sees no other profile.
- **Search results**: the address bar shows the words and the engine, but only on that engine's own results page and with a secure connection. Everywhere else it shows the host.
- **Google Lens** takes pictures only from the person, so Dust copies a picture of the page to paste there. **Translate** sends the page's address to Google, only when chosen, and never for pages of this computer.
- Left out: "Sign in on your phone" and Chrome's sign-in and sync, which are closed to other browsers.
- WebView2 158 no longer reads its environment variable for arguments. The tests use `BROWSER_TEST_ARGUMENTS`, which only debug builds of Dust read.

## After 0.9: ideas while typing, own sites, less memory

**Ideas while typing.** Dust asks the chosen engine what the words may become, after a pause of 110 ms and one question at a time, on a thread of its own (`guesses.rs`). Open tabs, bookmarks and visited pages come first, at most four, and the engine's words fill the rest. Nothing goes out for addresses, mail addresses, more than eight digits, or in private windows, and a setting switches it off. No cookies are sent. A late answer never opens a closed list, and never moves lines while the arrow keys are on one. Brave Search refuses such questions from Dust, so it is not asked.

**Own sites on the homepage.** A name and an address, kept in `sites.json`, at most 24, separate from bookmarks. "Add" is the last tile; the pencil on a tile changes or removes it.

**Memory.** Suspending a page frees almost nothing (465 of 477 MB stayed in a test with six heavy pages). So a page that has slept for 30 minutes, or 5 when Windows reports 85 % of its memory in use, is closed and loaded again, at the same scroll position, when its tab is opened. In the same test this left 210 MB. It is only done when nothing is lost: `rest.js` looks for typed text, changed boxes, editors, frames in use, session storage and a page that asks before it closes, and pages with a way back or forward, pinned ones, private ones and ones with sound, a download or developer tools stay.

**Developer tools.** Copilot, the welcome page and the editor themes are switched off with engine flags. The engine has no setting that removes the smaller tabs beside Styles. Our own line above the tools shows the page as wide as a phone or a tablet, and reloads without the cache.

**Google's check for robots.** It comes from Google's view of the network and of a private window without cookies. Dust does not get around it. It offers the same words to another engine, and private windows can have an engine of their own.

**Movement.** A list beside the menu, a new site and its dialog come in with opacity and transform in under 200 ms. From the keyboard, and with reduced motion, they appear at once.

## After 0.9: the site's menu, focus mode with a goal, settings in sections

**What others get wrong.** People complain that settings are one long page, that an option sits under a name nobody expects, and that the search in settings misses things. Tools that block everything raise output, but for people with less self-control longer work without breaks also raised stress (Microsoft Research, 32 people). So Dust has short sections, a search that knows other names for things, and a focus mode that asks instead of locking.

**The lock** opens a menu of the site (`app/site.rs`, `shows.site` in `ui/menu.js`): the connection, only the permissions that were set or used, cookies with their number, and tracking prevention. The rest is one step further, in the same menu.

- Rules live in `site-rules.json` (`site_rules.rs`), one per site and kind. "Always allow" is offered only over a secure connection or for this computer, never in private windows, which forget with the tab. A rule for all sites can only block.
- The engine never stores permissions itself. Every request comes to Dust, which answers from its own rules. A page that already has something keeps it until it is loaded again, so the menu offers that.
- Limits of the engine: tracking prevention holds for a whole profile, not for one site, and it doesn't say how many trackers it held back. The menu shows the level and leads to the settings.

**Focus mode** (`focus.rs`, `app/work.rs`) starts from a card: a goal, a length, staying on the site, muting other tabs. The bar shows whole minutes and counts seconds only in the last one.

- With "stay on this site", another site is stopped before it is asked for, and the person chooses: stay, open it afterwards, or allow it. Links that would open a new tab are saved too, 20 at most, and wait in unloaded tabs after leaving.
- When time is up nothing closes. A line suggests a short break and offers five more minutes.

**Settings** (`ui/settings.js`): sections on the left, one shown at a time. The controls are drawn once and then follow the state, so changing one never moves the page or takes the keyboard away. New: page size, sleep delay, download folder, asking where to save, tracking prevention, permissions for all sites, deleting by time and kind, defaults of focus mode, and a reset that keeps everything personal. Ctrl+Shift+Delete opens the choices instead of a question about everything.


## After 0.9: Dust's own menus, ads and betting sites, passwords, keys, backgrounds

**Ads and unwanted pages** (`shield.rs`, `lists.rs`, `guard.rs`, `app/gate.rs`). Requests are checked against public lists, kept ready on this computer for all profiles. A new window is judged by what was pressed: an advertiser or betting site never opens, a link opens what it names, and anything else asks. A page that sends itself to a betting site is stopped. The shield can be off for one site, from the lock.

- Limits: in a frame of another site Dust can't see what was pressed, so it asks. A new betting address that is on no list and has no telling name can get through.

**Programs.** A download that would have been stopped with its new tab is now kept, and a program waits for "Keep" or "Discard".

**Passwords** (`passwords.rs`, `seal.rs`, `app/keeper.rs`). Dust asks, stores and fills them itself, locked with the Windows account. Showing or copying one asks Windows who is there. Passwords the engine saved before can't be read from it, but can be imported from a file.

**The right-click menu** (`app/page_menu.rs`) is built from what was clicked. Round buttons for the usual things, then only lines that do something here. The engine names a wrong word but not what to write, so better words come from the Windows spelling checker. The engine also says now and then that a picture has no address when it has one; only the address counts.

**The account line** follows the search engine. DuckDuckGo and Brave Search have no account, so theirs opens the search settings.

**Keys** (`shortcuts.rs`, `ui/keys.js`) live in `shortcuts.json` of each profile. Keys that are taken say by what, and can be moved in one click.

**Profiles** show a name and a face. The pencil appears on hover and with the keyboard, and opens the rest. A profile can have an icon on the desktop.

**Customize** has four parts. Eight backgrounds (`ui/scenes.js`) are painted by a shader once, kept as a picture, and the graphics card is let go, so an open homepage does no work.

**The homepage's own look** (chosen 2026-12-28 from sixteen sketches). Behind it is "Corner light": one glow in the lower corner at the end of the line, mixed from the theme's accent, so it follows every theme, light and dark. "Glow color" in Customize > Background gives it a color of its own; choosing a theme takes that away again. How bright it is stays Dust's choice, so that text can be read. The clock has the hours on the minutes, the minutes in the accent, and the greeting, the date and the search beside them. It keeps the 12 or 24 hours of the computer; the whole time with AM or PM is its tooltip and its name for screen readers. New profiles begin with the clock and without dust in the air. Profiles that exist keep what they had. Considered and left: dunes, a horizon, contour lines, and busier pictures; simple was wanted.

## Seventeen wishes (2026-12-28)

**Themes and Customize.** Backgrounds are only light: dust in the air is off unless asked for. Themes come in two rows, the plain ones with a light in the corner and those with a scene, three of each until "Show more". A theme of one's own keeps its background too. Customize has six tabs and a search, ten fonts for Dust and for websites, and the color of the glow.

**Profiles.** The row beside the tabs shows only profiles that are open, and can be hidden. A profile can be closed there and deleted on its page. The first one can't be deleted.

**Tab layout** is Horizontal, Left or Right. Side tabs can be icons only, and open over the page while the mouse is there, so that the page never changes its width. A whole group can be pulled out by its name into a window of its own.

**Task manager** (`ui/assist.js`). Three numbers and a bar at the top, then tabs with their icons, then Dust's own parts. Ordered by memory or by processor.

**Screen time** is a line of the main menu, a toolbar button and a small sign on the homepage. All websites and focus sessions stand beside each other as two cards. Private windows count nothing.

**Sounds of notifications** (`browser-core/tunes.rs`). Twelve sounds are worked out from tones, so there are no sound files. `Settings.notice_tune` holds for every site and `Rule.sound` for one. "Off" in the settings silences all of them.

**Extensions in the toolbar.** Each stands on a tile of its own. One that is switched off has no button and can't be pinned; its place is remembered for when it is on again.

**Private windows belong to no profile.** They show no face, history, bookmarks, homepage sites, extensions or screen time, and offer none of them in menus or suggestions. Nothing can be bookmarked there. Saved passwords can still be filled in when a sign-in box is clicked, but no new ones are kept. Their color is charcoal, whatever the theme, and their sign is a hat with glasses.

## Languages: English, Arabic and Spanish

**One list** (`browser-core/words.txt`, read by `words.rs`) holds every text as `English | Arabic | Spanish`. The program and its pages use the same list, and the English text is the key, so the code stays readable. A test reads the code and fails when a text is missing from the list. A text that isn't there is shown in English.

**The choice** is the first line of Settings > Appearance, for each profile. Without one Dust follows Windows, and uses English when Windows speaks another language. Changing it draws the interface again; open pages are not touched. "Translate" on a page goes to the same language.

**Arabic** runs from right to left: tabs, toolbar, menus and panel are mirrored, and so are the window buttons, as in other browsers. The style sheets say "start" and "end" instead of left and right, and dragging counts from the edge where the row starts. Addresses, keys and names of websites keep their own direction. The engine's developer tools stay at the right.

**To add a language**: a column in `words.txt`, a line in `Language`, and one in the chooser in `ui/settings.js`.

## Programs that SmartScreen doesn't know (2026-12-29)

- For a program it doesn't know, SmartScreen asks a second question, and only in the engine's own download list. Dust closed that list, so the download never ended. Programs now stay in that list (`SetHandled(false)`), and after three seconds Dust says that the download waits and offers Answer, which opens the engine's list over a website of the window. Nothing in Dust answers for the person, and SmartScreen stays on.

## Groups that come back, search in Dust's language, faster typing (2026-12-29)

- A window that only holds one group can be carried by the group's name onto another window's tabs. The group lands there whole, with its name, colour and living pages, never in the middle of another group. Private and normal windows don't mix.
- Searches carry the language of Dust: `hl` for Google, `setlang` for Bing, `lang` for Brave Search, `kad` for DuckDuckGo. Where Windows speaks a language that Dust doesn't, and none was chosen, the engine decides.
- Suggestions no longer compare each page with all pages found so far, and visits per site are counted once instead of at every new tab. With 3,000 visited pages a typed letter takes 2 ms instead of 259 ms.
