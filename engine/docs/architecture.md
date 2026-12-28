# How Dust View works

## The parts

| Crate | Does | Knows Windows |
| --- | --- | --- |
| `dust-html` | Turns HTML into a document | no |
| `dust-css` | Turns CSS and a document into a style for every element | no |
| `dust-layout` | Gives everything a place | no |
| `dust-svg` | Turns SVG into a scene: shapes with their colors and places | no |
| `dust-render` | Turns places into a list of things to draw, and draws it | yes |
| `dust-js` | Runs JavaScript; knows nothing of pages | no |
| `dust-net` | Addresses, HTTP and HTTPS, the cache, files, text encodings | yes |
| `dust-media` | Plays films and sound | yes |
| `dust-memory` | Hands out memory quickly, for programs that want it | yes |
| `dust-view` | Puts it together as a window, with history, scrolling and input | yes |

Each only uses those above it, except that `dust-js`, `dust-net`, `dust-media` and `dust-memory` stand alone. The only crates from outside are Microsoft's bindings, `windows`, `windows-core` and `windows-numerics`.

What Windows does: DirectWrite shapes text and knows the fonts, Direct2D fills shapes, the Windows Imaging Component decodes images, Media Foundation decodes H.264 and sound, WASAPI lets it be heard, and WinHTTP with Schannel does HTTP and TLS. These are parts of the system, not browser engines. Certificates are checked against the Windows store, and fixes come with Windows Update.

## From an address to a picture

1. `dust-net` loads the page on one of sixteen threads, and wakes the window with a posted message.
2. `dust_html::parse` makes a `Document`: all nodes in one list. Numbers follow the order in the page only until a script changes it, so `Page` keeps an order of its own for selecting text.
3. `Page` finds style sheets and images and asks for them. The page stays hidden until its styles are there, or for one second at most.
4. `Cascade::compute` finds the rules for every element and works out a `ComputedStyle`, with all lengths in pixels or percent.
5. `dust_layout::layout` builds boxes and gives them sizes. A box is laid out within a `Space`: how much room there is, and which sizes are fixed. Results are remembered by `Space`, or else nested flexboxes would take exponential time. Absolute and fixed boxes are placed in a last pass. Floats are kept in one list for each formatting context (`float.rs`), and lines and blocks ask it how much room there is at their height. Next to floats a block has to know its place before it is laid out, so nothing is remembered there except for boxes with a context of their own.
6. `DisplayList::new` sorts the boxes by what lies above what, and writes down commands and the areas that react to the mouse.
7. `Surface::draw` draws the commands that can be seen.

Scrolling only repeats step 7. Scrolling a box inside the page repeats 6 and 7. A new image repeats 5 to 7, and a new style sheet or window size 4 to 7. When boxes that `@container` asks about turn out to have another size than before, steps 4 and 5 are done again. When the mouse moves and the page has rules with `:hover`, step 4 is repeated, and the rest only if a style changed.

All coordinates are CSS pixels. `Surface` alone knows about device pixels, and puts straight edges onto them.

## Shadow trees

A shadow root is a node like that of a document, without a parent, so nothing that walks the tree gets into it by accident (`dust-html/src/shadow.rs`). There are three ways to walk:

| Functions | See | Used for |
| --- | --- | --- |
| `children`, `ancestors`, `descendants` | one tree | selectors, ids, forms, what scripts ask for |
| `shown_children`, `shown_ancestors`, `shown_descendants` | what is on the screen: roots instead of the content of their hosts, and what slots were given | inheritance, layout, the mouse, the Tab key |
| `everything`, `composed_ancestors` | all trees | finding style sheets, images, scripts |

Slots are filled by `fill_slots`, which only works after something changed. Whoever wants to know what is shown calls it first; `Page::sync` does.

The `Cascade` keeps the rules of each tree apart, and those of the browser for all of them. Trees with the same sheets share their rules. An element can also get rules from its own shadow tree (`:host`), from that of its slot (`::slotted`) and from the trees around (`::part`). Between trees the outer one wins, and for `!important` the inner one.

