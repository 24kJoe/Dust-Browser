# Dust

A simple web browser for Windows 11, written in Rust on top of WebView2.

- `crates/browser-core`: address parsing, HTTPS-first, permission and download rules, storage
- `crates/browser`: the window, tabs and engine setup; `ui/` is the interface page
- `crates/fetch`: loading files from the web and checking the maker's signature, for both programs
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

The window asks the website, and then GitHub, for a newer release and installs that one if it carries the maker's signature. Without a network, or when it takes too long, the Dust inside the installer goes in. `--quiet` always installs its own. An installer never puts an older Dust over a newer one from its window.

## Test the real browser

    cargo build
    node tests\drive.mjs

`node tests\setup.mjs` does the same for the installer and the uninstaller, in a folder of its own.

This runs off-screen. Add `--keys` to also test the keyboard shortcuts, which takes over the screen and keyboard for a few seconds.

## Releases and updates

An installed Dust asks the website (`dust-browser-web`, `/api/v1/updates/feed`) for newer versions first and then looks among the [releases of this project on GitHub](https://github.com/24kJoe/Dust-Browser/releases), soon after it opens and every two hours at most. `DUST_SITE=https://…` while building points to another website. It sends nothing about the person or the computer. `DUST_RELEASES=owner/name` while building points it to another project.

A release only counts with a signature made with the maker's own key. Until there is one, Dust says in Settings > Updates that it can't be updated. Once, before the first release:

    node shipping/new-key.mjs

The secret half goes to `.dust` in your home folder. Keep a copy somewhere safe, and never add it to the project. The public half, `crates/browser/update-key.txt`, belongs in the project. Copies built before that have to be installed by hand once.

For every release, raise the version in `crates/browser/Cargo.toml` and `crates/setup/Cargo.toml` (`1.2.0`, `1.2.0-beta.1` or `1.2.0-nightly.20261226` choose the channel), write what is new into a text file, and run:

    node shipping/make.mjs --notes=notes.txt

Then put the release into the website, and deploy the website the way you always do:

    node shipping/site.mjs

That checks the signature, copies the installer to `dust-browser-web/public/downloads`, and writes `dust-browser-web/src/lib/hosted-releases.json`. The download button, the list of releases and the updates of installed copies all read from there. Tell what the version brought in `dust-browser-web/src/lib/whats-new.ts`: Dust opens that page once after an update. An installer adds about 8 MB to the website's worker; if the host refuses that, add the same files to a release on GitHub instead, which the website and Dust read too.

It says which files to add to the release on GitHub, and which tag it needs. `--target=aarch64-pc-windows-msvc` adds an installer for ARM; that one needs Microsoft's linker.

Before an update takes the place of the installed version, Dust checks the signature and the file, and the new program has to start on this computer. If its window doesn't open after that, the earlier version comes back. It also stays beside the new one, for "Go back" in the settings.

### Signing for Windows

Without a certificate, Windows warns people who download the installer. `shipping/make.mjs` signs Dust, the uninstaller and the installer when `DUST_SIGN` has the command for one file, such as Microsoft's `signtool` with a time stamp:

    $env:DUST_SIGN = 'signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /sha1 <certificate> {file}'

The certificate comes from a certificate authority or from Azure Artifact Signing, and both cost money and check who you are. Even a signed file has to earn SmartScreen's trust with time.

## Ads and unwanted pages

Dust fetches public lists of advertisers, trackers and betting sites (EasyList, EasyPrivacy, the Arabic list, uBlock Origin's filters and StevenBlack's gambling hosts) and checks pages against them on this computer. Each list keeps its own license.

**Tracking prevention** in the settings uses the same lists: Basic stops trackers of other sites, Balanced also those of the site itself, and Strict also those that the lists let through so that a site works. The engine has a layer of its own for this, which stays off: in about one of eight starts it locked up and held the window for five seconds.

What a page gets in place of a stopped file, and what the lists' rules for single sites may do, is written in `crates/browser-core/stand`. The lists only bring names and values; nothing from them runs as a program. `veil.js` there lets a press go on to the film when something see-through takes it to open a window. Rules that need more than this, such as the `trusted-` ones, are left out. No blocker stays unnoticed everywhere: when a site complains, the lists usually learn about it within days, and Dust fetches them again by itself.

## AI

Off until someone switches it on under **Settings, AI**; until then there is no button, and nothing is sent or loaded. The assistant reads the open page and answers beside it. It has no way to press, buy or send anything, and a page's text goes along as material, apart from the question.

The free answers come through the website, once without an account and then with a free one. Gemini, Copilot, ChatGPT and Claude open as their own pages in a tab beside the current one (`Site` in `assistant.rs`, `show_beside` in `app/assist.rs`), and Dust sends them nothing. A model on this computer through [Ollama](https://ollama.com), which Dust finds but never downloads, works as well. A key for Claude that was saved before 0.15 goes on working until it is forgotten. Conversations are kept on this computer only, sealed by Windows for this account (`talks.rs`, `talks.dat` in the profile) and without the text of pages; private windows and guests keep none, and clearing the history clears them. Skills are requests with a name, called with `/name`. The requests and the reading of answers are in `crates/browser-core/src/assistant.rs`; they use Windows' own HTTP, like the rest of Dust, so no other library comes along.

"AI in Google's results" only changes the address of a search: `udm=14` for links only, `udm=50` for AI Mode.

## Many tabs, and the task manager

At most as many pages are kept as the memory can carry (`most_pages` in `crates/browser/src/app.rs`); the tabs beyond that keep their place and load when they are opened. **Shift+Esc** opens Dust's own task manager, with the memory and processor time of every tab. Windows' Task Manager lists the engine's processes under the engine's name, and a program can't change that.

"Smooth scrolling" and the fonts of Dust and of websites are under **Settings, Appearance**. Websites follow a change of the scrolling with the next start, because the engine only takes it then.

Block cookies of other sites, "Use the graphics card" and smooth scrolling are options the engine only takes when it starts. Dust notes them in `bare-engine` beside the profile's data, and only reads back what it could have written itself. "Ask sites not to sell my data" sends `Sec-GPC: 1` and sets `navigator.globalPrivacyControl`. What is chosen under "When the last window is closed" is deleted before Dust ends or waits.

## Tests and released builds

The tests only take debug builds. Those keep their windows off the screen and away from the real Dust; a released one would not, so the tests refuse it.

## The look of the interface

Buttons, lists, ticks, switches, sliders and rows of choices are made in one place: `crates/browser/ui/kit.css` has their looks, sizes and movement, and `kit.js` makes them. The window, the menus and the notices all use these. A page only says where they stand, so a change there reaches all of Dust. A test looks through every page of the settings for a control that is made differently.

## Icons

The icons are a font of our own. They are drawn as text in `design/icons/icons.txt`; `python design\icons\make.py` makes `crates/browser/ui/icons.ttf` out of them. Many follow [Lucide](https://lucide.dev) (ISC License).

## Languages

Dust speaks English, Arabic (from right to left) and Spanish. It follows Windows until you choose one in Settings > Appearance. All texts are in `crates/browser-core/words.txt`.

## Your data

To move bookmarks, history, tabs and exported passwords from another browser,
see [Bring data from another browser](docs/importing.md).

History, favorites, settings, open tabs and website data are kept in `%LOCALAPPDATA%\Dust`. Dust was first called "Browser"; data saved under that name moves over the first time Dust starts. Passwords are locked with the Windows account. Every profile has its own folder, with its own look and shortcuts. It also has an engine of its own, so two open profiles are two programs in the Task Manager. One that waits behind another rests after about a minute, and is closed after ten (two when Windows is short of memory) if nothing in its tabs would be lost. Uninstalling leaves that folder in place, unless you ask the uninstaller to delete your data too.

Dust's own pages have addresses, such as `dust://settings/privacy`, `dust://history` or `dust://passwords`. The names people know from Chrome (`chrome://settings`) lead there too. Opened from the homepage they take its tab; from a website they get a tab of their own.

After its last window is closed, Dust stays ready for an hour (ten minutes when memory is short), without any page, so that it opens again at once. The profile used last gets ready behind the one that shows, if at most 75 % of the memory is in use, and any other as soon as the mouse rests on it. **Settings → Open at once** turns that off. **Get ready with Windows** (off unless you turn it on) starts Dust without a window at sign-in. A right click on a profile puts it on the desktop, with its own colour and letter.

Dust measures how smoothly its own short animations come out, only while one runs, and moves more, less or not at all by that (`crates/browser-core/src/pace.rs`). It begins with a guess from the memory, the processor, the graphics card and the battery. "Cardboard" under Settings, Tabs and memory is for the oldest computers: plain surfaces, no movement, and tabs that sleep after a minute. Dust still needs a Windows that the WebView2 Runtime supports.

**Settings, Other browsers** finds Chrome, Brave, Vivaldi, Opera, Yandex, Firefox, Zen and others on this computer with every profile they have, and brings in bookmarks with their folders, history and open tabs: each profile into one of its own, or all into this one. Websites can be left out, nothing comes twice, and each import can be taken out again. Dust only reads their files (`crates/browser-core/src/bring.rs`, `crates/browser/src/bring.rs`), and leaves passwords and cookies alone, which are sealed for the browser they belong to: passwords come by the CSV file the other browser exports.

A tab nobody looks at sleeps after a few minutes, and after half an hour its page is closed, sooner when Windows says that memory is short. That happens only if nothing is lost: no typed text, sound, call, download or answer to a form. Its address, place, way back and forward (`crates/browser-core/src/trail.rs`) and session storage are kept in memory, never on the disk, and come back when the tab is opened.
