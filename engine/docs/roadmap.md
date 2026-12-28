# What is missing, and what comes next

## What works

- **HTML**: forgiving parsing with implied and misnested tags, entities, tables, lists, old attributes such as `bgcolor`.
- **CSS**: selectors with `:is`, `:not`, `:where`, `:has`, `:nth-child` and nesting, `@media`, `@container`, `@property`, `@import`, `@layer`, variables, `calc`, `min`, `max`, `clamp`, `round` and the other functions for numbers, `::before` and `::after`, colors up to `oklch()`, `color-mix()` and `rgb(from …)`.
- **Layout**: block with collapsing margins, inline, inline-block, floats, flexbox, grid, tables, relative, absolute and fixed and sticky positions, right-to-left text, texts cut off after some lines (`-webkit-line-clamp`).
- **Movement**: `translate`, `rotate`, `scale`, `skew` and `matrix`, transitions, `@keyframes`, and `animate()` in scripts. Whoever has turned animation effects off in Windows gets pages without them. Three dimensions are drawn flat.
- **Drawing**: colors, gradients, images, borders, rounded corners, shadows, opacity, clipping, z-index, masks.
- **Fonts**: those of Windows, and those that pages bring along with `@font-face`, also packed (WOFF, WOFF2), with many weights in one file, or split by characters.
- **SVG**: as images, as backgrounds and inside of pages. Shapes, paths, outlines, gradients, patterns, clips, masks, text, images, `<use>` and `<symbol>`, with CSS.

- **Shadow DOM**: trees of an element's own, made by scripts or written in the HTML, with slots, `:host`, `::slotted`, `::part`, sheets that many trees share, and events that leave a tree as if they came from its host. Elements that pages define can be fields of a form.
- **Forms**: text fields, areas, check boxes, radio buttons, lists, buttons, choosing files, checking of values, `GET` and `POST`, and cookies and storage that are kept over a restart if the program asks for it.
- **Pages in pages**: `<iframe>` with `srcdoc`, `sandbox`, `loading=lazy`, targets of links, and messages between pages. Films of YouTube play in them.
- **Downloads** of any size, from links, forms, scripts and pages in pages.
- **JavaScript**: the language up to about ES2024 with modules, classes, generators, `async`, regular expressions, typed arrays, proxies and big integers. The document, events, timers, `fetch`, `XMLHttpRequest`, history, storage, observers, custom elements, shadow trees, popovers. React, Vue, Svelte, Lit and Polymer pages run, among them GitHub, BBC News and YouTube.
- **Canvas**: all of `getContext('2d')` except `filter`, with `Path2D`, `OffscreenCanvas` and `createImageBitmap`. No WebGL.
- **Video and sound**: MP4 with H.264 and AAC, MP3, WAV, AAC and FLAC, with controls, and `MediaSource` for pages that put films together themselves. As in other browsers, sound needs a click first.

## What is missing

In the order in which it shows on real sites:

1. **More of `<iframe>`.** Two pages of the same site can send each other messages, but not reach into each other's document; `contentDocument` only works for a frame that is still empty. Going somewhere inside of a frame can't be undone with the Back button of the view, only with `history.back()` in the frame. `<object>` and `<embed>` stay empty.
2. **WebGL**, which most maps need; they stay empty without it. And Brotli.
3. **Access for screen readers, and Tab to move between links.** Needed before this can be anyone's main browser.
4. **The rest of SVG**: filters, `rotate`, `scale` and `translate` as properties of their own, markers, text along a path, `<foreignObject>`, animations, `<use>` of another file, and `clip-path` or an SVG `<mask>` on ordinary elements. Links inside of a drawing can't be clicked, and its text can't be selected.
5. Smaller things: `shape-outside`, `@font-face` inside of shadow trees, copying a shadow tree with its element, lengths such as `cqw`, `em` in `@container` (taken as 16 pixels), `style()` queries, inset shadows, elliptical corners, moving GIFs.
6. **More of video**: WebM, VP9 and AV1, subtitles, full screen, `AudioContext`, protected films. H.264 is decoded by the processor, not by the graphics card.

**YouTube** plays films from its pages, but its server stops sending after about 45 seconds; from then on it answers without any film, and the page says "Something went wrong". It seems to be how the site treats browsers that it does not know. Dust View does not try to get around such checks.

**Files**: dropping files on a page, choosing whole folders, going on with a download that broke off, and showing PDF, which is saved instead. A form with files is put together in memory, so very large files are better sent by pages that send them in parts.

## JavaScript

What is still to do:

1. **A sandbox.** Scripts of strangers run in the process of the program. They are limited in time and memory and can't reach files, but a process of its own with few rights should come before the view is used for everyday browsing.
2. **Working out less.** Styles that nothing has changed for are taken from the time before, but each change still makes the whole layout new. A page that asks for sizes after each of its changes, such as Wikipedia while it loads, spends about half a second on that. YouTube has its styles worked out about 200 times while it loads.
3. **Speed.** An interpreter without a compiler to machine code is many times slower than those of the large browsers in long calculations. A page of YouTube, with 10 MB of scripts, is there after two to three seconds and done after five to seven, and takes about 1 GB. Single scripts can keep the window waiting for one to two seconds. A compiler to machine code would be next.
4. **Missing for pages**: `Worker`, `WebSocket`, `WebAssembly`, `IndexedDB`, service workers, `document.write` while loading, decorators, `Intl` for languages other than English. `prompt()` answers nothing.
5. **Small differences**: `FontFace` is missing, and `document.fonts` says that all fonts are there before they are; `size-adjust` and `ascent-override` of fonts are not read; a direct `eval` can't see local variables; removed nodes stay in memory until the page goes; `history.state` is lost by reloading.
6. **Fields**: input methods for Chinese, Japanese and Korean, sliders, and pickers for colors and dates.
7. **test262**, the official tests of the language, has not been run. The language is checked against scripts whose output was made with Node.

Sites that check for bots, such as Stack Overflow, may not let the view in.

## Moving Dust Browser over

Dust uses WebView2 through its own code. The way over is a setting that opens a tab with Dust View, `Dust-Browser/crates/dust-view` has the same name as the crate here; cargo refuses two of that name in one workspace, so one has to be renamed first.