## Drawings

An SVG file is read by the same parser and the same cascade as a page, and an `<svg>` in a page already has its styles. `dust_svg::Reader` turns either into a `Scene`, in which nothing refers to anything else any more: `<use>` is replaced by what it stands for, and gradients, clips and masks are where they are used. A scene holds no shared pointers, so files are read on the threads that load them.

`vector.rs` in `dust-render` draws a scene once for the size it has on the screen, into memory. From then on it is an image like all others, and is kept until its size or content changes. Drawings that are out of sight are dropped when all together have more than 40 million pixels.

Small files can ask for a lot. A scene stops at 100,000 elements, 200 masks and patterns, and 64 levels, and nothing that contains itself is followed. SVG files loaded as images load nothing themselves except what is written into them.

## Canvas

`canvas.rs` in `dust-render` has the `Easel`: an image in memory that Direct2D draws on. `page/canvas.rs` holds one for each `<canvas>`, up to 512 MB in all, and `dom.js` has the state that scripts see. Whatever is drawn from another site without its consent marks the canvas, and its pixels can't be read from then on.

## Video and sound

Each `<video>` or `<audio>` has a `Player` with a thread of its own (`dust-media`). It goes by the sound: what the loudspeaker has played so far is the time, and pictures are shown when theirs has come. Without sound it goes by the clock.

- **Files** are loaded in parts, with `Range`. `mp4.rs` finds pictures and sounds in them; other kinds of files are left to Windows, and loaded whole.
- **Pieces** come from scripts through `MediaSource`. `feed.rs` keeps them by their time, and new ones take the place of old ones.
- **The page** asks its players for news with `Player::poll`, some 100 times a second while one plays and not at all while they rest. A new picture is only drawn; there is no new layout.
- **`dom.js`** has everything that scripts see: states, events, promises, and what the controls do. They are drawn as an SVG over the picture (`page/media.rs`).
- Nothing makes a noise before someone has clicked or typed on the page.

`cargo run -p dust-media --example make_clip` makes the short films that the tests play.

## Forms

`dust-html` knows the state of fields apart from their attributes (`form.rs`), and what a form sends. `page/fields.rs` edits them: typing, selecting, undo, choosing. Requests can be `GET` or `POST`. A form that was sent with `POST` is not sent again when someone goes back or reloads. Cookies are kept by `dust-net` for as long as the program runs.

**Files to send.** `choose.rs` opens the window of Windows on a thread of its own, and only soon after a click or key. `page/files.rs` gives each chosen file a number; scripts read files by these numbers and never learn a path. A file is read when it is needed, in parts if the script asks for parts. One that has another size by then is refused, and a form with such a file is not sent.

## Pages in pages

Each `<iframe>` holds a whole `Page` with an interpreter of its own (`page/frames.rs`). The pages share no objects, so that they could be moved to other processes later.

- **Windows and pages.** A window inside of a page has a number that stays the same when another page comes into it. Loading goes through the outermost page: what one inside wants is wrapped with its number, and the answer finds its way back by it.
- **Messages.** Scripts reach other windows only with letters of text, which the outermost page hands out: `postMessage`, ports, and requests to go elsewhere. `dom.js` writes values as text and reads them again. A window of another page is a stand-in there, which knows only what strangers may know.
- **Drawing.** The list of things to draw has a gap for each window (`Command::Frame`), and the list of the page inside is drawn there, turned and cut off like everything else. Places under the mouse go the same way back.
- **Who may do what.** `X-Frame-Options`, `frame-ancestors` and `sandbox` are followed. Cookies of other sites are only sent if they allow it with `SameSite=None`, and the cache and storage of a page inside are kept apart for each site around it. A page inside can lead the whole window elsewhere only after a click, unless both are of one site.
- **Limits**: 200 pages in all, 8 levels, and never a page inside of itself.

## Files to save

`dust-net` decides from the headers whether an answer is a page or a file (`download.rs`). For a file, it stops before the content and hands out a `Download` with the open connection. The program gets that as an event, and nothing more is read until it calls `save`. The content then goes to the disk piece by piece, into a file that ends in `.part` until all is there. Names from servers lose everything that could lead to another folder or hide what kind of file it is, and Windows is told that the file comes from the internet.

## Scripts

`dust-js` reads a script into a tree, the tree into bytecode, and runs that in `vm.rs`. Objects live in one list, and a mark-and-sweep collector frees what cannot be reached. Functions in Rust may only hold objects over a call into a script if something else does too: the stack, `kept`, `roots`, or the running job. There is no `unsafe` in this crate, so a mistake there gives a wrong value and not a broken memory.

What pages see is written in JavaScript: `page/dom.js` has `document`, elements, events, `fetch` and so on, on top of some 130 small functions in `page/natives.rs`. While a script runs, the `Page` is moved into the interpreter, so that those functions can change it, and moved back afterwards.

- **Order.** `page/script.rs` keeps scripts in the order that HTML asks for: blocking, `defer`, `async`, modules. The whole page is parsed before the first script runs, so `document.write` is of little use.
- **Time.** The window has one timer for all that waits. Scripts get slices of 8 ms, so that the window keeps answering.
- **Measuring.** Asking for a place or size brings styles and layout up to date first. Pages that change something and ask again in turns are slow, mostly because the layout is always done as a whole.
- **Requests.** Other sites have to allow a page to read their answers (CORS), with the question sent before where it is needed.

A script is stopped after 5 seconds without a pause, or when the page's scripts hold more than 512 MB. After three times, the scripts of the page are turned off. Of a page that grows without end, only the first part is shown.

## The window

`DustView` is a counted reference to its state. The window has a weak one, so that dropping the last `DustView` closes the window, and closing the parent window leaves a view that does nothing.

- State is never borrowed while a Windows function runs that could send a message back, or while the program's event handler runs. Events are queued and handed out afterwards, so a handler may use the view as it likes.
- Every page load has a number. Answers to a load that has been replaced are thrown away.
- The history changes when a page arrives, not when its load starts. Until then, the old page stays usable.

## Fonts and things that stick

- **Fonts of a page.** `dust-css` reads `@font-face`, and each page has a `DirectWrite` of its own that knows them, so that two pages can use one name for different fonts. Measuring a text shows which files it needs; only those are loaded. Until they are there, the next font in the list steps in. A thread that loads also unpacks, with what Windows has for that. Text without such fonts is measured by one `DirectWrite` that all pages share, which remembers more.
- **Sticky boxes** are laid out like all others, and moved when the list of things to draw is made. So on pages that have any, scrolling makes that list anew, but no layout. `DisplayList::stuck` says how far each was moved.

## Things that move

- **What goes on** is in `motion.rs` of `dust-css`. `Cascade` works out how an element looks at rest; `Motion::visit` compares that with how it looked before, begins transitions and animations, and gives back how it looks now. `mix.rs` knows for each property what lies between two values.
- **The next picture** does not need the cascade: `Motion::tick` only works out what moves, and `LayoutTree::restyle` puts it into the layout if it takes up the same room, as it does for colors, opacity and transforms. Everything else needs a new layout.
- **The clock** is in `page/motion.rs`. All that is asked for within one picture sees the same time. In a window that nobody sees, things move once a second. A thread of its own wakes the window for each picture, since the timers of Windows are too coarse for that.
- **Transforms** that only move are part of the layout. Others are drawn: `PushTransform` turns everything up to `PopTransform`, and places under the mouse are turned back.

## What is kept

`open_profile` names a folder for cookies, `localStorage` and the cache. The files are encrypted for the Windows account. Without a profile, nothing is written to disk.

## Safety

Pages are untrusted. The engine is written in safe Rust, except for the calls into Windows in `dust-net`, `dust-render` and `dust-view`.

- Pages from the web can't load, show or link to files on this computer. `file:` addresses on other computers are refused everywhere, since opening one would send a hash of the user's password there.
- Pages can't lead to `data:` or `javascript:` addresses, except in an `<iframe>`, where a `data:` page is a stranger to all others.
- No more than ten files are offered for saving without a click or key in between.
- Scripts can open a new view only just after a click or key, and show at most ten messages for each page.
- There is no automatic sign-in with the Windows account.
- There are limits: 64 MB for a file that is shown, 100 million pixels for an image, 1 GB for all images of a page, 128 levels of nested elements, 200 style sheets, and more for tables, grids and CSS variables.
- A page runs in the process of the program. **There is no sandbox.** A flaw in one of the Windows decoders for images or fonts would be a flaw in the program. See the [roadmap](roadmap.md).

## Custom elements

What an element is told follows the order of other browsers, because the pages of YouTube depend on it. A change to the page first lists all elements it concerns, and then tells them one after the other (`tell` and `deliver` in `dom.js`). An element that is moved again before its turn hears of both, that it came and that it went. Copies, and elements read from HTML, come to life at once, also outside of the page, but not in a `<template>` or in a document from `DOMParser` (`Document::is_inert`). A value set before that would stay on the element and hide the setter of its class.

## How it stays quick

Measure with `cargo run --release --example timing -- [--profile folder] address...`. It says when the server answered, when the first picture was there, when the page was done, and for how long the window was kept waiting at most.

- **Pages are shown early.** The first picture comes as soon as the styles are there (`Event::Shown`), and scripts have to pause for it.
- **Answers are kept.** `cache.rs` in `dust-net` keeps files for as long as their servers allow, in memory, and in the folder of the profile if there is one. HTTP/3 is used only with servers that have offered it.
- **Memory of its own.** `dust_view::Memory` hands out small pieces much faster than Windows does. A program has to choose it, as the examples do.
- **Styles are remembered.** `Memory` keeps what `Cascade` computed, by what it came from: the rules that match, the attributes, and the style of the element around it. Elements next to each other mostly share one style, and the next time around most find the one they had. So two styles are the same if they are the same object, which makes it cheap to see whether anything has changed. Styles that use `attr()` or an address in an attribute are not remembered.
- **Rules are kept.** `Sorted` holds the sorted rules of all sheets. When a script adds a sheet, only its rules are sorted in.
- **Watchers look once per frame.** `ResizeObserver` and `IntersectionObserver` only look if the page looks different, and more rarely if looking takes long. The window is drawn more rarely as well while scripts change a costly page, but not just after a key or click.
- **Selectors are ruled out early.** Each selector knows which names it needs further out, and each element which names there are around it, as bits. Most selectors never have to be tried.
- **Custom properties are layers.** An element only notes those that differ from the ones around it.
- **Not every change needs a layout.** `Document::content` stays the same when only something like `class`, `style` or `aria-…` was set. Then the layout is done again only if a style came out different.
- **Scripts remember places.** Each step that reads or writes a property notes where in the object it was, and looks there first. The most common steps are in one small loop, `Vm::steps`; all others are in `Vm::other_step`, because each step in the loop makes the others slower. Results of calculations go straight to a variable or a jump. When changing the loop, measure: writing a value in two parts and reading it back as a whole makes the processor wait.
- **Pictures wait.** Six of the threads that load never take pictures, so that style sheets and scripts don't stand in line behind them. Style sheets are read and pictures unpacked on those threads as well.

## Building

`.cargo/config.toml` of Dust Browser turns on Control Flow Guard and the static runtime, and cargo applies that here too. With the portable `lld-link` used on some machines, programs built with both crash at the start with `0xc0000409`, build scripts included. `cargo.ps1` leaves Control Flow Guard off when it finds those tools. With Microsoft's linker, the settings apply as they are. This combination was not tried here.

In debug builds, dependencies and engine are compiled with `opt-level = 1`. Without it, a page nested as deep as allowed needs most of the stack of a thread.
